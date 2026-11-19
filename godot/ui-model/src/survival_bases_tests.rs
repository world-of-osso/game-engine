use shared::protocol::{
    SurvivalExclusion, SurvivalItemCount, SurvivalPlacementCheckResult, SurvivalPlacementRules,
    SurvivalStoredStack,
};

use super::*;

const SIMPLE_WOOD: u32 = 4470;
const COPPER_BOLTS: u32 = 4359;
const BLACKSMITH_HAMMER: u32 = 5956;
const SITE: (f32, f32) = (-9020.0, -1020.0);
const NO_ABILITIES: &[SurvivalAbilityId] = &[];

fn count(item_id: u32, count: u16) -> SurvivalItemCount {
    SurvivalItemCount { item_id, count }
}

/// The server's Claim Stake, Wooden Barricade and Metal Wall rows (game-server
/// `data/structures.tsv`), the last one beyond the survivor's skills.
fn build_list() -> SurvivalBuildList {
    let option = |kind, display_id, materials, tools, footprint, learned| SurvivalBuildOption {
        kind,
        display_id,
        models: Vec::new(),
        icon_file_data_id: 132_362,
        materials,
        tools,
        build_ms: 6_000,
        max_health: 300,
        carpentry: if learned { 0 } else { 4 },
        mechanics: if learned { 0 } else { 2 },
        footprint,
        learned,
    };
    SurvivalBuildList {
        options: vec![
            option(
                SurvivalStructureKind::ClaimStake,
                4313,
                vec![count(SIMPLE_WOOD, 2)],
                Vec::new(),
                0.4,
                true,
            ),
            option(
                SurvivalStructureKind::Barricade,
                43315,
                vec![count(SIMPLE_WOOD, 4), count(COPPER_BOLTS, 8)],
                vec![BLACKSMITH_HAMMER],
                1.5,
                true,
            ),
            option(
                SurvivalStructureKind::MetalWall,
                49479,
                vec![count(34841, 4), count(COPPER_BOLTS, 10)],
                vec![BLACKSMITH_HAMMER],
                2.7,
                false,
            ),
        ],
        rules: SurvivalPlacementRules {
            claim_radius: 30.0,
            reach: 8.0,
            max_slope_degrees: 30.0,
            exclusions: vec![SurvivalExclusion {
                name: "Northshire".into(),
                x: -8914.0,
                y: -133.0,
                radius: 30.0,
            }],
        },
    }
}

fn claim(member: bool) -> SurvivalClaimInfo {
    SurvivalClaimInfo {
        claim_id: 1,
        stake: 10,
        x: SITE.0,
        y: SITE.1,
        z: 40.0,
        radius: 30.0,
        owner: "Ash".into(),
        members: vec!["Ash".into()],
        granted: vec!["Rowan".into()],
        member,
        decay_in_days: 13.2,
    }
}

fn structure(object: u64, kind: SurvivalStructureKind, x: f32, y: f32) -> SurvivalStructureInfo {
    SurvivalStructureInfo {
        object,
        kind,
        x,
        y,
        z: 40.0,
        facing: 0.0,
        scale_factor: 1.0,
        footprint: 1.5,
        health: 250,
        max_health: 300,
        brace: 0,
        owner: "Ash".into(),
        claim_id: Some(1),
        may_use: true,
        locked: false,
        open: false,
        water_ml: None,
        respawn: false,
    }
}

fn flat(_: f32, _: f32) -> Option<(f32, bool)> {
    Some((40.0, false))
}

fn state() -> SurvivalBasesState {
    let mut state = SurvivalBasesState::default();
    state.receive_build_list(build_list());
    state
}

#[test]
fn the_build_list_makes_a_survivor_that_builds_and_claims_and_structures_follow_the_server() {
    let mut state = SurvivalBasesState::default();
    assert!(!state.active());
    state.receive_build_list(build_list());
    assert!(state.active());

    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    assert_eq!(state.own_claim().map(|claim| claim.stake), Some(10));
    assert_eq!(
        state.claim_of_stake(10).map(|claim| claim.claim_id),
        Some(1)
    );

    let stake = structure(10, SurvivalStructureKind::ClaimStake, SITE.0, SITE.1);
    let wall = structure(11, SurvivalStructureKind::Barricade, SITE.0 + 4.0, SITE.1);
    state.receive_structures(SurvivalStructures {
        structures: vec![stake, wall.clone()],
        removed: Vec::new(),
    });
    let mut damaged = wall;
    damaged.health = 100;
    state.receive_structures(SurvivalStructures {
        structures: vec![damaged],
        removed: Vec::new(),
    });
    assert_eq!(
        state.structures[&11].health, 100,
        "a change replaces the old state"
    );
    assert_eq!(state.structures.len(), 2);

    state.panel = Some(11);
    state.receive_structures(SurvivalStructures {
        structures: Vec::new(),
        removed: vec![11],
    });
    assert!(!state.structures.contains_key(&11));
    assert_eq!(state.panel, None, "a removed structure's panel closes");

    state.receive_claims(SurvivalClaims::default());
    assert!(
        state.own_claim().is_none(),
        "claims are the full set in view"
    );
}

fn confirm_placement(
    state: &mut SurvivalBasesState,
    builder: (f32, f32),
    error: Option<SurvivalBuildError>,
) -> SurvivalPlaceStructure {
    let check = state
        .request_placement_check(builder, Instant::now())
        .unwrap();
    state.receive_placement_check(SurvivalPlacementCheckResult {
        request_id: check.request_id,
        error,
    });
    check.place
}

#[test]
fn placement_presents_the_server_verdict_and_the_same_refusal_text_as_building() {
    use SurvivalBuildError as E;
    for error in [
        E::MissingMaterials,
        E::MissingTools,
        E::SkillTooLow,
        E::NotInClaim,
        E::InWater,
        E::Overlap,
        E::Busy,
    ] {
        let mut state = state();
        state.pick(SurvivalStructureKind::ClaimStake);
        state.set_preview(Some((SITE.0, SITE.1, 40.0)), SITE, flat);
        assert_eq!(state.placement_verdict(), None, "unchecked is not green");
        assert_eq!(
            state.place(),
            None,
            "unchecked cannot place even on clear ground"
        );
        assert!(state.take_errors().is_empty());
        confirm_placement(&mut state, SITE, Some(error));
        assert_eq!(state.placement_verdict(), Some(Err(error)));
        let view = state.build_view(
            [1920.0, 1080.0],
            &BTreeMap::new(),
            (String::new(), String::new()),
            false,
        );
        assert_eq!(view.invalid, Some(error.message()));
        assert_eq!(state.place(), None);
        assert!(state.mode.placing.is_some());
        assert_eq!(state.take_errors(), vec![error.message()]);
        state.receive_result(SurvivalBuildResult {
            work: SurvivalBuildWork::Build(SurvivalStructureKind::ClaimStake),
            error: Some(error),
        });
        assert_eq!(state.take_errors(), vec![error.message()]);
    }
}

