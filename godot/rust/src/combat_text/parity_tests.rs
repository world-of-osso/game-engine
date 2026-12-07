use super::*;
use game_engine_core::combat_text_options::CombatTextOptions;
use incoming::{Motion, message_for, stack_start_y};

fn event(kind: CombatLogKind, amount: i32) -> CombatLogEvent {
    CombatLogEvent {
        source: Some(1),
        target: Some(2),
        spell_id: Some(133),
        school_mask: 4,
        amount,
        overflow: 0,
        absorbed: 0,
        resisted: 0,
        blocked: 0,
        crit: false,
        glancing: false,
        periodic: false,
        extra_spell_id: None,
        timestamp_unix_ms: 0,
        kind,
    }
}

fn enabled() -> CombatTextOptions {
    CombatTextOptions {
        self_enabled: true,
        ..Default::default()
    }
}

#[test]
fn incoming_is_opt_in_and_separate_from_world_damage_and_periodic_gates() {
    let hit = event(CombatLogKind::Damage, 12345);
    assert!(message_for(&hit, &CombatTextOptions::default(), None).is_none());
    let options = CombatTextOptions {
        world_damage: false,
        periodic: false,
        ..enabled()
    };
    assert_eq!(message_for(&hit, &options, None).unwrap().text, "-12,345");
    assert!(text_for_with_options(&hit, Attacker::Player, &options).is_none());
    let tick = CombatLogEvent {
        periodic: true,
        ..hit
    };
    assert!(text_for_with_options(&tick, Attacker::Player, &enabled()).is_some());
    assert!(text_for_with_options(&tick, Attacker::Player, &options).is_none());
    assert!(message_for(&tick, &options, None).is_some());
}

#[test]
fn incoming_damage_uses_role_colors_not_outgoing_school_colors() {
    let spell = event(CombatLogKind::Damage, 92);
    assert_eq!(
        message_for(&spell, &enabled(), None).unwrap().color,
        [0.79, 0.3, 0.85]
    );
    let melee = CombatLogEvent {
        spell_id: None,
        ..spell
    };
    let message = message_for(&melee, &enabled(), None).unwrap();
    assert_eq!(message.color, [1.0, 0.1, 0.1]);
    assert!(message.stagger);
    assert!(!message.crit);
    let crit = CombatLogEvent {
        crit: true,
        ..melee
    };
    assert!(message_for(&crit, &enabled(), None).unwrap().crit);
    assert!(!message_for(&crit, &enabled(), None).unwrap().stagger);
}

#[test]
fn incoming_heals_keep_effective_amount_and_optional_healer_names() {
    let heal = CombatLogEvent {
        overflow: 200,
        ..event(CombatLogKind::Heal, 12345)
    };
    let plain = message_for(&heal, &enabled(), Some("Alice")).unwrap();
    assert_eq!(plain.text, "+12,345");
    assert_eq!(plain.color, [0.1, 1.0, 0.1]);
    let names = CombatTextOptions {
        friendly_healers: true,
        ..enabled()
    };
    assert_eq!(
        message_for(&heal, &names, Some("Alice")).unwrap().text,
        "+12,345 [Alice]"
    );
    let periodic = CombatLogEvent {
        periodic: true,
        ..heal.clone()
    };
    assert_eq!(
        message_for(&periodic, &names, Some("Alice")).unwrap().text,
        "+12,345"
    );
    let crit_tick = CombatLogEvent {
        crit: true,
        ..periodic
    };
    assert_eq!(
        message_for(&crit_tick, &names, Some("Alice")).unwrap().text,
        "+12,345 [Alice]"
    );
    assert_eq!(
        message_for(
            &CombatLogEvent {
                absorbed: 50,
                ..heal
            },
            &names,
            None
        )
        .unwrap()
        .text,
        "+12,345  (50 absorbed)"
    );
    let absorb_hidden = CombatTextOptions {
        healing_absorb_self: false,
        ..names
    };
    assert_eq!(
        message_for(
            &CombatLogEvent {
                absorbed: 50,
                ..event(CombatLogKind::Heal, 12345)
            },
            &absorb_hidden,
            None,
        )
        .unwrap()
        .text,
        "+12,345"
    );
}

