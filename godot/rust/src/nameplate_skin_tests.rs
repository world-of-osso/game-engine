//! Nameplate background/fill art by skin: Retail's `uicastingbar` under Modern and
//! Forever's set-1 `uicastingbarc60` members; the soft glow is skin-independent. Forever
//! plates retain Camelot's skull frame and selected ring (Blizzard_NamePlates/Camelot/
//! Blizzard_NamePlateLevelFrame.xml), without numeric levels; Modern has neither.

use std::path::PathBuf;

use game_engine_core::warband_scene_data::AtlasArt;
use ui_toolkit::atlas::resolve_region;

use super::*;
use crate::nameplate_cast_bar::{CastCrops, cast_crops};

fn load_atlas_tables() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

/// A `[left, right, top, bottom]` pixel crop of a `sheet`-sized texture.
fn crop(fdid: u32, sheet: [f32; 2], [left, right, top, bottom]: [f32; 4]) -> AtlasArt {
    AtlasArt {
        fdid,
        tex_coords: [
            left / sheet[0],
            right / sheet[0],
            top / sheet[1],
            bottom / sheet[1],
        ],
    }
}

/// `nameplates-InterruptShield` has no set-1 member: both skins draw UiTextureAtlasMember
/// 5409 on `1300837`.
fn shield() -> AtlasArt {
    crop(1_300_837, [256.0, 256.0], [63.0, 77.0, 194.0, 210.0])
}

/// `uicastingbar.blp` (4505182, 512×256): the background and fill are the crops the client
/// hard-coded before (`[57, 85, 209, 11]` and `[268, 124, 209, 11]`).
#[test]
fn modern_cast_bar_draws_the_retail_uicastingbar_crops() {
    load_atlas_tables();
    let sheet = [512.0, 256.0];
    assert_eq!(
        cast_crops(ActiveSkin::Modern).unwrap(),
        CastCrops {
            background: crop(4_505_182, sheet, [57.0, 266.0, 85.0, 96.0]),
            fill: crop(4_505_182, sheet, [268.0, 477.0, 124.0, 135.0]),
            shield: shield(),
        }
    );
}

/// `uicastingbarc60.blp` (8311977, 512×256), UiTextureAtlasMember 42438, 42447 and 42460
/// of atlas 4246 (set 1): a 211×13 background and the 209×11 fill.
#[test]
fn forever_cast_bar_draws_the_c60_sheet() {
    load_atlas_tables();
    let sheet = [512.0, 256.0];
    assert_eq!(
        cast_crops(ActiveSkin::Forever).unwrap(),
        CastCrops {
            background: crop(8_311_977, sheet, [271.0, 482.0, 100.0, 113.0]),
            fill: crop(8_311_977, sheet, [268.0, 477.0, 157.0, 168.0]),
            shield: shield(),
        }
    );
}

/// The glow stays on the moving fill edge without extending above or below the track.
#[test]
fn nameplate_glow_stays_inside_both_cast_presets_at_the_fill_edge() {
    use crate::nameplate_cast_bar::cast_layout;
    use game_engine_core::nameplate_style_data::NameplateBarThickness;

    for preset in [NameplateBarThickness::Thin, NameplateBarThickness::Thick] {
        let style = NameplateStyle::from_presets(preset, preset);
        for fraction in [0.0, 0.25, 0.5, 1.0] {
            let plate = plate_layout(&style, 1.0, 0.0, ActiveSkin::Modern);
            let layout = cast_layout(&style, fraction, plate.span, plate.bottom);
            assert!(layout.spark.position.y >= layout.background.position.y);
            assert!(layout.spark.end().y <= layout.background.end().y);
            assert!((layout.spark.center().x - layout.fill.end().x).abs() < 1e-5);
        }
    }
}

/// Both skins use the same geometry that positions the rendered health and cast nodes.
#[test]
fn nameplate_cast_row_top_touches_health_bottom_in_both_skins() {
    use crate::nameplate_cast_bar::cast_layout;
    use game_engine_core::nameplate_style_data::NameplateBarThickness::{Thick, Thin};

    for skin in [ActiveSkin::Forever, ActiveSkin::Modern] {
        let level_width = if level_frame_atlases(skin).is_some() {
            LEVEL_INDICATOR_WIDTH
        } else {
            0.0
        };
        for (health, cast) in [(Thick, Thick), (Thin, Thin), (Thick, Thin), (Thin, Thick)] {
            for show_border in [true, false] {
                let style = NameplateStyle {
                    show_border,
                    ..NameplateStyle::from_presets(health, cast)
                };
                let plate = plate_layout(&style, 0.73, level_width, skin);
                let row = cast_layout(&style, 0.3382, plate.span, plate.bottom);
                let health_rect = if show_border { plate.frame } else { plate.fill };
                // The captured health frame had this fractional screen-space bottom.
                let anchor = Vector2::new(770.0, 838.504638671875_f32 - health_rect.end().y);
                let health_bottom = (health_rect.position + anchor).y + health_rect.size.y;
                let cast_top = (row.background.position + anchor).y;
                assert_eq!(
                    cast_top, health_bottom,
                    "{skin:?} {health:?}/{cast:?} border {show_border}"
                );
                assert_eq!(row.fill.position.y, row.background.position.y);
                assert_eq!(row.background.size.y, style.cast_height);
            }
        }
    }
}