#[test]
fn a_stale_approval_cannot_tint_or_place_a_changed_preview() {
    let mut state = state();
    state.pick(SurvivalStructureKind::ClaimStake);
    state.set_preview(Some((SITE.0, SITE.1, 40.0)), SITE, flat);
    let now = Instant::now();
    let first = state.request_placement_check(SITE, now).unwrap();
    assert_eq!(state.request_placement_check(SITE, now), None);
    state.set_preview(Some((SITE.0 + 1.0, SITE.1, 40.0)), SITE, flat);
    let current = state.request_placement_check(SITE, now).unwrap();
    state.receive_placement_check(SurvivalPlacementCheckResult {
        request_id: first.request_id,
        error: None,
    });
    assert_eq!(state.placement_verdict(), None);
    assert_eq!(state.place(), None);
    state.receive_placement_check(SurvivalPlacementCheckResult {
        request_id: current.request_id,
        error: None,
    });
    assert_eq!(state.placement_verdict(), Some(Ok(())));
    assert_eq!(state.place(), Some(current.place));
}

#[test]
fn stationary_preview_rechecks_authority_on_bag_updates_and_live_changes() {
    let mut state = state();
    state.pick(SurvivalStructureKind::ClaimStake);
    state.set_preview(Some((SITE.0, SITE.1, 40.0)), SITE, flat);
    let now = Instant::now();
    let before = state.request_placement_check(SITE, now).unwrap();
    state.receive_placement_check(SurvivalPlacementCheckResult {
        request_id: before.request_id,
        error: Some(SurvivalBuildError::MissingMaterials),
    });
    state.clear_placement_check(); // An inventory delta arrives without pointer motion.
    assert_eq!(state.placement_verdict(), None);
    let after = state.request_placement_check(SITE, now).unwrap();
    assert_eq!(before.place, after.place);
    state.receive_placement_check(SurvivalPlacementCheckResult {
        request_id: after.request_id,
        error: None,
    });
    assert_eq!(state.placement_verdict(), Some(Ok(())));
    let refresh = state
        .request_placement_check(SITE, now + PLACEMENT_RECHECK_INTERVAL)
        .unwrap();
    state.receive_placement_check(SurvivalPlacementCheckResult {
        request_id: refresh.request_id,
        error: Some(SurvivalBuildError::Overlap),
    });
    assert_eq!(
        state.placement_verdict(),
        Some(Err(SurvivalBuildError::Overlap))
    );
    assert_eq!(state.place(), None);
}

#[test]
fn a_new_placement_check_is_sent_after_builder_or_world_state_changes() {
    let mut state = state();
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    assert!(state.pick(SurvivalStructureKind::Barricade));
    let builder = (SITE.0, SITE.1);
    state.set_preview(Some((SITE.0, SITE.1, 40.0)), builder, flat);

    let now = Instant::now();
    let mut request_id = state
        .request_placement_check(builder, now)
        .unwrap()
        .request_id;
    let moved_builder = (builder.0 + 1.0, builder.1);
    let moved = state.request_placement_check(moved_builder, now).unwrap();
    assert_ne!(
        request_id, moved.request_id,
        "builder movement changes the check"
    );
    request_id = moved.request_id;

    state.receive_claims(SurvivalClaims {
        claims: vec![claim(false)],
    });
    let claims_changed = state.request_placement_check(moved_builder, now).unwrap();
    assert_ne!(
        request_id, claims_changed.request_id,
        "claims change the check"
    );
    request_id = claims_changed.request_id;

    state.receive_structures(SurvivalStructures {
        structures: vec![structure(
            12,
            SurvivalStructureKind::WoodWall,
            SITE.0 + 1.0,
            SITE.1,
        )],
        removed: Vec::new(),
    });
    let structures_changed = state.request_placement_check(moved_builder, now).unwrap();
    assert_ne!(
        request_id, structures_changed.request_id,
        "structure changes the check"
    );
    request_id = structures_changed.request_id;

    state.receive_shapes(SurvivalStructureShapes {
        shapes: Vec::new(),
        snap_reach: 2.0,
        segment_snap_reach: 2.0,
        shelter_height: 10.0,
        deck_tolerance: 1.0,
        room_level_tolerance: 1.0,
    });
    let shapes_changed = state.request_placement_check(moved_builder, now).unwrap();
    assert_ne!(
        request_id, shapes_changed.request_id,
        "shape changes the check"
    );
}

#[test]
fn build_mode_picks_learned_structures_rotates_previews_and_places_valid_ones() {
    let mut state = state();
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    state.toggle_mode();
    assert!(state.mode.open);
    assert!(
        !state.pick(SurvivalStructureKind::MetalWall),
        "beyond its skills"
    );
    assert!(state.pick(SurvivalStructureKind::Barricade));

    state.rotate(1.0);
    state.rotate(-3.0);
    let turned = (std::f32::consts::TAU - 2.0 * ROTATE_STEP) % std::f32::consts::TAU;
    assert!((state.mode.facing - turned).abs() < 1e-5);

    let builder = (SITE.0 + 2.0, SITE.1);
    state.set_preview(Some((SITE.0 + 20.0, SITE.1, 41.0)), builder, flat);
    let far = state.mode.preview.expect("a preview under the pointer");
    assert_eq!(far.x, SITE.0 + 20.0, "preview follows the pointer");
    confirm_placement(&mut state, builder, Some(SurvivalBuildError::TooFar));
    assert_eq!(state.place(), None);
    assert_eq!(state.take_errors(), vec!["You are too far away."]);
    assert!(
        state.mode.placing.is_some(),
        "an invalid place keeps placing"
    );

    state.set_preview(None, builder, flat);
    assert_eq!(state.mode.preview, None, "no ground under the pointer");
    state.set_preview(Some((SITE.0, SITE.1, 41.0)), builder, flat);
    confirm_placement(&mut state, builder, None);
    let request = state.place().expect("a valid place");
    assert_eq!(
        request,
        SurvivalPlaceStructure {
            kind: SurvivalStructureKind::Barricade,
            x: SITE.0,
            y: SITE.1,
            z: 40.0,
            facing: turned,
        }
    );
    assert_eq!(state.mode.placing, None, "placing ends");
    assert!(state.mode.open, "build mode stays open");

    assert!(state.pick(SurvivalStructureKind::Barricade));
    assert!(state.cancel_placement());
    assert!(!state.cancel_placement());
    state.pick(SurvivalStructureKind::Barricade);
    state.toggle_mode();
    assert_eq!(
        state.mode,
        BuildMode {
            facing: turned,
            ..Default::default()
        }
    );
}