#[test]
fn incoming_avoidance_and_reductions_have_independent_switches() {
    let dodge = event(CombatLogKind::Miss(MissKind::Dodge), 0);
    assert!(message_for(&dodge, &enabled(), None).is_none());
    let avoidance = CombatTextOptions {
        avoidance: true,
        ..enabled()
    };
    assert_eq!(message_for(&dodge, &avoidance, None).unwrap().text, "Dodge");
    let absorb = event(CombatLogKind::Miss(MissKind::Absorb), 0);
    assert!(message_for(&absorb, &avoidance, None).is_none());
    let reductions = CombatTextOptions {
        reductions: true,
        ..enabled()
    };
    assert_eq!(
        message_for(&absorb, &reductions, None).unwrap().text,
        "Absorb"
    );
    for (kind, word) in [
        (MissKind::Miss, "Miss"),
        (MissKind::Parry, "Parry"),
        (MissKind::Immune, "Immune"),
        (MissKind::Evade, "Evade"),
        (MissKind::Deflect, "Deflect"),
        (MissKind::Reflect, "Reflect"),
    ] {
        assert_eq!(
            message_for(&event(CombatLogKind::Miss(kind), 0), &avoidance, None)
                .unwrap()
                .text,
            word
        );
    }
    for (absorbed, resisted, suffix) in [(20, 0, " (20 absorbed)"), (0, 30, " (30 resisted)")] {
        let hit = CombatLogEvent {
            absorbed,
            resisted,
            ..event(CombatLogKind::Damage, 70)
        };
        assert_eq!(message_for(&hit, &enabled(), None).unwrap().text, "-70");
        assert_eq!(
            message_for(&hit, &reductions, None).unwrap().text,
            format!("-70 {suffix}")
        );
    }
    let partial_block = CombatLogEvent {
        blocked: 40,
        ..event(CombatLogKind::Damage, 70)
    };
    let fallback_spell = message_for(&partial_block, &enabled(), None).unwrap();
    assert_eq!(fallback_spell.text, "-70");
    assert_eq!(fallback_spell.color, WHITE);
    let partial_melee = CombatLogEvent {
        spell_id: None,
        ..partial_block.clone()
    };
    assert_eq!(
        message_for(&partial_melee, &enabled(), None).unwrap().text,
        "40 (Block)"
    );
    for blocked in [&partial_block, &partial_melee] {
        assert_eq!(
            message_for(blocked, &reductions, None).unwrap().text,
            "-70  (40 blocked)"
        );
    }
}

fn motion(mode: i32, crit: bool) -> Motion {
    Motion {
        mode,
        crit,
        start: [0.0, 384.0],
        x_dir: 1.0,
        viewport: [1024.0, 768.0],
    }
}

#[test]
fn incoming_rows_stack_in_the_selected_direction_and_scale_with_the_viewport() {
    assert_eq!(stack_start_y(1, 768.0, &[]), 384.0);
    assert_eq!(stack_start_y(1, 768.0, &[384.0]), 358.0);
    assert_eq!(stack_start_y(1, 768.0, &[384.0, 358.0]), 332.0);
    assert_eq!(stack_start_y(2, 768.0, &[384.0]), 410.0);
    assert_eq!(stack_start_y(3, 1536.0, &[384.0]), 366.0);
}

#[test]
fn incoming_scroll_and_fountain_follow_retail_lua_not_world_rise() {
    let up = motion(1, false).frame(0.95);
    assert_eq!(up.position, [512.0, 271.5]);
    assert_eq!(motion(2, false).frame(0.95).position, [512.0, 496.5]);
    let fountain = motion(3, false).frame(0.95);
    assert!((fountain.position[0] - 468.066).abs() < 0.001);
    assert!((fountain.position[1] - 277.934).abs() < 0.001);
    for mode in [1, 2, 3] {
        assert_eq!(motion(mode, true).frame(0.95).position, [512.0, 384.0]);
    }
}