/// The Camelot frame's three atlases, members 39470-39472 of atlas 4083 (8165538, 64×64).
#[test]
fn forever_plate_level_frame_draws_the_camelot_level_indicator_atlases() {
    load_atlas_tables();
    let atlases = level_frame_atlases(ActiveSkin::Forever).expect("Forever has a level frame");
    assert_eq!(
        atlases,
        LevelAtlases {
            icon: "ui-hud-nameplates-levelindicator",
            selected: "ui-hud-nameplates-levelindicator-selected",
            skull: "ui-hud-nameplates-levelindicator-skull",
        }
    );
    let sheet = [64.0, 64.0];
    let art = |name| level_art_crop(name, ActiveSkin::Forever).unwrap();
    assert_eq!(
        art(atlases.icon),
        crop(8_165_538, sheet, [27.0, 45.0, 45.0, 63.0])
    );
    assert_eq!(
        art(atlases.selected),
        crop(8_165_538, sheet, [29.0, 47.0, 25.0, 43.0])
    );
    assert_eq!(
        art(atlases.skull),
        crop(8_165_538, sheet, [1.0, 27.0, 25.0, 51.0])
    );
}

/// On the default 188×20 plate (-94..94) the 28×23 frame takes the right 28 px: the health
/// bars end at 66 where the frame begins, the border grows it by 1 and 2 px a side, and the
/// skull is a 23×23 square on its centre (80, 0). The Thin plate's frame is 16 high.
#[test]
fn forever_skull_frame_hangs_on_the_shortened_health_bars_right_end() {
    let style = NameplateStyle::default();
    assert_eq!(
        level_layout(&style),
        LevelLayout {
            frame: Rect2::new(Vector2::new(66.0, -11.5), Vector2::new(28.0, 23.0)),
            selected: Rect2::new(Vector2::new(65.0, -13.5), Vector2::new(30.0, 27.0)),
            skull: Rect2::new(Vector2::new(68.5, -11.5), Vector2::new(23.0, 23.0)),
        }
    );
    let plate = plate_layout(&style, 1.0, 28.0, ActiveSkin::Forever);
    // 160×20 body centred on -14: fill spans -94..66, abutting the 1px frame.
    assert_eq!(plate.fill.position, Vector2::new(-94.0, -10.0));
    assert_eq!(plate.fill.size, Vector2::new(160.0, 20.0));
    assert_eq!(plate.frame.position, Vector2::new(-95.0, -11.0));
    assert_eq!(plate.frame.size, Vector2::new(162.0, 22.0));
    assert_eq!(plate.fill.end().x, level_layout(&style).frame.position.x);
    // The texts keep to the shortened body: the health text ends 2px left of the frame.
    assert_eq!(
        plate.text,
        PlateText::Inside {
            name_left: Vector2::new(-92.0, 0.0),
            health_right: Vector2::new(64.0, 0.0),
        }
    );

    let thin = NameplateStyle {
        health_height: THIN_HEALTH_HEIGHT,
        ..style
    };
    assert_eq!(
        level_layout(&thin).frame,
        Rect2::new(Vector2::new(66.0, -8.0), Vector2::new(28.0, 16.0))
    );
    assert_eq!(
        level_layout(&thin).skull,
        Rect2::new(Vector2::new(72.0, -8.0), Vector2::new(16.0, 16.0))
    );
}

/// Retail 12.1 has no `ui-hud-nameplates-levelindicator` atlas and Mainline plates no
/// level frame: the health bars keep the whole 188 px.
#[test]
fn modern_plate_has_no_level_frame() {
    load_atlas_tables();
    assert_eq!(level_frame_atlases(ActiveSkin::Modern), None);
    assert_eq!(
        resolve_region("ui-hud-nameplates-levelindicator", ActiveSkin::Modern),
        None
    );
    let plate = plate_layout(&NameplateStyle::default(), 1.0, 0.0, ActiveSkin::Modern);
    assert_eq!(plate.fill.position, Vector2::new(-94.0, -9.5));
    assert_eq!(plate.fill.size, Vector2::new(188.0, 19.0));
    assert_eq!(plate.frame.position, Vector2::new(-98.0, -12.5));
    assert_eq!(plate.frame.size, Vector2::new(198.0, 24.0));
    assert_eq!(
        plate.text,
        PlateText::Inside {
            name_left: Vector2::new(-92.0, 0.0),
            health_right: Vector2::new(92.0, 0.0),
        }
    );
}

