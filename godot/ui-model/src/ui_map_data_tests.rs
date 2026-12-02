use std::path::PathBuf;
use std::sync::OnceLock;

use super::*;

const EASTERN_KINGDOMS_MAP: u32 = 0;
const ELWYNN: u32 = 37;
const NORTHSHIRE: u32 = 425;
const EASTERN_KINGDOMS: u32 = 13;
const AZEROTH: u32 = 947;
/// TaxiNodes 582 "Goldshire, Elwynn".
const GOLDSHIRE: [f32; 3] = [-9433.99, 85.149, 57.0];
/// Inside Northshire Abbey's grounds.
const NORTHSHIRE_ABBEY: [f32; 3] = [-8914.0, -133.0, 81.0];

fn catalog() -> &'static UiMapCatalog {
    static CATALOG: OnceLock<UiMapCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let dir = [
            root.join("data/db2/active"),
            root.join("../../data/db2/active"),
        ]
        .into_iter()
        .find(|dir| dir.join("UiMapArtTile.csv").exists())
        .expect("UiMapArtTile.csv export (scripts/export_db2_csv.py)");
        UiMapCatalog::load(&dir).unwrap()
    })
}

fn close(actual: [f32; 2], expected: [f32; 2]) -> bool {
    (actual[0] - expected[0]).abs() < 0.002 && (actual[1] - expected[1]).abs() < 0.002
}

#[test]
fn best_map_is_the_smallest_zone_under_the_player() {
    let catalog = catalog();
    assert_eq!(
        catalog.best_map_for_position(EASTERN_KINGDOMS_MAP, GOLDSHIRE),
        Some(ELWYNN)
    );
    // Retail shows the Northshire starting-area map inside the abbey grounds.
    assert_eq!(
        catalog.best_map_for_position(EASTERN_KINGDOMS_MAP, NORTHSHIRE_ABBEY),
        Some(NORTHSHIRE)
    );
    // Open sea west of the continent still resolves to the continent map.
    assert_eq!(
        catalog.best_map_for_position(EASTERN_KINGDOMS_MAP, [-9000.0, 4000.0, 0.0]),
        Some(EASTERN_KINGDOMS)
    );
}

#[test]
fn zone_zooms_out_to_continent_then_world() {
    let catalog = catalog();
    let lineage = catalog.lineage(ELWYNN);
    assert_eq!(&lineage[..3], &[ELWYNN, EASTERN_KINGDOMS, AZEROTH]);
    assert_eq!(catalog.map(ELWYNN).unwrap().name, "Elwynn Forest");
    assert_eq!(catalog.map(AZEROTH).unwrap().kind, map_type::WORLD);
}

#[test]
fn map_position_matches_retail_coordinates() {
    let catalog = catalog();
    // Retail shows the Goldshire flight master at 41.8, 64.6 on Elwynn Forest.
    let zone = catalog
        .map_position(ELWYNN, EASTERN_KINGDOMS_MAP, GOLDSHIRE)
        .unwrap();
    assert!(close(zone, [0.4178, 0.6456]), "{zone:?}");
    let continent = catalog
        .map_position(EASTERN_KINGDOMS, EASTERN_KINGDOMS_MAP, GOLDSHIRE)
        .unwrap();
    assert!(close(continent, [0.4532, 0.7860]), "{continent:?}");
    let world = catalog
        .map_position(AZEROTH, EASTERN_KINGDOMS_MAP, GOLDSHIRE)
        .unwrap();
    assert!(close(world, [0.8555, 0.6381]), "{world:?}");
    assert_eq!(
        catalog.map_position(ELWYNN, EASTERN_KINGDOMS_MAP, [0.0, 0.0, 0.0]),
        None
    );
}