#[test]
fn incoming_standard_scroll_distance_scales_with_viewport_height() {
    let up = Motion {
        viewport: [1280.0, 720.0],
        ..motion(1, false)
    }
    .frame(0.4);
    let down = Motion {
        viewport: [1280.0, 720.0],
        ..motion(2, false)
    }
    .frame(0.4);
    assert!((up.position[1] - 315.5921).abs() < 0.001);
    assert!((down.position[1] - 404.4079).abs() < 0.001);
}

#[test]
fn incoming_crit_font_and_fade_have_their_own_lifetime() {
    let crit = motion(1, true);
    assert_eq!(crit.frame(0.0).height, 30.0);
    assert_eq!(crit.frame(0.05).height, 60.0);
    assert_eq!(crit.frame(0.125).height, 45.0);
    assert!((crit.frame(0.2).height - 30.0).abs() < 1e-4);
    assert_eq!(crit.frame(1.0).height, 30.0);
    let plain = motion(1, false);
    assert_eq!(plain.frame(0.0).height, 25.0);
    assert_eq!(plain.frame(1.3).alpha, 1.0);
    assert!((plain.frame(1.6).alpha - 0.5).abs() < 1e-5);
    assert_eq!(plain.frame(1.9).alpha, 0.0);
}

#[test]
fn outgoing_runtime_cvar_gates_do_not_change_other_event_families() {
    let hit = event(CombatLogKind::Damage, 100);
    let options = CombatTextOptions {
        pet_melee: false,
        world_healing: false,
        ..Default::default()
    };
    assert!(text_for_with_options(&hit, Attacker::PetMelee, &options).is_none());
    assert!(text_for_with_options(&hit, Attacker::PetSpell, &options).is_some());
    assert!(text_for_with_options(&hit, Attacker::Player, &options).is_some());
    assert!(
        text_for_with_options(&event(CombatLogKind::Heal, 100), Attacker::Player, &options)
            .is_none()
    );
}

#[test]
fn world_scale_and_spawn_offsets_are_independent() {
    let defaults = CombatTextOptions::default();
    let offsets = CombatTextOptions {
        screen_y: 0.06,
        crit_screen_y: 0.08,
        ..defaults
    };
    let scaled = CombatTextOptions {
        world_scale: 2.0,
        ..offsets
    };
    for (style, offset) in [(Style::SpellDamage, 0.06), (Style::SpellCrit, 0.08)] {
        let sample = |options| world_frame(style, 0.4, 12.0, 720.0, options).unwrap();
        assert_eq!(style.screen_offset(&offsets), offset);
        assert_eq!(sample(&offsets).em_fraction, sample(&defaults).em_fraction);
        assert_eq!(
            sample(&scaled).em_fraction,
            sample(&defaults).em_fraction * 2.0
        );
    }
}

#[test]
fn a_server_damage_line_with_zero_landed_damage_is_not_a_silent_absorb() {
    let hit = CombatLogEvent {
        absorbed: 260,
        crit: true,
        ..event(CombatLogKind::Damage, 0)
    };
    assert!(message_for(&hit, &enabled(), None).is_none());
    let options = CombatTextOptions {
        reductions: true,
        ..enabled()
    };
    let text = message_for(&hit, &options, None).unwrap();
    assert_eq!(text.text, "Absorb");
    assert!(!text.crit);
    let world = text_for_with_options(&hit, Attacker::Player, &options).unwrap();
    assert_eq!(world.text, "Absorb (260)");
    assert_eq!(world.style, Style::AbsorbCrit);
}