#[test]
fn an_idle_wheel_leaves_the_preview_facing_as_it_was() {
    let mut state = state();
    assert!(state.pick(SurvivalStructureKind::Barricade));
    for _ in 0..60 {
        state.rotate_by_input(0.0, 0.0);
    }
    assert_eq!(state.mode.facing, 0.0, "a second of frames without input");
    state.rotate_by_input(2.0, 0.0);
    assert!(
        (state.mode.facing - ROTATE_STEP).abs() < 1e-5,
        "one step per wheel turn"
    );
    state.rotate_by_input(-0.5, -1.0);
    let back = std::f32::consts::TAU - ROTATE_STEP;
    assert!(
        (state.mode.facing - back).abs() < 1e-5,
        "the wheel and a key together"
    );
}

#[test]
fn a_structure_clicked_in_build_mode_opens_its_panel() {
    let mut state = state();
    state.receive_structures(SurvivalStructures {
        structures: vec![structure(11, SurvivalStructureKind::Bed, SITE.0, SITE.1)],
        removed: Vec::new(),
    });
    assert!(!state.select(11), "not in build mode");
    state.toggle_mode();
    assert!(!state.select(99), "not a structure");
    state.pick(SurvivalStructureKind::Barricade);
    assert!(!state.select(11), "placing");
    state.cancel_placement();
    assert!(state.select(11));
    assert_eq!(state.panel_structure().map(|s| s.object), Some(11));
    assert_eq!(state.close_panel(), None, "no storage open");
}

#[test]
fn field_actions_keep_item_icons_even_when_structure_art_is_available() {
    use crate::survival_fields::SurvivalFieldsState;
    use shared::protocol::{SURVIVAL_WATERSKIN_ITEM, SurvivalFieldWork, SurvivalFieldWorkProgress};

    let mut list = build_list();
    let structure = list.options[0].clone();
    for kind in [
        SurvivalStructureKind::SlopedRoof,
        SurvivalStructureKind::Watchtower,
    ] {
        list.options.push(SurvivalBuildOption {
            kind,
            ..structure.clone()
        });
    }
    let mut bases = SurvivalBasesState::default();
    bases.receive_build_list(list);
    for (work, item) in [
        (
            SurvivalFieldWork::BoilWaterskin { item_guid: 42 },
            SURVIVAL_WATERSKIN_ITEM,
        ),
        (SurvivalFieldWork::Consume { item: 117 }, 117),
    ] {
        let mut fields = SurvivalFieldsState::default();
        fields.receive_progress(SurvivalFieldWorkProgress {
            work,
            state: SurvivalActionState::Started { duration_ms: 6_000 },
            spell: None,
            story: None,
        });
        let (cast, _) = fields.cast().expect("field cast");
        assert_eq!(
            bases.cast_icon(cast.spell_id),
            None,
            "do not display build art"
        );
        assert_eq!(fields.cast_item(cast.spell_id), Some(item));
    }
}

#[test]
fn builds_and_repairs_run_on_the_cast_bar_and_refusals_reach_the_errors_frame() {
    let mut state = state();
    let build = SurvivalBuildWork::Build(SurvivalStructureKind::Barricade);
    state.receive_progress(SurvivalBuildProgress {
        work: build,
        state: SurvivalActionState::Started { duration_ms: 6_000 },
    });
    let cast = state.cast().expect("a build cast").clone();
    assert_eq!(cast.spell_name, "Building Wooden Barricade");
    assert_eq!(cast.duration, 6.0);
    assert_eq!(
        SurvivalBasesState::cast_kind(cast.spell_id),
        Some(SurvivalStructureKind::Barricade)
    );
    assert_eq!(state.cast_icon(cast.spell_id), Some(132_362));
    state.advance(2.5);
    assert_eq!(state.cast().map(|cast| cast.elapsed), Some(2.5));
    state.receive_progress(SurvivalBuildProgress {
        work: build,
        state: SurvivalActionState::Completed,
    });
    assert!(state.cast().is_none());
    assert_eq!(state.take_ended(), vec![(cast.spell_id, false)]);

    let repair = SurvivalBuildWork::Repair {
        object: 11,
        kind: SurvivalStructureKind::WoodWall,
    };
    state.receive_progress(SurvivalBuildProgress {
        work: repair,
        state: SurvivalActionState::Started { duration_ms: 5_000 },
    });
    let repair_cast = state.cast().expect("a repair cast").clone();
    assert_eq!(repair_cast.spell_name, "Repairing Wood Wall");
    assert_ne!(repair_cast.spell_id, cast.spell_id);
    state.receive_progress(SurvivalBuildProgress {
        work: repair,
        state: SurvivalActionState::Interrupted,
    });
    assert_eq!(state.take_ended(), vec![(repair_cast.spell_id, true)]);

    state.receive_result(SurvivalBuildResult {
        work: repair,
        error: Some(SurvivalBuildError::Interrupted),
    });
    state.receive_result(SurvivalBuildResult {
        work: build,
        error: Some(SurvivalBuildError::MissingMaterials),
    });
    state.receive_result(SurvivalBuildResult {
        work: build,
        error: None,
    });
    state.receive_refused(SurvivalStructureRefused {
        object: 11,
        error: SurvivalBuildError::Locked,
    });
    assert_eq!(
        state.take_errors(),
        vec!["Missing materials.", "It's locked."],
        "an interruption shows on the cast bar only"
    );
    assert!(state.take_errors().is_empty());
}