fn decode_rgba(bytes: &[u8]) -> (png::OutputInfo, Vec<u8>) {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    pixels.truncate(info.buffer_size());
    (info, pixels)
}

#[test]
fn forever_health_gradient_has_reference_stops_without_a_fill_border() {
    for thick in [false, true] {
        let (info, pixels) = decode_rgba(health_fill_bytes(ActiveSkin::Forever, thick));
        let stride = info.width as usize * 4;
        for row in pixels.chunks_exact(stride) {
            assert_eq!(&row[..4], &[74, 74, 74, 255]);
            assert_eq!(&row[stride - 4..], &[144, 144, 144, 255]);
        }
    }
}

#[test]
fn forever_health_edge_is_one_pixel_and_fill_reaches_it() {
    use game_engine_core::nameplate_style_data::NameplateBarThickness::{Thick, Thin};
    for preset in [Thick, Thin] {
        let style = NameplateStyle::from_presets(preset, preset);
        let plate = plate_layout(&style, 1.0, LEVEL_INDICATOR_WIDTH, ActiveSkin::Forever);
        assert_eq!(plate.fill.size, Vector2::new(160.0, style.health_height));
        assert_eq!(plate.fill.position - plate.frame.position, Vector2::ONE);
        assert_eq!(plate.frame.end() - plate.fill.end(), Vector2::ONE);
        let (info, pixels) = decode_rgba(health_frame_bytes(ActiveSkin::Forever, preset == Thick));
        assert_eq!((info.width, info.height), (3, 3));
        for (index, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(
                pixel,
                if index == 4 {
                    &[0, 0, 0, 0]
                } else {
                    &[63, 84, 104, 255]
                }
            );
        }
    }
}

#[test]
fn nameplate_level_one_dummy_is_known_boss_and_plus_ten_are_unknown() {
    use shared::components::Npc;
    let mut replica = Replica::for_tests();
    replica.insert(1, UnitLevel(1));
    replica.insert(1, CreatureClassification::Normal);
    replica.insert(
        1,
        Npc {
            template_id: 44548,
            name: "Training Dummy".into(),
        },
    );
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        Some(1)
    );
    replica.insert(1, CreatureClassification::Elite);
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        Some(1)
    );
    replica.insert(1, CreatureClassification::WorldBoss);
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        Some(0)
    );
    replica.insert(1, CreatureClassification::Normal);
    replica.insert(1, UnitLevel(49));
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        Some(49)
    );
    replica.insert(1, UnitLevel(50));
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        Some(0)
    );
    replica.insert(1, UnitLevel(51));
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        Some(0)
    );
    replica.remove::<UnitLevel>(1);
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(40)),
        None
    );
}

/// A survivor's plate shows its level like a standard player's (survivors level 1-60,
/// game-server survival spec section 21, lead 2026-11-16).
#[test]
fn survivor_plates_show_their_level() {
    use shared::protocol::{SurvivalBackground, SurvivorBackground};
    let mut replica = Replica::for_tests();
    replica.insert(1, UnitLevel(12));
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(12)),
        Some(12)
    );
    replica.insert(1, SurvivorBackground(SurvivalBackground::Builder));
    assert_eq!(
        displayed_plate_level(replica.unit(1).unwrap(), Some(12)),
        Some(12)
    );
}

#[test]
fn forever_selected_level_border_does_not_draw_skull_pixels() {
    load_atlas_tables();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data");
    let selected = level_art_crop(
        "ui-hud-nameplates-levelindicator-selected",
        ActiveSkin::Forever,
    )
    .unwrap();
    let bytes = std::fs::read(root.join(format!("textures/{}.blp", selected.fdid))).unwrap();
    let art = game_engine_core::blp::decode_rgba(&bytes).unwrap();
    let [left, right, top, bottom] = selected.tex_coords;
    let width = ((right - left) * art.width as f32).round() as usize;
    let height = ((bottom - top) * art.height as f32).round() as usize;
    let left = (left * art.width as f32).round() as usize;
    let top = (top * art.height as f32).round() as usize;
    // The ring's central 2x2 is hollow. The stale crop puts the skull's face here.
    for y in [height / 2 - 1, height / 2] {
        for x in [width / 2 - 1, width / 2] {
            assert_eq!(
                art.pixels[((top + y) * art.width as usize + left + x) * 4 + 3],
                0
            );
        }
    }
}