#[test]
fn visible_partial_resist_uses_the_reduction_record_but_hidden_resist_keeps_crit() {
    let hit = CombatLogEvent {
        resisted: 1300,
        crit: true,
        ..event(CombatLogKind::Damage, 9876)
    };
    let options = CombatTextOptions {
        reductions: true,
        ..enabled()
    };
    let shown = message_for(&hit, &options, None).unwrap();
    assert_eq!(shown.text, "-9876  (1300 resisted)");
    assert!(!shown.crit);
    let hidden = message_for(&hit, &enabled(), None).unwrap();
    assert_eq!(hidden.text, "-9,876");
    assert!(hidden.crit);
}

#[test]
fn healing_absorb_keeps_its_own_gate_and_formats_a_fully_absorbed_heal() {
    let heal = CombatLogEvent {
        absorbed: 1600,
        periodic: true,
        crit: true,
        ..event(CombatLogKind::Heal, 0)
    };
    let options = CombatTextOptions {
        friendly_healers: true,
        ..enabled()
    };
    let text = message_for(&heal, &options, Some("Alice")).unwrap();
    assert_eq!(text.text, "+0  (1600 absorbed)");
    assert!(text.crit);
    let off = CombatTextOptions {
        healing_absorb_self: false,
        reductions: true,
        ..options
    };
    assert!(message_for(&heal, &off, Some("Alice")).is_none());
}

#[test]
fn incoming_environmental_damage_uses_self_text_without_a_source_unit() {
    let hit = CombatLogEvent {
        source: None,
        spell_id: None,
        school_mask: 1,
        ..event(
            CombatLogKind::Environmental(shared::protocol::EnvironmentalKind::Falling),
            150,
        )
    };
    let text = message_for(&hit, &enabled(), None).unwrap();
    assert_eq!(text.text, "-150");
    assert_eq!(text.color, [1.0, 0.1, 0.1]);
    assert!(text_for_with_options(&hit, Attacker::Player, &enabled()).is_none());
}

#[test]
fn world_damage_colours_follow_ownership_not_school_and_pet_gates_also_apply_to_misses() {
    let owner_of = |unit| match unit {
        5 => Some(1),
        6 => Some(5),
        _ => None,
    };
    let options = CombatTextOptions::default();
    for school in [1, 2, 4, 8, 16, 32, 64] {
        let hit = CombatLogEvent {
            school_mask: school,
            ..event(CombatLogKind::Damage, 100)
        };
        let attacker = Attacker::from_event(&hit, 1, owner_of).unwrap();
        assert_eq!(
            text_for_with_options(&hit, attacker, &options)
                .unwrap()
                .color,
            WHITE
        );
    }
    let melee = CombatLogEvent {
        source: Some(5),
        spell_id: None,
        ..event(CombatLogKind::Damage, 42)
    };
    let spell = CombatLogEvent {
        source: Some(6),
        ..event(CombatLogKind::Damage, 33)
    };
    let pet = Attacker::from_event(&melee, 1, owner_of).unwrap();
    let guardian = Attacker::from_event(&spell, 1, owner_of).unwrap();
    assert_eq!(
        text_for_with_options(&melee, pet, &options).unwrap().color,
        PET_MELEE_ORANGE
    );
    assert_eq!(
        text_for_with_options(&spell, guardian, &options)
            .unwrap()
            .color,
        PET_SPELL_YELLOW
    );
    let foreign = CombatLogEvent {
        source: Some(9),
        ..spell.clone()
    };
    assert_eq!(Attacker::from_event(&foreign, 1, owner_of), None);
    let miss = CombatLogEvent {
        kind: CombatLogKind::Miss(MissKind::Miss),
        ..melee
    };
    let off = CombatTextOptions {
        pet_melee: false,
        ..options
    };
    assert!(text_for_with_options(&miss, pet, &off).is_none());
    assert_eq!(
        text_for_with_options(&miss, pet, &options).unwrap().text,
        "Miss"
    );
}