#[test]
fn storage_opens_with_its_panel_takes_and_deposits_and_closes_from_either_side() {
    let mut state = state();
    let contents = SurvivalStorageContents {
        object: 20,
        slots: vec![SurvivalStoredStack {
            slot: 3,
            item_id: SIMPLE_WOOD,
            count: 12,
        }],
        capacity_slots: 20,
        capacity_grams: 100_000,
        stored_grams: 12_500,
    };
    state.receive_storage(contents.clone());
    assert_eq!(state.panel, Some(20));
    assert_eq!(
        state.withdraw(3),
        Some(SurvivalStorageWithdraw {
            object: 20,
            slot: 3
        })
    );
    assert_eq!(state.withdraw(4), None, "an empty slot");
    let location = ItemLocation::Bag { bag: 0, slot: 2 };
    assert_eq!(
        state.deposit(location),
        Some(SurvivalStorageDeposit {
            object: 20,
            location
        })
    );
    assert_eq!(
        storage_weight_text(&contents),
        "|cffffd100Weight:|r 12.5 / 100 kg"
    );

    state.receive_storage_closed(21);
    assert!(state.storage.is_some(), "another storage");
    state.receive_storage_closed(20);
    assert_eq!((state.storage.as_ref(), state.panel), (None, None));
    assert_eq!(state.deposit(location), None);

    state.receive_storage(contents);
    assert_eq!(
        state.close_panel(),
        Some(20),
        "the client closes it on the server"
    );
}

#[test]
fn tooltips_and_panel_lines_name_materials_skills_health_and_access() {
    let state = state();
    let mut owned = BTreeMap::new();
    owned.insert(SIMPLE_WOOD, 6);
    owned.insert(COPPER_BOLTS, 2);
    let name = |item| match item {
        SIMPLE_WOOD => "Simple Wood".to_string(),
        COPPER_BOLTS => "Handful of Copper Bolts".to_string(),
        BLACKSMITH_HAMMER => "Blacksmith Hammer".to_string(),
        _ => "Salvaged Scrap Metal".to_string(),
    };
    let barricade = state.option(SurvivalStructureKind::Barricade).unwrap();
    let tooltip = build_tooltip(barricade, &owned, name);
    let lines: Vec<_> = tooltip
        .content
        .lines
        .iter()
        .map(|line| (line.left_text.as_str(), line.left_color))
        .collect();
    assert_eq!(tooltip.content.title, barricade.kind.name());
    assert_eq!(
        lines,
        [
            ("Simple Wood 6/4", TOOLTIP_WHITE),
            ("Handful of Copper Bolts 2/8", RED_FONT_COLOR),
            ("Requires Blacksmith Hammer", RED_FONT_COLOR),
            ("Build time: 6 sec", TOOLTIP_DESCRIPTION_COLOR),
            ("Health: 300", TOOLTIP_DESCRIPTION_COLOR),
        ]
    );
    assert!(!state.affordable(SurvivalStructureKind::Barricade, &owned));
    owned.insert(COPPER_BOLTS, 8);
    owned.insert(BLACKSMITH_HAMMER, 1);
    let ready = build_tooltip(barricade, &owned, name);
    assert_eq!(ready.content.lines[1].left_color, TOOLTIP_WHITE);
    assert_eq!(ready.content.lines[2].left_color, TOOLTIP_WHITE);
    assert!(state.affordable(SurvivalStructureKind::Barricade, &owned));
    let metal = state.option(SurvivalStructureKind::MetalWall).unwrap();
    let unlearned = build_tooltip(metal, &owned, name);
    assert!(unlearned.content.lines.contains(&TooltipLineState::colored(
        "Requires Carpentry 4, Mechanics 2",
        RED_FONT_COLOR
    )));

    let mut stake = structure(10, SurvivalStructureKind::ClaimStake, SITE.0, SITE.1);
    stake.brace = 50;
    assert_eq!(
        structure_lines(&stake, Some(&claim(true))),
        vec![
            "|cffffd100Health:|r 250 / 300 |cff20ff20+50 braced|r",
            "|cffffd100Owner:|r Ash",
            "|cffffd100Claim:|r 30 yd",
            "|cffffd100Decays in:|r 14 days without a visit",
            "|cffffd100Access:|r Rowan",
        ]
    );
    let mut chest = structure(20, SurvivalStructureKind::StorageChest, SITE.0, SITE.1);
    chest.locked = true;
    let mut collector = structure(21, SurvivalStructureKind::RainCollector, SITE.0, SITE.1);
    collector.water_ml = Some(2_500);
    let mut bed = structure(22, SurvivalStructureKind::Bed, SITE.0, SITE.1);
    bed.respawn = true;
    assert!(structure_lines(&chest, None).contains(&"Locked".to_string()));
    assert!(structure_lines(&collector, None).contains(&"|cffffd100Water:|r 2.5 L".to_string()));
    assert!(
        structure_lines(&bed, None).contains(&"|cff20ff20You will respawn here.|r".to_string())
    );
}

#[test]
fn the_build_view_lists_tiles_with_their_state_and_the_placement_reason() {
    let mut state = state();
    let mut owned = BTreeMap::new();
    owned.insert(SIMPLE_WOOD, 2);
    let keys = ("Mouse Wheel Up".to_string(), "Mouse Wheel Down".to_string());
    let view = state.build_view([1366.0, 768.0], &owned, keys.clone(), false);
    assert!(!view.open);
    assert_eq!(view.status, "No base: place a Claim Stake to claim one.");
    let tiles: Vec<_> = view
        .tiles
        .iter()
        .map(|tile| (tile.kind, tile.learned, tile.affordable, tile.placing))
        .collect();
    assert_eq!(
        tiles,
        vec![
            (SurvivalStructureKind::ClaimStake, true, true, false),
            (SurvivalStructureKind::Barricade, true, false, false),
            (SurvivalStructureKind::MetalWall, false, false, false),
        ]
    );
    assert_eq!(view.tiles[0].name, "Claim Stake");

    state.pick(SurvivalStructureKind::ClaimStake);
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    state.set_preview(Some((SITE.0, SITE.1, 40.0)), SITE, flat);
    confirm_placement(&mut state, SITE, Some(SurvivalBuildError::ClaimOverlap));
    let view = state.build_view([1366.0, 768.0], &owned, keys, false);
    assert!(view.open && view.placing);
    assert!(view.tiles[0].placing);
    assert_eq!(view.status, "Base of Ash (30 yd)");
    assert_eq!(view.invalid, Some("Too close to another base."));
    assert_eq!(view.rotate_left, "Mouse Wheel Up");
}

#[test]
fn survival_boat_build_drawer_names_the_ship_instead_of_a_land_claim() {
    let mut state = state();
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    let view = state.build_view(
        [1366.0, 768.0],
        &BTreeMap::new(),
        ("Mouse Wheel Up".into(), "Mouse Wheel Down".into()),
        true,
    );
    assert_eq!(view.status, "Aboard the Transport Ship");
}