#[test]
fn released_survivor_stash_uses_the_same_goldshire_position_on_both_maps() {
    use crate::corpse_markers::{corpse_map_pins, corpse_minimap_blips};
    use crate::death_flow::DeathFlow;
    use crate::minimap::{BlipKind, cluster_style};
    use game_engine_core::minimap_data::MinimapView;
    use shared::protocol::{
        DeathPositionSnapshot, DeathSnapshot, DeathStateSnapshot, DeathStateUpdate,
        SurvivalCorpseStash, SurvivalCorpseStashes,
    };
    use ui_toolkit::atlas::ActiveSkin;

    let [x, y, height] = GOLDSHIRE;
    let position = DeathPositionSnapshot {
        map_id: 0,
        x,
        y: height,
        z: -y,
    };
    let mut flow = DeathFlow::default();
    let mut stashes = SurvivalCorpseStashes {
        reach_yd: 5.0,
        stashes: Vec::new(),
    };
    let death = |state| DeathStateUpdate {
        snapshot: Some(DeathSnapshot {
            state,
            corpse: Some(position.clone()),
            graveyard: None,
            can_resurrect_at_corpse: false,
            spirit_healer_available: false,
        }),
        message: None,
        error: None,
    };
    flow.receive(death(DeathStateSnapshot::Dead));
    assert!(corpse_map_pins(&flow, &stashes, catalog(), ELWYNN).is_empty());
    // Survival release respawns alive and the stash retains the prior death position.
    flow.receive(death(DeathStateSnapshot::Alive));
    stashes.stashes.push(SurvivalCorpseStash {
        stash_id: 42,
        owner_character_id: 7,
        owner_name: "Wren".into(),
        position: position.clone(),
        stacks: 3,
        expires_in_secs: 7200,
    });
    let pins = corpse_map_pins(&flow, &stashes, catalog(), ELWYNN);
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].label, "Wren's belongings");
    assert!(close([pins[0].x, pins[0].y], [0.4178, 0.6456]));
    assert!(corpse_map_pins(&flow, &stashes, catalog(), NORTHSHIRE).is_empty());
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        let style = cluster_style(skin);
        let view = MinimapView::new([x - 50.0, -y - 60.0], 0).masked(style.mask);
        let blips = corpse_minimap_blips(&flow, &stashes, &view, 0, style.map_size);
        assert_eq!(blips.len(), 1);
        assert_eq!(blips[0].unit, 42);
        assert_eq!(blips[0].kind, BlipKind::Corpse { edge: false });
        assert!(close(
            blips[0].offset,
            [60.0 / view.diameter, -50.0 / view.diameter]
        ));
        assert!(corpse_minimap_blips(&flow, &stashes, &view, 36, style.map_size).is_empty());
    }
}

#[test]
fn survival_story_places_pin_to_goldshire_without_leaking_to_other_maps() {
    use crate::minimap::BlipKind;
    use crate::survival_story::{story_area_poi_name_at, story_map_pins, story_minimap_blips};
    use crate::ui::screens::world_map_frame_component::MapPinType;
    use game_engine_core::minimap_data::MinimapView;
    use shared::protocol::SurvivalStoryPoi;

    let snapshot = [SurvivalStoryPoi {
        objective_id: 101,
        map_id: EASTERN_KINGDOMS_MAP,
        position: GOLDSHIRE,
        label: "Goldshire".into(),
    }];
    let pins = story_map_pins(catalog(), ELWYNN, &snapshot);
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].pin_type, MapPinType::StoryAreaPoi);
    assert!(close([pins[0].x, pins[0].y], [0.4178, 0.6456]));
    assert_eq!(
        story_area_poi_name_at(&pins, [0.4178, 0.6456], [697., 465.]),
        Some("Goldshire")
    );
    assert!(story_map_pins(catalog(), NORTHSHIRE, &snapshot).is_empty());
    assert!(story_map_pins(catalog(), AZEROTH, &snapshot).is_empty());
    let view = MinimapView::new([GOLDSHIRE[0], -GOLDSHIRE[1]], 0);
    let blips = story_minimap_blips(&view, EASTERN_KINGDOMS_MAP, &snapshot);
    assert_eq!(
        (blips[0].unit, blips[0].kind, blips[0].offset),
        (0, BlipKind::StoryAreaPoi, [0., 0.])
    );
    assert!(story_minimap_blips(&view, 36, &snapshot).is_empty());
}