#[test]
fn world_avoidance_is_not_the_self_switch_and_uses_the_outcome_word() {
    let options = CombatTextOptions::default();
    for (kind, word) in [
        (MissKind::Miss, "Miss"),
        (MissKind::Dodge, "Dodge"),
        (MissKind::Parry, "Parry"),
        (MissKind::Block, "Block"),
        (MissKind::Resist, "Resist"),
        (MissKind::Immune, "Immune"),
        (MissKind::Deflect, "Deflect"),
        (MissKind::Reflect, "Reflect"),
        (MissKind::Evade, "Evade"),
        (MissKind::Absorb, "Absorb"),
    ] {
        let miss = event(CombatLogKind::Miss(kind), 0);
        let text = text_for_with_options(&miss, Attacker::Player, &options).unwrap();
        assert_eq!(text.text, word);
        let expected = if kind == MissKind::Absorb {
            Style::Absorb
        } else {
            Style::Avoidance
        };
        assert_eq!(text.style, expected);
        let world_off = CombatTextOptions {
            world_damage: false,
            ..options
        };
        assert!(text_for_with_options(&miss, Attacker::Player, &world_off).is_none());
    }
}

#[test]
fn world_reductions_and_overflow_use_the_original_amount_not_remaining_health() {
    let options = CombatTextOptions::default();
    let world = |event: &CombatLogEvent| {
        text_for_with_options(event, Attacker::Player, &options)
            .unwrap()
            .text
    };
    let hit = CombatLogEvent {
        overflow: 610,
        ..event(CombatLogKind::Damage, 800)
    };
    assert_eq!(world(&hit), "800");
    assert_eq!(
        world(&CombatLogEvent {
            absorbed: 50,
            ..hit.clone()
        }),
        "850"
    );
    assert_eq!(world(&CombatLogEvent { blocked: 30, ..hit }), "800 (Block)");
    let heal = CombatLogEvent {
        overflow: 110,
        ..event(CombatLogKind::Heal, 360)
    };
    assert_eq!(world(&heal), "360");
    assert_eq!(message_for(&heal, &enabled(), None).unwrap().text, "+360");
}

#[test]
fn world_amounts_use_full_decimal_digits_with_optional_grouping() {
    let options = CombatTextOptions::default();
    let ungrouped = CombatTextOptions {
        group_amounts: false,
        ..options
    };
    let hit = event(CombatLogKind::Damage, 1_234_567);
    let cases = [
        (hit.clone(), "1,234,567", "1234567"),
        (
            CombatLogEvent { blocked: 50, ..hit },
            "1,234,567 (Block)",
            "1234567 (Block)",
        ),
        (
            CombatLogEvent {
                absorbed: 12_345,
                ..event(CombatLogKind::Damage, 0)
            },
            "Absorb (12,345)",
            "Absorb (12345)",
        ),
        (event(CombatLogKind::Heal, 12_345), "12,345", "12345"),
    ];
    for (event, grouped, plain) in cases {
        let world = |options| text_for_with_options(&event, Attacker::Player, options).unwrap();
        assert_eq!(world(&options).text, grouped);
        assert_eq!(world(&ungrouped).text, plain);
        assert_eq!(world(&options).slot_amount, world(&ungrouped).slot_amount);
    }
}

#[test]
fn self_grouping_switch_preserves_signs_and_raw_lua_reduction_operands() {
    let options = CombatTextOptions {
        reductions: true,
        ..enabled()
    };
    let ungrouped = CombatTextOptions {
        group_amounts: false,
        ..options
    };
    let amount = 1_234_567;
    let cases = [
        (
            event(CombatLogKind::Damage, amount),
            "-1,234,567",
            "-1234567",
        ),
        (event(CombatLogKind::Heal, amount), "+1,234,567", "+1234567"),
        (
            CombatLogEvent {
                absorbed: 1_002,
                ..event(CombatLogKind::Damage, amount)
            },
            "-1234567  (1002 absorbed)",
            "-1234567  (1002 absorbed)",
        ),
    ];
    for (event, grouped, plain) in cases {
        assert_eq!(message_for(&event, &options, None).unwrap().text, grouped);
        assert_eq!(message_for(&event, &ungrouped, None).unwrap().text, plain);
    }
}