#[test]
fn the_panel_view_offers_what_the_server_lets_this_survivor_do() {
    let mut state = state();
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    let mut chest = structure(20, SurvivalStructureKind::StorageChest, SITE.0, SITE.1);
    chest.locked = true;
    let stake = structure(10, SurvivalStructureKind::ClaimStake, SITE.0, SITE.1);
    let mut wall = structure(11, SurvivalStructureKind::WoodWall, SITE.0, SITE.1);
    wall.owner = "Rowan".into();
    wall.health = wall.max_health;
    state.receive_structures(SurvivalStructures {
        structures: vec![chest, stake, wall],
        removed: Vec::new(),
    });
    state.receive_storage(SurvivalStorageContents {
        object: 20,
        slots: vec![SurvivalStoredStack {
            slot: 1,
            item_id: SIMPLE_WOOD,
            count: 12,
        }],
        capacity_slots: 3,
        capacity_grams: 100_000,
        stored_grams: 12_500,
    });
    let icon = |_| 135_142;
    let name = |_| "Simple Wood".to_string();
    let view = state
        .panel_view([1366.0, 768.0], ("Ash", NO_ABILITIES), icon, name)
        .unwrap();
    assert_eq!(view.title, "Storage Chest");
    assert!(view.can_repair && view.can_take_down);
    assert_eq!(view.lock, Some(true));
    assert!(!view.can_grant);
    let storage = view.storage.expect("the open storage");
    assert_eq!(storage.slots.len(), 3);
    assert_eq!(storage.slots[0], None);
    assert_eq!(
        storage.slots[1],
        Some(StoredSlot {
            slot: 1,
            item_id: SIMPLE_WOOD,
            icon_fdid: 135_142,
            count: 12,
            name: "Simple Wood".into(),
        })
    );

    let view = state
        .panel_view([1366.0, 768.0], ("Rowan", NO_ABILITIES), icon, name)
        .unwrap();
    assert_eq!(view.lock, None, "only the owner locks");
    assert!(!view.can_take_down, "neither its owner nor the claim's");

    state.close_panel();
    state.panel = Some(10);
    let view = state
        .panel_view([1366.0, 768.0], ("Ash", NO_ABILITIES), icon, name)
        .unwrap();
    assert_eq!(view.icon_fdid, 132_362, "its build drawer icon");
    assert!(view.can_grant);
    assert_eq!(view.granted, vec!["Rowan".to_string()]);
    assert!(view.lines.contains(&"|cffffd100Claim:|r 30 yd".to_string()));
    assert_eq!(view.storage, None);

    state.panel = Some(11);
    let view = state
        .panel_view([1366.0, 768.0], ("Ash", NO_ABILITIES), icon, name)
        .unwrap();
    assert!(!view.can_repair, "nothing to repair");
    assert!(view.can_take_down, "the claim's owner takes it down");
    assert_eq!(view.lock, None, "walls do not lock");
}

#[test]
fn the_panel_offers_barricade_on_an_unboarded_door_and_quick_brace_to_survivors_who_know_them() {
    let mut state = state();
    let door = structure(30, SurvivalStructureKind::Door, SITE.0, SITE.1);
    let mut far_door = structure(31, SurvivalStructureKind::Door, SITE.0 + 10.0, SITE.1);
    far_door.may_use = false;
    let debris = structure(32, SurvivalStructureKind::Debris, SITE.0 + 20.0, SITE.1);
    state.receive_structures(SurvivalStructures {
        structures: vec![door, far_door, debris],
        removed: Vec::new(),
    });
    let both = [SurvivalAbilityId::Barricade, SurvivalAbilityId::QuickBrace];
    let view = |state: &SurvivalBasesState, object, abilities: &[SurvivalAbilityId]| {
        let mut state = state.clone();
        state.panel = Some(object);
        let view = state.panel_view(
            [1366.0, 768.0],
            ("Ash", abilities),
            |_| 0,
            |_| String::new(),
        );
        let view = view.expect("a panel");
        (view.barricade, view.brace)
    };
    assert_eq!(view(&state, 30, &both), (true, true));
    assert_eq!(
        view(&state, 30, &[]),
        (false, false),
        "abilities it does not know"
    );
    assert_eq!(
        view(&state, 31, &both),
        (false, false),
        "a door it may not use"
    );
    assert_eq!(view(&state, 32, &both), (false, false), "debris");
    state.receive_structures(SurvivalStructures {
        structures: vec![structure(
            33,
            SurvivalStructureKind::Barricade,
            SITE.0 + 0.5,
            SITE.1,
        )],
        removed: Vec::new(),
    });
    assert_eq!(view(&state, 30, &both), (false, true), "already boarded");
}