#[test]
fn survival_story_multiple_sites_of_one_objective_keep_distinct_minimap_pins() {
    use crate::survival_story::{story_map_pins, story_minimap_blips};
    use game_engine_core::minimap_data::MinimapView;
    use shared::protocol::SurvivalStoryPoi;

    const WESTFALL: u32 = 52;
    const FURLBROW: [f32; 3] = [-9878.77, 1358.26, 43.30];
    const MOLSEN: [f32; 3] = [-10031.60, 1274.97, 43.83];
    let granary = |position, label: &str| SurvivalStoryPoi {
        objective_id: 201,
        map_id: EASTERN_KINGDOMS_MAP,
        position,
        label: label.into(),
    };
    let snapshot = [
        granary(FURLBROW, "Furlbrow's Pumpkin Farm"),
        granary(MOLSEN, "The Molsen Farm"),
    ];
    let pins = story_map_pins(catalog(), WESTFALL, &snapshot);
    assert_eq!(
        pins.iter()
            .map(|pin| pin.label.as_str())
            .collect::<Vec<_>>(),
        ["Furlbrow's Pumpkin Farm", "The Molsen Farm"]
    );
    let midpoint = [
        (FURLBROW[0] + MOLSEN[0]) / 2.0,
        -(FURLBROW[1] + MOLSEN[1]) / 2.0,
    ];
    let view = MinimapView::new(midpoint, 0);
    let blips = story_minimap_blips(&view, EASTERN_KINGDOMS_MAP, &snapshot);
    assert_eq!(blips.len(), 2);
    assert_ne!(blips[0].offset, blips[1].offset);
    assert_ne!(
        blips[0].unit, blips[1].unit,
        "both native frame names must be unique"
    );
}

#[test]
fn child_at_finds_the_zone_and_continent_under_the_cursor() {
    let catalog = catalog();
    let on_continent = catalog
        .map_position(EASTERN_KINGDOMS, EASTERN_KINGDOMS_MAP, GOLDSHIRE)
        .unwrap();
    let (zone, rect) = catalog.child_at(EASTERN_KINGDOMS, on_continent).unwrap();
    assert_eq!(zone, ELWYNN);
    // Elwynn's region projected onto the continent.
    assert!(close([rect[0], rect[1]], [0.4184, 0.7322]), "{rect:?}");
    assert!(close([rect[2], rect[3]], [0.0834, 0.0834]), "{rect:?}");

    let on_world = catalog
        .map_position(AZEROTH, EASTERN_KINGDOMS_MAP, GOLDSHIRE)
        .unwrap();
    let (continent, rect) = catalog.child_at(AZEROTH, on_world).unwrap();
    assert_eq!(continent, EASTERN_KINGDOMS);
    // Clipped to where Azeroth draws map 0.
    assert!(close([rect[0], rect[1]], [0.775, 0.2817]), "{rect:?}");
    assert!(close([rect[2], rect[3]], [0.22, 0.4483]), "{rect:?}");
    assert_eq!(catalog.child_at(AZEROTH, [0.02, 0.02]), None);
}

#[test]
fn zone_art_tiles_are_trimmed_to_the_layer() {
    let catalog = catalog();
    let art = catalog.art(ELWYNN).unwrap();
    assert_eq!(art.size, [1002.0, 668.0]);
    assert_ne!(art.highlight_fdid, 0);
    let tiles = art.placed_tiles();
    assert_eq!(tiles.len(), 12);
    let corner = tiles.last().unwrap();
    let (w, h) = (1002.0 - 768.0, 668.0 - 512.0);
    assert_eq!(
        corner.rect,
        [768.0 / 1002.0, 512.0 / 668.0, w / 1002.0, h / 668.0]
    );
    assert_eq!(corner.tex_coords, [0.0, w / 256.0, 0.0, h / 256.0]);
    assert_eq!(
        catalog.art(EASTERN_KINGDOMS).unwrap().placed_tiles().len(),
        150
    );
}

#[test]
fn housing_dedicated_map_follows_assignment_relation_not_names_or_edit_bounds() {
    let maps = catalog();
    assert_eq!(maps.map_for_system(2735, 2).unwrap(), Some(2401));
    assert_eq!(maps.map_for_system(2736, 2).unwrap(), Some(2402));
    assert_eq!(maps.map_for_system(999999, 2).unwrap(), None);
    // Independent UiMapAssignment68589 and NeighborhoodPlot417 source coordinates.
    let actual = maps
        .map_position(2401, 2735, [2942.743896484375, -214.265625, 113.112846])
        .unwrap();
    let expected = [
        (2935.419921875 + 214.265625) / (2935.419921875 + 2454.169921875),
        (4762.5 - 2942.743896484375) / (4762.5 - 1168.75),
    ];
    assert!(close(actual, expected));
    assert!(!maps.art(2401).unwrap().placed_tiles().is_empty());
}