#[test]
fn world_hits_fade_and_decelerate_on_their_style_clock() {
    let options = CombatTextOptions::default();
    let frame = |t| world_frame(Style::SpellDamage, t, 12.0, 720.0, &options).unwrap();
    assert_eq!(frame(0.0).alpha, 0.0);
    assert!((frame(0.0375).alpha - 0.5).abs() < 1e-6);
    assert_eq!(frame(0.45).alpha, 1.0);
    assert!((frame(0.6).alpha - 0.5).abs() < 1e-6);
    let middle = frame(0.375);
    assert_eq!(middle.travel_progress, 0.5);
    assert_eq!(middle.drop, 0.09375);
    assert!(world_frame(Style::SpellDamage, 0.75, 12.0, 720.0, &options).is_none());
}

#[test]
fn world_spell_crit_grows_without_changing_font_or_moving_then_fades() {
    let options = CombatTextOptions::default();
    let viewport = 2160.0;
    let crit = |t| world_frame(Style::SpellCrit, t, 12.0, viewport, &options).unwrap();
    let settled = crit(0.3);
    assert!((crit(0.0).em_fraction * viewport * 0.6 - 7.0).abs() < 1e-5);
    assert!((crit(0.1125).em_fraction - 2.0 * settled.em_fraction).abs() < 1e-6);
    assert!((crit(0.16875).em_fraction - 1.5 * settled.em_fraction).abs() < 1e-6);
    assert_eq!(settled.travel_progress, 0.0);
    assert!((crit(1.05).alpha - 0.5).abs() < 1e-6);
    assert!(world_frame(Style::SpellCrit, 1.125, 12.0, viewport, &options).is_none());
}

#[test]
fn world_depth_scaling_retains_a_size_floor_instead_of_infinite_inverse_distance() {
    let options = CombatTextOptions::default();
    let visible = |depth| world_frame(Style::SpellDamage, 0.3, depth, 1080.0, &options).unwrap();
    assert_eq!(visible(2.0).em_fraction, 2.0 * visible(10.0).em_fraction);
    assert_eq!(visible(10.0).em_fraction, visible(15.0).em_fraction);
    assert!((visible(30.0).em_fraction - 0.6 * visible(15.0).em_fraction).abs() < 1e-6);
    assert_eq!(visible(30.0).em_fraction, visible(60.0).em_fraction);
    let word = world_frame(Style::Avoidance, 0.3, 50.0, 540.0, &options).unwrap();
    assert!((word.em_fraction * 540.0 * 0.6 - 7.0).abs() < 1e-6);
}

#[test]
fn world_priority_fills_holes_then_evicts_the_highest_index_with_a_smaller_amount() {
    let plain = |amount| {
        Some(Slot {
            style: Style::SpellDamage,
            amount,
        })
    };
    let heal_crit = Slot {
        style: Style::HealCrit,
        amount: 800,
    };
    let spell_crit = Slot {
        style: Style::SpellCrit,
        amount: 400,
    };
    assert_eq!(
        select_slot(&[plain(200), None, plain(500), plain(300)], spell_crit),
        Some(1)
    );
    assert_eq!(
        select_slot(
            &[plain(200), plain(300), plain(500), plain(400)],
            spell_crit
        ),
        Some(1)
    );
    assert_eq!(
        select_slot(
            &[plain(400), plain(500), plain(500), plain(400)],
            spell_crit
        ),
        None
    );
    assert_eq!(
        select_slot(&[Some(heal_crit), None, Some(spell_crit), None], spell_crit),
        Some(2)
    );
    assert_eq!(
        select_slot(&[Some(heal_crit), None, Some(spell_crit), None], heal_crit),
        Some(1)
    );
}