/// The server's perimeter, wall, roof and watchtower shapes (game-server
/// `data/structure_shapes.tsv`).
fn shapes() -> SurvivalStructureShapes {
    use shared::protocol::{SurvivalCoverBox, SurvivalLadder, SurvivalRoofSnap};
    let (min, max) = ([-0.4431, -2.9772, -0.2526], [3.4996, 2.4748, 4.5934]);
    let deck = SurvivalCoverBox {
        min: [-2.45, -4.1],
        max: [5.46, 4.59],
        height: 9.2,
    };
    SurvivalStructureShapes {
        shapes: vec![
            SurvivalStructureShape {
                kind: SurvivalStructureKind::WoodWall,
                scale: 0.14,
                min: [-0.436257, -2.558871, -1.084055],
                max: [0.420731, 2.627033, 2.153359],
                snap: None,
                covers: Vec::new(),
                deck: None,
                ladder: None,
            },
            SurvivalStructureShape {
                kind: SurvivalStructureKind::FlatRoof,
                scale: 0.8,
                min,
                max,
                snap: Some(SurvivalRoofSnap::Out([-0.26104, -0.22192, 3.2536])),
                covers: vec![SurvivalCoverBox {
                    min: [0.24, -2.48],
                    max: [3.04, 1.92],
                    height: 2.96,
                }],
                deck: None,
                ladder: None,
            },
            SurvivalStructureShape {
                kind: SurvivalStructureKind::Watchtower,
                scale: 1.0,
                min: [-5.36, -6.21, -0.02],
                max: [7.33, 6.69, 14.53],
                snap: None,
                covers: vec![
                    SurvivalCoverBox {
                        height: 8.0,
                        ..deck
                    },
                    SurvivalCoverBox {
                        min: [-4.21, -6.23],
                        max: [7.0, 6.68],
                        height: 11.6,
                    },
                ],
                deck: Some(deck),
                ladder: Some(SurvivalLadder {
                    foot: [6.2, 0.3],
                    top: [4.4, 0.3, 9.2],
                }),
            },
            SurvivalStructureShape {
                kind: SurvivalStructureKind::LowFence,
                scale: 1.0,
                min: [-0.361643, -3.101410, -0.220681],
                max: [0.359552, 3.106400, 1.558655],
                snap: None,
                covers: Vec::new(),
                deck: None,
                ladder: None,
            },
            SurvivalStructureShape {
                kind: SurvivalStructureKind::Palisade,
                scale: 0.2,
                min: [-0.623224, -3.655530, -1.548650],
                max: [0.601044, 3.752904, 3.076227],
                snap: None,
                covers: Vec::new(),
                deck: None,
                ladder: None,
            },
            SurvivalStructureShape {
                kind: SurvivalStructureKind::Door,
                scale: 1.0,
                min: [-0.356671, -3.269064, -0.103473],
                max: [0.241450, 3.326248, 2.528541],
                snap: None,
                covers: Vec::new(),
                deck: None,
                ladder: None,
            },
            SurvivalStructureShape {
                kind: SurvivalStructureKind::SlopedRoof,
                scale: 1.0,
                min: [-2.77, -2.74, -0.31],
                max: [2.77, 2.74, 3.16],
                snap: Some(SurvivalRoofSnap::Along([0.0, 2.74, -0.31])),
                covers: vec![SurvivalCoverBox {
                    min: [-2.77, -2.74],
                    max: [2.77, 2.74],
                    height: -0.31,
                }],
                deck: None,
                ladder: None,
            },
        ],
        snap_reach: 4.0,
        segment_snap_reach: 2.0,
        shelter_height: 10.0,
        deck_tolerance: 1.5,
        room_level_tolerance: 1.0,
    }
}

fn folk_room_shapes() -> SurvivalStructureShapes {
    use SurvivalStructureKind as K;
    let mut sizes = shapes();
    for kind in [K::WoodWall, K::Door] {
        let wall = sizes
            .shapes
            .iter_mut()
            .find(|wall| wall.kind == kind)
            .unwrap();
        wall.min = [-0.133, -5.618, 0.0];
        wall.max = [0.953, 5.618, 7.103];
        wall.scale = 1.0;
    }
    sizes
}

#[test]
fn kit_room_ambient_applies_only_to_closed_cell_faces_and_clears_on_a_gap() {
    use SurvivalStructureKind as K;
    use std::f32::consts::{FRAC_PI_2, PI};
    let mut state = state();
    state.receive_shapes(folk_room_shapes());
    let placed = |id, kind, [x, y, z]: [f32; 3], facing| SurvivalStructureInfo {
        z,
        facing,
        ..structure(id, kind, x, y)
    };
    state.receive_structures(SurvivalStructures {
        structures: vec![
            placed(1, K::WoodWall, [0.0, 0.0, 20.0], 0.0),
            placed(2, K::WoodWall, [5.5, 5.5, 20.0], -FRAC_PI_2),
            placed(3, K::WoodWall, [11.0, 0.0, 20.0], PI),
            placed(4, K::Door, [5.5, -5.5, 20.0], FRAC_PI_2),
            placed(5, K::Floor, [5.5, 0.0, 20.0], 0.0),
        ],
        removed: Vec::new(),
    });
    assert!(
        state.take_room_lighting().unwrap().is_empty(),
        "a ring without a ceiling stays outdoor-lit"
    );
    state.receive_structures(SurvivalStructures {
        structures: vec![placed(6, K::Ceiling, [5.5, 0.0, 27.0], 0.0)],
        removed: Vec::new(),
    });
    let faces = state.take_room_lighting().unwrap();
    assert_eq!(faces.len(), 6);
    assert_eq!(
        faces[&1],
        RoomInteriorFaces {
            positive_x: true,
            ..Default::default()
        }
    );
    assert_eq!(
        faces[&5],
        RoomInteriorFaces {
            top: true,
            ..Default::default()
        }
    );
    assert_eq!(
        faces[&6],
        RoomInteriorFaces {
            underside: true,
            ..Default::default()
        },
        "the roof deck still receives outdoor light"
    );
    assert!(
        state.take_room_lighting().is_none(),
        "idle frames do not rebind"
    );
    state.receive_structures(SurvivalStructures {
        structures: Vec::new(),
        removed: vec![2],
    });
    assert!(
        state.take_room_lighting().unwrap().is_empty(),
        "the gap removes ambient on all faces"
    );
}

#[test]
fn perimeter_and_wall_previews_snap_end_to_end_to_the_shared_server_pose() {
    let mut list = build_list();
    let shape_message = folk_room_shapes();
    for (kind, display_id) in [
        (SurvivalStructureKind::LowFence, 93846),
        (SurvivalStructureKind::Palisade, 40499),
        (SurvivalStructureKind::WoodWall, 40499),
    ] {
        let shape = shape_message
            .shapes
            .iter()
            .find(|shape| shape.kind == kind)
            .unwrap();
        let length = shape.max[1] - shape.min[1];
        let footprint = length / 2.0;
        list.options.push(SurvivalBuildOption {
            kind,
            display_id,
            models: Vec::new(),
            icon_file_data_id: 135435,
            materials: vec![count(SIMPLE_WOOD, 2), count(COPPER_BOLTS, 4)],
            tools: vec![BLACKSMITH_HAMMER],
            build_ms: 4_000,
            max_health: 120,
            carpentry: 0,
            mechanics: 0,
            footprint,
            learned: true,
        });
        let mut state = SurvivalBasesState::default();
        state.receive_build_list(list.clone());
        state.receive_claims(SurvivalClaims {
            claims: vec![claim(true)],
        });
        let mut existing = structure(50, kind, SITE.0, SITE.1);
        existing.footprint = footprint;
        state.receive_structures(SurvivalStructures {
            structures: vec![existing],
            removed: Vec::new(),
        });
        state.receive_shapes(shape_message.clone());
        state.toggle_mode();
        assert!(state.pick(kind));

        let spacing = if kind == SurvivalStructureKind::WoodWall {
            11.0
        } else {
            length
        };
        let requested = (SITE.0 + 0.75, SITE.1 + spacing, 40.0);
        let builder = (SITE.0, SITE.1 + spacing / 2.0);
        state.set_preview(Some(requested), builder, flat);
        let preview = state.mode.preview.unwrap();
        assert!((preview.x - SITE.0).abs() < 0.001);
        assert!((preview.y - (SITE.1 + spacing)).abs() < 0.001);
        assert_eq!(preview.facing, 0.0);
        confirm_placement(&mut state, builder, None);
        let placed = state.place().unwrap();
        assert_eq!((placed.x, placed.y, placed.z), requested);
        assert_eq!(placed.facing, 0.0);
        assert_eq!(placed.kind, kind);
    }
}

#[test]
fn a_door_preview_fits_both_palisades_but_sends_the_cursor_request() {
    use SurvivalStructureKind as K;
    let mut state = state();
    let mut list = build_list();
    list.options.push(SurvivalBuildOption {
        kind: K::Door,
        display_id: 10215,
        models: Vec::new(),
        icon_file_data_id: 7423204,
        materials: Vec::new(),
        tools: Vec::new(),
        build_ms: 10_000,
        max_health: 400,
        carpentry: 0,
        mechanics: 0,
        footprint: 3.4,
        learned: true,
    });
    state.receive_build_list(list);
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    let authored = shapes();
    let wall = authored.get(K::Palisade).unwrap();
    let door = authored.get(K::Door).unwrap();
    let door_min_y = door.min[1];
    let door_max_y = door.max[1];
    let door_mid_x = (door.min[0] + door.max[0]) / 2.0;
    let expected_scale = 1.02;
    let half_opening = (door_max_y - door_min_y) * expected_scale / 2.0;
    let south = SITE.1 - half_opening;
    let north = SITE.1 + half_opening;
    let opening_x = SITE.0 + (wall.min[0] + wall.max[0]) / 2.0;
    let palisade = |object, y| SurvivalStructureInfo {
        footprint: 4.0,
        ..structure(object, K::Palisade, SITE.0, y)
    };
    state.receive_structures(SurvivalStructures {
        structures: vec![
            palisade(50, south - wall.max[1]),
            palisade(51, north - wall.min[1]),
        ],
        removed: Vec::new(),
    });
    state.receive_shapes(authored);
    assert!(state.pick(K::Door));

    let (x, y) = (SITE.0 + 0.5, SITE.1 + 0.01);
    state.set_preview(Some((x, y, 40.0)), SITE, flat);
    let preview = state.mode.preview.unwrap();
    assert!((preview.scale_factor - expected_scale).abs() < 0.001);
    let pose = SurvivalPose {
        x: preview.x,
        y: preview.y,
        z: preview.z,
        facing: preview.facing,
    };
    for (local_y, end_y) in [(door_min_y, south), (door_max_y, north)] {
        let local = [
            door_mid_x * preview.scale_factor,
            local_y * preview.scale_factor,
        ];
        let (end_x, preview_y) = pose.to_world(local);
        assert!((end_x - opening_x).hypot(preview_y - end_y) <= 0.002);
    }
    let request = confirm_placement(&mut state, SITE, None);
    assert_eq!(
        request,
        SurvivalPlaceStructure {
            kind: K::Door,
            x,
            y,
            z: 40.0,
            facing: 0.0
        }
    );
    assert_eq!(state.place(), Some(request));
}

#[test]
fn a_roof_preview_snaps_onto_the_base_walls_top_as_the_server_does() {
    let mut state = state();
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    let wall = SurvivalStructureInfo {
        footprint: 2.7,
        ..structure(30, SurvivalStructureKind::WoodWall, SITE.0 + 4.0, SITE.1)
    };
    state.receive_structures(SurvivalStructures {
        structures: vec![wall.clone()],
        removed: Vec::new(),
    });
    state.mode.placing = Some(SurvivalStructureKind::FlatRoof);
    let builder = (SITE.0, SITE.1);
    // Without the shapes the draw pose stays at the pointer, pending the server.
    state.set_preview(Some((SITE.0 + 6.0, SITE.1, 40.0)), builder, flat);
    assert_eq!(state.mode.preview.unwrap().z, 40.0);
    assert_eq!(state.placement_verdict(), None);
    state.receive_shapes(shapes());
    state.set_preview(Some((SITE.0 + 6.0, SITE.1 + 0.5, 40.0)), builder, flat);
    let preview = state.mode.preview.unwrap();
    // The shared snap: model x extends outward from the wall's top (40 + 2.153359).
    let walls = [shapes()
        .get(SurvivalStructureKind::WoodWall)
        .unwrap()
        .wall_top(
            30,
            SurvivalPose {
                x: wall.x,
                y: wall.y,
                z: wall.z,
                facing: wall.facing,
            },
        )];
    let expected = shapes()
        .get(SurvivalStructureKind::FlatRoof)
        .unwrap()
        .on_wall(&walls[0], 1.0)
        .unwrap();
    assert_eq!(
        (preview.x, preview.y, preview.z, preview.facing),
        (expected.x, expected.y, expected.z, expected.facing)
    );
    assert!(
        (preview.z + 3.2536 - 42.153359).abs() < 0.001,
        "rear beam on the wall"
    );
    let cover = shapes()
        .get(SurvivalStructureKind::FlatRoof)
        .unwrap()
        .covers[0];
    let underside = preview.z + cover.height;
    assert!(
        (1.8..2.0).contains(&(underside - wall.z)),
        "plank canopy clears the survivor after the wall-height change"
    );
    confirm_placement(&mut state, builder, None);
    assert_eq!(
        state.place(),
        Some(SurvivalPlaceStructure {
            kind: SurvivalStructureKind::FlatRoof,
            x: expected.x,
            y: expected.y,
            z: expected.z,
            facing: expected.facing,
        }),
        "the server receives exactly the snapped pose"
    );
    // Far from every wall top: refused with the server's reason.
    state.mode.placing = Some(SurvivalStructureKind::FlatRoof);
    state.set_preview(Some((SITE.0 - 10.0, SITE.1, 40.0)), builder, flat);
    confirm_placement(&mut state, builder, Some(SurvivalBuildError::NoWall));
    assert_eq!(state.place(), None);
    assert_eq!(
        state.take_errors(),
        vec![SurvivalBuildError::NoWall.message()]
    );
}

#[test]
fn a_canvas_roof_preview_rests_its_eave_on_the_new_wall_top() {
    let mut state = state();
    state.receive_claims(SurvivalClaims {
        claims: vec![claim(true)],
    });
    let wall = SurvivalStructureInfo {
        footprint: 2.6,
        ..structure(30, SurvivalStructureKind::WoodWall, SITE.0 + 4.0, SITE.1)
    };
    state.receive_structures(SurvivalStructures {
        structures: vec![wall.clone()],
        removed: Vec::new(),
    });
    let shape_message = shapes();
    state.receive_shapes(shape_message.clone());
    state.mode.placing = Some(SurvivalStructureKind::SlopedRoof);
    let builder = (SITE.0, SITE.1);
    state.set_preview(Some((SITE.0 + 2.0, SITE.1, 40.0)), builder, flat);
    let preview = state.mode.preview.unwrap();
    let wall_top = shape_message
        .get(SurvivalStructureKind::WoodWall)
        .unwrap()
        .wall_top(
            30,
            SurvivalPose {
                x: wall.x,
                y: wall.y,
                z: wall.z,
                facing: wall.facing,
            },
        );
    let expected = shape_message
        .get(SurvivalStructureKind::SlopedRoof)
        .unwrap()
        .on_wall(&wall_top, -1.0)
        .unwrap();
    assert_eq!(
        (preview.x, preview.y, preview.z, preview.facing),
        (expected.x, expected.y, expected.z, expected.facing)
    );
    assert!((preview.z - 0.31 - wall_top.top).abs() < 0.001);
    confirm_placement(&mut state, builder, None);
    assert_eq!(
        state.place(),
        Some(SurvivalPlaceStructure {
            kind: SurvivalStructureKind::SlopedRoof,
            x: expected.x,
            y: expected.y,
            z: expected.z,
            facing: expected.facing,
        })
    );
}

#[test]
fn roofs_cover_the_ground_and_are_the_bases_own_to_fade() {
    let mut state = state();
    state.receive_shapes(shapes());
    let roof = SurvivalStructureInfo {
        facing: std::f32::consts::FRAC_PI_2,
        z: 43.57,
        ..structure(31, SurvivalStructureKind::FlatRoof, SITE.0 + 5.0, SITE.1)
    };
    let tower = structure(32, SurvivalStructureKind::Watchtower, SITE.0 - 20.0, SITE.1);
    let foreign = SurvivalStructureInfo {
        may_use: false,
        ..structure(33, SurvivalStructureKind::FlatRoof, SITE.0 + 30.0, SITE.1)
    };
    let chest = structure(
        34,
        SurvivalStructureKind::StorageChest,
        SITE.0,
        SITE.1 + 6.0,
    );
    state.receive_structures(SurvivalStructures {
        structures: vec![roof, tower, foreign, chest],
        removed: Vec::new(),
    });
    let covers = state.covers();
    let roof_cover = covers.iter().find(|(object, _)| *object == 31).unwrap().1;
    assert!(roof_cover.shelters([SITE.0 + 5.0, SITE.1 + 1.0, 40.0], 10.0));
    assert!(!roof_cover.shelters([SITE.0 + 10.0, SITE.1, 40.0], 10.0));
    assert_eq!(
        covers.iter().filter(|(object, _)| *object == 32).count(),
        2,
        "under its deck and its canopy"
    );
    assert_eq!(
        state.own_roofs(),
        vec![31, 32],
        "not another base's, not a chest"
    );
    assert_eq!(state.scale(SurvivalStructureKind::FlatRoof), 0.8);
    assert_eq!(state.scale(SurvivalStructureKind::Bed), 1.0);
    // The lookout: what the deck gives, until the survivor steps off.
    assert_eq!(state.sight_factor(), 1.0);
    state.receive_lookout(SurvivalLookout {
        tower: Some(32),
        sight_factor: 1.5,
        reach_bonus: 5.0,
        miss_reduction: 10.0,
    });
    assert_eq!(state.sight_factor(), 1.5);
    state.receive_lookout(SurvivalLookout::default());
    assert_eq!(state.lookout, None);
}

#[test]
fn a_roof_hides_the_survivor_only_while_it_is_over_the_head_and_crosses_the_sight_line() {
    let mut state = state();
    state.receive_shapes(shapes());
    let roof = SurvivalStructureInfo {
        z: 39.2323,
        ..structure(31, SurvivalStructureKind::FlatRoof, SITE.0 - 1.5, SITE.1)
    };
    let tower = structure(32, SurvivalStructureKind::Watchtower, SITE.0 - 30.0, SITE.1);
    state.receive_structures(SurvivalStructures {
        structures: vec![roof, tower],
        removed: Vec::new(),
    });
    // Under the roof (feet at 40, head 2 yd up).
    let head = [SITE.0, SITE.1, 42.0];
    assert!(
        state.hides_survivor(31, [SITE.0 + 4.0, SITE.1, 52.0], head),
        "the camera above and behind looks down through it"
    );
    assert!(
        !state.hides_survivor(31, [SITE.0 + 12.0, SITE.1, 42.05], head),
        "a level camera under its eaves"
    );
    assert!(
        !state.hides_survivor(
            31,
            [SITE.0 + 4.0, SITE.1, 52.0],
            [SITE.0 + 20.0, SITE.1, 42.0]
        ),
        "the survivor away from it"
    );
    // At the ladder's foot, under the canopy's edge: neither a low camera nor one behind
    // the posts and below the deck is hidden by it.
    let foot = [SITE.0 - 30.0 + 6.2, SITE.1 + 0.3, 42.0];
    assert!(!state.hides_survivor(32, [foot[0] + 15.0, foot[1], 44.6], foot));
    assert!(!state.hides_survivor(32, [foot[0] - 20.0, foot[1], 45.0], foot));
    // On the deck: the deck underfoot never hides the survivor, the canopy overhead does
    // from above.
    let deck = [SITE.0 - 30.0 + 4.4, SITE.1 + 0.3, 40.0 + 9.2 + 2.0];
    assert!(state.hides_survivor(32, [deck[0] - 14.0, deck[1], deck[2] + 5.0], deck));
    assert!(
        !state.hides_survivor(32, [deck[0] + 20.0, deck[1], deck[2] + 0.2], deck),
        "a level camera under the canopy"
    );
}

#[test]
fn a_segment_crosses_a_box_only_through_it() {
    let roof = ([-3.0, -3.0, 3.0], [3.0, 3.0, 3.6]);
    let head = [0.0, 0.0, 2.0];
    assert!(crosses_box([8.0, 0.0, 9.0], head, roof));
    assert!(!crosses_box([12.0, 0.0, 2.5], head, roof));
    assert!(!crosses_box([8.0, 0.0, 9.0], [20.0, 0.0, 2.0], roof));
    assert!(crosses_box([0.5, 0.5, 20.0], head, roof), "straight down");
}
