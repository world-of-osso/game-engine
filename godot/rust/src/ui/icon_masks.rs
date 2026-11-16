//! Retail `MaskTexture` composition: every texture element that declares
//! `mask: IconMask::…` gets its icon alpha-composited with that template's mask, whatever
//! its frame name (portraits, circular item buttons, talent nodes, Trading Post products,
//! Forever chat header glyphs).

use std::collections::HashMap;

use game_engine_core::character_creation_icon_mask_data::{
    PORTRAIT_MASK_FDID, compose_masked_icon, mask_alpha,
};
use game_engine_ui_model::flare_panel::flare_glyph_mask;
use game_engine_ui_model::icon_mask::IconMask;
use godot::global::godot_error;
use image::{GrayImage, RgbaImage};
use ui_toolkit::frame::{Frame, WidgetData};
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::widgets::texture::{DynamicTextureId, TextureSource};

#[derive(Default)]
pub struct IconMasks {
    /// Keyed by mask, FDID and the bits of its normalized crop.
    icons: HashMap<(IconMask, u32, [u32; 4], [u32; 6]), DynamicTextureId>,
    mask_alpha: Option<GrayImage>,
}

impl IconMasks {
    /// Replace the source of each texture that declares a mask with its alpha-composited
    /// image. Failures never fall back to the unmasked art.
    pub fn apply(&mut self, registry: &mut FrameRegistry) {
        self.apply_perks_template(registry);
        let pending: Vec<_> = registry
            .frames_iter()
            .filter_map(|frame| declared_mask(registry, frame))
            .collect();
        for (id, art) in pending {
            let source = self.masked_source(art, registry);
            if let Some(frame) = registry.get_mut(id)
                && let Some(WidgetData::Texture(texture)) = &mut frame.widget_data
            {
                texture.source = source;
                // The masked image is already the cropped region.
                texture.tex_coords = [0.0, 1.0, 0.0, 1.0];
            }
        }
    }

    fn masked_source(
        &mut self,
        art: Result<MaskedArt, String>,
        registry: &mut FrameRegistry,
    ) -> TextureSource {
        // FDID 0 is no icon: an empty portrait ring (`SpellbookFrameState::portrait_fdid`).
        // An empty bar fill (0% progress) draws nothing either.
        let composed = art.and_then(|art| {
            let empty_fill = art.placement.is_some_and(|placement| placement.is_empty());
            if art.fdid == 0 || empty_fill {
                return Ok(None);
            }
            self.masked(&art, registry).map(Some)
        });
        match composed {
            Ok(Some(texture)) => TextureSource::Dynamic(texture),
            Ok(None) => TextureSource::None,
            Err(error) => {
                godot_error!("Icon cannot be masked: {error}");
                TextureSource::None
            }
        }
    }

    fn apply_perks_template(&mut self, registry: &mut FrameRegistry) {
        // Cart IconVignette is a black66% texture clipped by the same56px alpha mask.
        let vignettes: Vec<_> = registry
            .frames_iter()
            .filter(|frame| {
                frame.name.as_deref().is_some_and(|name| {
                    name.starts_with("PerksProgramCart") && name.ends_with("Vignette")
                })
            })
            .map(|frame| frame.id)
            .collect();
        for id in vignettes {
            if let Some(WidgetData::Texture(texture)) = registry
                .get_mut(id)
                .and_then(|frame| frame.widget_data.as_mut())
            {
                texture.vertex_color = [0., 0., 0., 0.66];
            }
        }
        // ToyDetails.xml justifyV=TOP; move into RSX when it exposes vertical justification.
        if let Some(id) = registry.get_by_name("PerksProgramToyDescription")
            && let Some(frame) = registry.get_mut(id)
            && let Some(WidgetData::FontString(text)) = &mut frame.widget_data
        {
            text.justify_v = ui_toolkit::widgets::font_string::JustifyV::Top;
        }
    }

    fn masked(
        &mut self,
        art: &MaskedArt,
        registry: &mut FrameRegistry,
    ) -> Result<DynamicTextureId, String> {
        let MaskedArt {
            mask,
            fdid,
            crop,
            placement,
        } = *art;
        let placement_bits = placement.map_or([0; 6], BarPlacement::bits);
        let key = (mask, fdid, crop.map(f32::to_bits), placement_bits);
        if let Some(id) = self.icons.get(&key) {
            return Ok(*id);
        }
        let mut source = crop_normalized(load_rgba(fdid, "icon")?, crop);
        let masked = match mask {
            IconMask::ForeverStatBar => {
                let placement =
                    placement.ok_or("ForeverStatBar fill is not placed in its bar frame")?;
                compose_stat_bar_fill(source, &load_atlas_mask(mask)?, placement)
            }
            IconMask::SideTab => {
                const ICON_SIZE: u32 = 50;
                const MASK_TOP: u32 = 5;
                let mask = load_atlas_mask(mask)?;
                if mask.dimensions() != (55, 60) {
                    return Err(format!(
                        "common-sidetab-mask size {:?}, expected 55x60",
                        mask.dimensions()
                    ));
                }
                let mask =
                    image::imageops::crop_imm(&mask, 0, MASK_TOP, ICON_SIZE, ICON_SIZE).to_image();
                let icon = image::imageops::resize(
                    &source,
                    ICON_SIZE,
                    ICON_SIZE,
                    image::imageops::FilterType::Triangle,
                );
                compose_masked_icon(icon, &mask)
            }
            IconMask::ForeverGlyph => {
                flare_glyph_mask(&mut source);
                source
            }
            IconMask::PerksProduct => compose_perks_icon(source, &load_atlas_mask(mask)?, 32, 48),
            // FrozenProductContainer resizes Icon64/Mask95. Compose at2x to retain
            // the source-centred15.5px inset instead of rounding an edge.
            IconMask::PerksFrozen => compose_perks_icon(source, &load_atlas_mask(mask)?, 128, 190),
            IconMask::PerksCartItem => {
                // Cart details template: Icon56px and centred Mask56px, no overscan crop.
                let icon =
                    image::imageops::resize(&source, 56, 56, image::imageops::FilterType::Triangle);
                compose_masked_icon(icon, &load_atlas_mask(mask)?)
            }
            IconMask::TalentCircle
            | IconMask::TalentChoice
            | IconMask::TalentChoiceLeft
            | IconMask::TalentChoiceRight
            | IconMask::TalentChoiceFlyout
            | IconMask::JourneyRing
            | IconMask::JourneySquare => compose_masked_icon(source, &load_atlas_mask(mask)?),
            IconMask::JourneyReward => compose_journey_reward_icon(source, &load_atlas_mask(mask)?),
            IconMask::Circle | IconMask::CircularGiantItem | IconMask::GroupFinderButton => {
                let round = match &mut self.mask_alpha {
                    Some(round) => round,
                    empty => empty.insert(mask_alpha(&load_rgba(PORTRAIT_MASK_FDID, "mask")?)),
                };
                match mask {
                    IconMask::CircularGiantItem => compose_circular_giant_item_icon(source, round),
                    IconMask::GroupFinderButton => compose_group_finder_icon(source, round),
                    _ => compose_masked_icon(source, round),
                }
            }
        };
        let id =
            registry.create_dynamic_texture(masked.width(), masked.height(), masked.into_raw())?;
        self.icons.insert(key, id);
        Ok(id)
    }
}

/// A declared mask and the art it clips: a FileDataID and the normalized crop drawn from it,
/// and for a mask anchored to the parent bar, where the texture sits in that bar.
#[derive(Clone, Copy)]
struct MaskedArt {
    mask: IconMask,
    fdid: u32,
    crop: [f32; 4],
    placement: Option<BarPlacement>,
}

/// A bar fill's `[left, top, width, height]` inside its bar frame, and the bar's
/// `[width, height]`, in display units.
#[derive(Clone, Copy)]
struct BarPlacement {
    fill: [f32; 4],
    bar: [f32; 2],
}

impl BarPlacement {
    fn is_empty(self) -> bool {
        self.fill[2] <= 0.0 || self.fill[3] <= 0.0
    }

    fn bits(self) -> [u32; 6] {
        let [left, top, width, height] = self.fill;
        [left, top, width, height, self.bar[0], self.bar[1]].map(f32::to_bits)
    }
}

/// The texture's absolute placement inside its parent frame, which a bar-anchored mask spans.
fn read_bar_placement(registry: &FrameRegistry, frame: &Frame) -> Result<BarPlacement, String> {
    use ui_toolkit::frame::Dimension;
    use ui_toolkit::layout_values::Val;
    let fixed = |dimension: Dimension| match dimension {
        Dimension::Fixed(value) => Ok(value),
        other => Err(format!(
            "bar-anchored mask needs fixed sizes, not {other:?}"
        )),
    };
    let px = |value: Val| match value {
        Val::Px(value) => Ok(value),
        other => Err(format!(
            "bar-anchored mask needs absolute offsets, not {other:?}"
        )),
    };
    let bar = frame
        .parent_id
        .and_then(|id| registry.get(id))
        .ok_or("bar-anchored mask has no bar frame")?;
    Ok(BarPlacement {
        fill: [
            px(frame.position.left)?,
            px(frame.position.top)?,
            fixed(frame.width)?,
            fixed(frame.height)?,
        ],
        bar: [fixed(bar.width)?, fixed(bar.height)?],
    })
}

/// The texture's declared mask, parsed, with the art it clips. A texture already composed
/// (`Dynamic`) or without art has nothing left to mask.
fn declared_mask(
    registry: &FrameRegistry,
    frame: &Frame,
) -> Option<(u64, Result<MaskedArt, String>)> {
    let Some(WidgetData::Texture(texture)) = &frame.widget_data else {
        return None;
    };
    let mask = texture.mask.as_deref()?;
    let art = match &texture.source {
        TextureSource::FileDataId(fdid) => Ok((*fdid, texture.tex_coords)),
        TextureSource::Atlas(name) => read_atlas_art(name, texture.tex_coords),
        _ => return None,
    };
    let art = art.and_then(|(fdid, crop)| {
        let mask: IconMask = mask.parse()?;
        let placement = match mask {
            IconMask::ForeverStatBar => Some(read_bar_placement(registry, frame)?),
            _ => None,
        };
        Ok(MaskedArt {
            mask,
            fdid,
            crop,
            placement,
        })
    });
    Some((frame.id, art))
}

/// The atlas member's FileDataID under the active skin, and its region narrowed by the
/// texture's own `tex_coords`.
pub(super) fn read_atlas_art(name: &str, tex_coords: [f32; 4]) -> Result<(u32, [f32; 4]), String> {
    let region =
        ui_toolkit::atlas::get_region(name).ok_or_else(|| format!("unknown atlas {name}"))?;
    let ui_toolkit::atlas::AtlasSource::FileDataId(fdid) = region.source else {
        return Err(format!("atlas {name} has no FileDataID"));
    };
    let [left, right, top, bottom] = tex_coords;
    let width = region.right - region.left;
    let height = region.bottom - region.top;
    let crop = [
        region.left + left * width,
        region.left + right * width,
        region.top + top * height,
        region.top + bottom * height,
    ];
    Ok((fdid, crop))
}

fn load_atlas_mask(mask: IconMask) -> Result<GrayImage, String> {
    let atlas = match mask {
        IconMask::SideTab => "common-sidetab-mask",
        IconMask::PerksProduct | IconMask::PerksFrozen => "UI-HUD-ActionBar-IconFrame-Mask",
        IconMask::PerksCartItem => "perks-border-square-gold-mask",
        IconMask::TalentCircle => "talents-node-circle-mask",
        IconMask::TalentChoiceLeft => "talents-node-choice-mask-half",
        IconMask::TalentChoice | IconMask::TalentChoiceRight => "talents-node-choice-mask",
        IconMask::TalentChoiceFlyout => "talents-node-choiceflyout-mask",
        IconMask::JourneyRing => "ui-journeys-delve-rewardicon-ring-mask",
        IconMask::JourneySquare => "ui-journeys-delve-rewardicon-square-mask",
        IconMask::JourneyReward => "talents-node-choice-mask",
        IconMask::ForeverStatBar => STAT_BAR_MASK,
        _ => unreachable!("atlas mask only"),
    };
    let region =
        ui_toolkit::atlas::get_region(atlas).ok_or_else(|| format!("missing icon mask {atlas}"))?;
    let ui_toolkit::atlas::AtlasSource::FileDataId(fdid) = region.source else {
        return Err(format!("icon mask {atlas} has no FDID"));
    };
    let crop = [region.left, region.right, region.top, region.bottom];
    let mut image = crop_normalized(load_rgba(fdid, "icon mask")?, crop);
    if mask == IconMask::TalentChoiceRight {
        image = image::imageops::rotate180(&image);
    }
    if matches!(mask, IconMask::JourneyRing | IconMask::JourneySquare) {
        // RenownLevelTemplate:42px icon inside the atlas-sized64px centered mask.
        // Refresh changes mask atlas with IgnoreAtlasSize, preserving that64px rect.
        image = crop_normalized(image, [11. / 64., 53. / 64., 11. / 64., 53. / 64.]);
    }
    Ok(mask_alpha(&image))
}
/// CircularGiantItemButtonTemplate:46px icon,42px mask inset2 (ItemButtonTemplate.xml:23-41).
fn compose_circular_giant_item_icon(source: RgbaImage, round: &GrayImage) -> RgbaImage {
    use image::imageops::{FilterType, replace, resize};
    let source = resize(&source, 46, 46, FilterType::Triangle);
    let circle = resize(round, 42, 42, FilterType::Triangle);
    let mut mask = GrayImage::new(46, 46);
    replace(&mut mask, &circle, 2, 2);
    compose_masked_icon(source, &mask)
}

/// Sample only the icon's span of its larger centred mask.
fn compose_perks_icon(
    source: RgbaImage,
    mask: &GrayImage,
    icon_px: u32,
    mask_px: u32,
) -> RgbaImage {
    use image::imageops::{FilterType, crop_imm, resize};
    let icon = resize(&source, icon_px, icon_px, FilterType::Triangle);
    let coverage = resize(mask, mask_px, mask_px, FilterType::Triangle);
    let inset = (mask_px - icon_px) / 2;
    let coverage = crop_imm(&coverage, inset, inset, icon_px, icon_px).to_image();
    compose_masked_icon(icon, &coverage)
}

/// PVEFrame.xml GroupFinderGroupButtonTemplate:66px icon,62px mask inset2.
fn compose_group_finder_icon(source: RgbaImage, round: &GrayImage) -> RgbaImage {
    use image::imageops::{FilterType, replace, resize};
    let source = resize(&source, 66, 66, FilterType::Triangle);
    let circle = resize(round, 62, 62, FilterType::Triangle);
    let mut mask = GrayImage::new(66, 66);
    replace(&mut mask, &circle, 2, 2);
    compose_masked_icon(source, &mask)
}

/// JourneyProgressRewardCardTemplate:45px icon, centered40px choice mask.
/// Compose at2x to retain its authored2.5px inset rather than rounding one edge.
fn compose_journey_reward_icon(source: RgbaImage, choice: &GrayImage) -> RgbaImage {
    use image::imageops::{FilterType, replace, resize};
    let source = resize(&source, 90, 90, FilterType::Triangle);
    let choice = resize(choice, 80, 80, FilterType::Triangle);
    let mut mask = GrayImage::new(90, 90);
    replace(&mut mask, &choice, 5, 5);
    compose_masked_icon(source, &mask)
}

const STAT_BAR_MASK: &str = "common-stat-bar-Mask";
/// `common-stat-bar-mask-c60` slice caps: `UiTextureAtlasElementSliceData` row 379
/// (element 35760, Forever 1.60.1), 10px left and right around a stretched centre.
const STAT_BAR_MASK_CAPS: (f32, f32) = (10.0, 10.0);
/// Composed fills keep two pixels per display unit, so the masked ends stay smooth.
const STAT_BAR_FILL_PIXELS_PER_UNIT: f32 = 2.0;

/// The bar fill under `common-stat-bar-Mask`: the mask spans the bar (LEFT/RIGHT anchors,
/// three-sliced like the background) at its atlas height, centred, and the fill keeps the
/// part of it its rect covers (ColoredProgressBar.xml:24-32).
fn compose_stat_bar_fill(
    source: RgbaImage,
    mask: &GrayImage,
    placement: BarPlacement,
) -> RgbaImage {
    use image::imageops::{FilterType, resize};
    let [fill_left, fill_top, fill_width, fill_height] = placement.fill;
    let [bar_width, bar_height] = placement.bar;
    let mask_size = ui_toolkit::atlas::get_region(STAT_BAR_MASK)
        .map_or((mask.width() as f32, mask.height() as f32), |region| {
            (region.width, region.height)
        });
    let mask_top = (bar_height - mask_size.1) / 2.0;
    let width = (fill_width * STAT_BAR_FILL_PIXELS_PER_UNIT)
        .round()
        .max(1.0) as u32;
    let height = (fill_height * STAT_BAR_FILL_PIXELS_PER_UNIT)
        .round()
        .max(1.0) as u32;
    let mut fill = resize(&source, width, height, FilterType::Triangle);
    for (x, y, pixel) in fill.enumerate_pixels_mut() {
        let bar_x = fill_left + (x as f32 + 0.5) / STAT_BAR_FILL_PIXELS_PER_UNIT;
        let bar_y = fill_top + (y as f32 + 0.5) / STAT_BAR_FILL_PIXELS_PER_UNIT;
        let mask_x = three_slice_unit(bar_x, bar_width, mask_size.0, STAT_BAR_MASK_CAPS);
        let mask_y = bar_y - mask_top;
        let coverage = sample_mask(mask, mask_x / mask_size.0, mask_y / mask_size.1);
        pixel[3] = (u16::from(pixel[3]) * u16::from(coverage) / 255) as u8;
    }
    fill
}

/// The art unit a three-sliced `art_width` piece draws at `x` of a `span`-wide stretch.
fn three_slice_unit(x: f32, span: f32, art_width: f32, (left, right): (f32, f32)) -> f32 {
    if x < left {
        x
    } else if x >= span - right {
        art_width - (span - x)
    } else {
        left + (x - left) / (span - left - right) * (art_width - left - right)
    }
}

/// The mask's coverage at normalized `(u, v)`; nothing outside it (CLAMPTOBLACKADDITIVE).
fn sample_mask(mask: &GrayImage, u: f32, v: f32) -> u8 {
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return 0;
    }
    let x = (u * mask.width() as f32) as u32;
    let y = (v * mask.height() as f32) as u32;
    mask.get_pixel(x, y)[0]
}

/// The (left, right, top, bottom) normalized region of `image`.
pub(super) fn crop_normalized(image: RgbaImage, crop: [f32; 4]) -> RgbaImage {
    if crop == [0.0, 1.0, 0.0, 1.0] {
        return image;
    }
    let (width, height) = (image.width() as f32, image.height() as f32);
    let x = (crop[0] * width).round() as u32;
    let y = (crop[2] * height).round() as u32;
    let w = ((crop[1] - crop[0]) * width).round() as u32;
    let h = ((crop[3] - crop[2]) * height).round() as u32;
    image::imageops::crop_imm(&image, x, y, w, h).to_image()
}

pub(super) fn load_rgba(fdid: u32, role: &str) -> Result<RgbaImage, String> {
    let path = game_engine_ui_model::paths::resolve_data_path(format!("textures/{fdid}.blp"));
    let bytes =
        std::fs::read(&path).map_err(|error| format!("{role} {}: {error}", path.display()))?;
    let rgba = game_engine_core::blp::decode_rgba(&bytes)
        .map_err(|error| format!("{role} FDID {fdid}: {error}"))?;
    if rgba.width == 0 || rgba.height == 0 {
        return Err(format!("{role} FDID {fdid} has zero dimensions"));
    }
    RgbaImage::from_raw(rgba.width, rgba.height, rgba.pixels)
        .ok_or_else(|| format!("{role} FDID {fdid} has invalid RGBA size"))
}

#[cfg(test)]
mod tests {
    use game_engine_core::character_creation_icon_mask_data::{
        PORTRAIT_MASK_FDID, compose_masked_icon, mask_alpha,
    };
    use game_engine_ui_model::bag_frame_component::{
        BACKPACK_PORTRAIT, BagContainerState, BagFrameState, bag_frame_screen,
    };
    use game_engine_ui_player_spells::spellbook_frame_component::{
        SpellbookFrameState, spellbook_frame_screen,
    };
    use image::RgbaImage;
    use ui_toolkit::frame::WidgetData;
    use ui_toolkit::registry::FrameRegistry;
    use ui_toolkit::screen::{Screen, SharedContext};
    use ui_toolkit::widgets::texture::TextureSource;

    use game_engine_ui_model::icon_mask::IconMask;

    use super::{IconMasks, crop_normalized};

    fn texture(fdid: u32) -> RgbaImage {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../data/textures/{fdid}.blp"));
        let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        let image = game_engine_core::blp::decode_rgba(&bytes).unwrap();
        RgbaImage::from_raw(image.width, image.height, image.pixels).unwrap()
    }

    #[test]
    fn trading_post_icons_use_product_and_frozen_source_mask_ratios_in_both_skins() {
        use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            for fdid in [135729u32, 2957417, 135411] {
                let mut registry = FrameRegistry::new(1920., 1080.);
                Screen::new(move |_| ui_toolkit::rsx! {
                    texture { name:"PerksProgramIcon4", texture_fdid:fdid, mask:IconMask::PerksProduct, width:32.0, height:32.0 }
                    texture { name:"PerksProgramFrozenIcon", texture_fdid:fdid, mask:IconMask::PerksFrozen, width:64.0, height:64.0 }
                }).sync(&SharedContext::new(), &mut registry);
                IconMasks::default().apply(&mut registry);
                for name in ["PerksProgramIcon4", "PerksProgramFrozenIcon"] {
                    assert_perks_mask_alpha(&registry, name, fdid, skin);
                }
            }
        }
    }

    #[test]
    fn suggested_real_icons_cut_corners_without_changing_the_centre() {
        use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        // Compositor fixtures use real AdventureJournal642/227 icon payloads, not realm eligibility.
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            let mut registry = FrameRegistry::new(1920., 1080.);
            Screen::new(|_| ui_toolkit::rsx! {
                texture { name: "JournalSuggestion642Texture", texture_fdid: 4696085, mask: IconMask::Circle, width: 64., height: 64. }
                texture { name: "JournalSuggestion227Texture", texture_fdid: 133201, mask: IconMask::Circle, width: 64., height: 64. }
            }).sync(&SharedContext::new(), &mut registry);
            IconMasks::default().apply(&mut registry);
            for (name, fdid) in [
                ("JournalSuggestion642Texture", 4696085),
                ("JournalSuggestion227Texture", 133201),
            ] {
                let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
                let Some(WidgetData::Texture(rendered)) = &frame.widget_data else {
                    panic!("suggestion icon")
                };
                let image = match rendered.source {
                    TextureSource::FileDataId(fdid) => texture(fdid),
                    TextureSource::Dynamic(id) => {
                        let pixels = registry.dynamic_texture(id).unwrap();
                        RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone())
                            .unwrap()
                    }
                    _ => panic!("Authored icon pixels missing"),
                };
                assert_eq!(image.get_pixel(0, 0)[3], 0, "{skin:?} {name} corner");
                let source = texture(fdid);
                let centre = (image.width() / 2, image.height() / 2);
                assert_eq!(
                    image.get_pixel(centre.0, centre.1),
                    source.get_pixel(centre.0, centre.1),
                    "{skin:?} {name} authored centre"
                );
            }
        }
    }

    #[test]
    fn forever_character_mode_icons_use_the_c60_side_tab_mask() {
        use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        set_thread_skin(ActiveSkin::Forever);

        let mut registry = FrameRegistry::new(1920., 1080.);
        Screen::new(|_| {
            ui_toolkit::rsx! {
                texture {
                    name: "CharacterFrameTab2Icon",
                    texture_fdid: 8_197_103,
                    mask: IconMask::SideTab,
                    width: 50.0,
                    height: 50.0,
                    tex_coords: "0.03125,0.96875,0.03125,0.96875",
                }
                texture {
                    name: "CharacterFrameTab5Icon",
                    texture_fdid: 8_197_078,
                    mask: IconMask::SideTab,
                    width: 50.0,
                    height: 50.0,
                    tex_coords: "0.03125,0.96875,0.03125,0.96875",
                }
            }
        })
        .sync(&SharedContext::new(), &mut registry);
        IconMasks::default().apply(&mut registry);

        for (name, fdid) in [
            ("CharacterFrameTab2Icon", 8_197_103),
            ("CharacterFrameTab5Icon", 8_197_078),
        ] {
            let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
            let Some(WidgetData::Texture(rendered)) = &frame.widget_data else {
                panic!("{name} artwork")
            };
            let TextureSource::Dynamic(id) = rendered.source else {
                panic!("{name} is not masked: {:?}", rendered.source)
            };
            let pixels = registry.dynamic_texture(id).unwrap();
            let image =
                RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone()).unwrap();
            let source = image::imageops::resize(
                &crop_normalized(texture(fdid), [0.03125, 0.96875, 0.03125, 0.96875]),
                50,
                50,
                image::imageops::FilterType::Triangle,
            );
            assert_eq!((image.width(), image.height()), (50, 50));
            assert_eq!(image.get_pixel(25, 25), source.get_pixel(25, 25));
            assert_eq!(image.get_pixel(0, 0)[3], 0, "{name} mask corner");
        }
    }

    #[test]
    fn journeys_real_icons_cut_mask_corners_and_preserve_the_centre() {
        use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            let mut registry = FrameRegistry::new(1920., 1080.);
            Screen::new(|_| ui_toolkit::rsx! {
                texture {name:"JourneyRenownLevel2ringIcon",texture_fdid:135729,mask:IconMask::JourneyRing,width:42.0,height:42.0}
                texture {name:"JourneyRenownLevel3squareIcon",texture_fdid:135729,mask:IconMask::JourneySquare,width:42.0,height:42.0}
                texture {name:"JourneyReward622Icon",texture_fdid:135729,mask:IconMask::JourneyReward,width:45.0,height:45.0}
            }).sync(&SharedContext::new(),&mut registry);
            IconMasks::default().apply(&mut registry);
            for name in [
                "JourneyRenownLevel2ringIcon",
                "JourneyRenownLevel3squareIcon",
                "JourneyReward622Icon",
            ] {
                let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
                let Some(WidgetData::Texture(rendered)) = &frame.widget_data else {
                    panic!("icon")
                };
                let image = match rendered.source {
                    TextureSource::FileDataId(fdid) => texture(fdid),
                    TextureSource::Dynamic(id) => {
                        let pixels = registry.dynamic_texture(id).unwrap();
                        RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone())
                            .unwrap()
                    }
                    _ => panic!("authored icon must retain centre pixels"),
                };
                assert_eq!(image.get_pixel(0, 0)[3], 0, "{skin:?} {name} corner");
                assert_eq!(
                    image.get_pixel(image.width() - 1, image.height() - 1)[3],
                    0,
                    "{name} opposite corner"
                );
                assert!(
                    image.get_pixel(image.width() / 2, image.height() / 2)[3] > 200,
                    "{name} centre"
                );
                if name == "JourneyRenownLevel2ringIcon" {
                    assert_eq!(
                        image.get_pixel(image.width() / 10, image.height() / 10)[3],
                        0,
                        "ring diagonal outside circle"
                    );
                }
                if name == "JourneyReward622Icon" {
                    assert_eq!(
                        image.get_pixel(0, image.height() / 2)[3],
                        0,
                        "40px mask inside45px icon"
                    );
                }
            }
        }
    }

    fn dynamic_icon_pixels(registry: &FrameRegistry, name: &str) -> RgbaImage {
        let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
        let Some(WidgetData::Texture(icon)) = &frame.widget_data else {
            panic!("icon");
        };
        let TextureSource::Dynamic(id) = icon.source else {
            panic!("{name} must use its authored mask");
        };
        let pixels = registry.dynamic_texture(id).unwrap();
        RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone()).unwrap()
    }

    fn assert_perks_mask_alpha(
        registry: &FrameRegistry,
        name: &str,
        fdid: u32,
        skin: ui_toolkit::atlas::ActiveSkin,
    ) {
        let rgba = dynamic_icon_pixels(registry, name);
        use image::imageops::{FilterType, crop_imm, resize};
        // Ordinary rows use32/48; FrozenProductContainer.OnLoad uses64/95.
        // Compare frozen pixels at2x to retain the centred15.5px inset.
        let (icon_px, mask_px) = if name == "PerksProgramFrozenIcon" {
            (128, 190)
        } else {
            (32, 48)
        };
        let icon = resize(
            &super::load_rgba(fdid, "fixture icon").unwrap(),
            icon_px,
            icon_px,
            FilterType::Triangle,
        );
        let mask = resize(
            &super::load_atlas_mask(IconMask::PerksProduct).unwrap(),
            mask_px,
            mask_px,
            FilterType::Triangle,
        );
        let inset = (mask_px - icon_px) / 2;
        let coverage = crop_imm(&mask, inset, inset, icon_px, icon_px).to_image();
        let rendered = resize(&rgba, icon_px, icon_px, FilterType::Triangle);
        for y in 0..icon_px {
            for x in 0..icon_px {
                let expected = (u16::from(icon.get_pixel(x, y)[3])
                    * u16::from(coverage.get_pixel(x, y)[0])
                    / 255) as u8;
                assert_eq!(
                    rendered.get_pixel(x, y)[3],
                    expected,
                    "{skin:?} {name} FDID{fdid} alpha at ({x},{y}), centred{mask_px}:{icon_px} mask"
                );
            }
        }
        assert!(
            rendered.get_pixel(icon_px / 2, icon_px / 2)[3] > 200,
            "opaque centre {skin:?}"
        );
    }

    #[test]
    fn trading_post_cart_item_mask_preserves_the_source_56_to_56_ratio() {
        use image::imageops::{FilterType, resize};
        use ui_toolkit::{
            atlas::{ActiveSkin, AtlasSource, set_thread_skin},
            screen::{Screen, SharedContext},
        };
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            let mut registry = FrameRegistry::new(1920., 1080.);
            Screen::new(|_| ui_toolkit::rsx! {
                texture { name:"PerksProgramCartItem4Icon",texture_fdid:135729u32,mask:IconMask::PerksCartItem,width:56.0,height:56.0 }
                texture { name:"PerksProgramCartSubItem4_189869Icon",texture_fdid:135729u32,mask:IconMask::PerksCartItem,width:56.0,height:56.0 }
            }).sync(&SharedContext::new(), &mut registry);
            IconMasks::default().apply(&mut registry);
            let rendered = resize(
                &dynamic_icon_pixels(&registry, "PerksProgramCartItem4Icon"),
                56,
                56,
                FilterType::Triangle,
            );
            let member = resize(
                &dynamic_icon_pixels(&registry, "PerksProgramCartSubItem4_189869Icon"),
                56,
                56,
                FilterType::Triangle,
            );
            assert_eq!(
                rendered, member,
                "ensemble members use the same authored56px mask"
            );
            let icon = resize(
                &super::load_rgba(135729, "cart icon fixture").unwrap(),
                56,
                56,
                FilterType::Triangle,
            );
            let region = ui_toolkit::atlas::get_region("perks-border-square-gold-mask").unwrap();
            let AtlasSource::FileDataId(fdid) = region.source else {
                panic!("cart mask FDID");
            };
            let crop = [region.left, region.right, region.top, region.bottom];
            let mask = resize(
                &mask_alpha(&super::crop_normalized(
                    super::load_rgba(fdid, "cart mask fixture").unwrap(),
                    crop,
                )),
                56,
                56,
                FilterType::Triangle,
            );
            for y in 0..56 {
                for x in 0..56 {
                    let expected = (u16::from(icon.get_pixel(x, y)[3])
                        * u16::from(mask.get_pixel(x, y)[0])
                        / 255) as u8;
                    assert_eq!(
                        rendered.get_pixel(x, y)[3],
                        expected,
                        "{skin:?} Cart Icon/Mask56:56 alpha({x},{y})"
                    );
                }
            }
            assert!(
                rendered.get_pixel(28, 28)[3] > 200,
                "visible cart icon centre"
            );
        }
    }

    #[test]
    fn trading_post_mask_change_keeps_round_class_and_bag_pixels_unchanged() {
        use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let round = mask_alpha(&texture(PORTRAIT_MASK_FDID));
        for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
            set_thread_skin(skin);
            let mut registry = FrameRegistry::new(1920., 1080.);
            Screen::new(|_| ui_toolkit::rsx! {
                texture { name:"Class_1_Icon",texture_fdid:626008,mask:IconMask::Circle,width:67.0,height:67.0 }
                texture { name:"CharacterBag0SlotIconTexture",texture_fdid:133633,mask:IconMask::Circle,width:24.0,height:24.0,
                    tex_coords:"0.06666667,0.8666667,0.06666667,0.8666667" }
            }).sync(&SharedContext::new(), &mut registry);
            IconMasks::default().apply(&mut registry);
            let class = compose_masked_icon(texture(626008), &round);
            assert_eq!(
                dynamic_icon_pixels(&registry, "Class_1_Icon"),
                class,
                "{skin:?} class baseline"
            );
            // CircularItemButtonTemplate:30px owner, TL+2/BR-4 =>24px cropped icon.
            let bag =
                super::crop_normalized(texture(133633), [2. / 30., 26. / 30., 2. / 30., 26. / 30.]);
            let bag = compose_masked_icon(bag, &round);
            assert_eq!(
                dynamic_icon_pixels(&registry, "CharacterBag0SlotIconTexture"),
                bag,
                "{skin:?} bag baseline"
            );
        }
    }

    #[test]
    fn trading_post_missing_icon_source_never_renders_a_substitute() {
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut registry = FrameRegistry::new(1920., 1080.);
        Screen::new(|_| ui_toolkit::rsx! {
            texture { name:"PerksProgramIcon4", texture_fdid:4294967295u32, mask:IconMask::PerksProduct, width:32.0, height:32.0 }
        }).sync(&SharedContext::new(), &mut registry);
        IconMasks::default().apply(&mut registry);
        let frame = registry
            .get(registry.get_by_name("PerksProgramIcon4").unwrap())
            .unwrap();
        let Some(WidgetData::Texture(icon)) = &frame.widget_data else {
            panic!("icon");
        };
        assert!(matches!(icon.source, TextureSource::None));
    }

    #[test]
    fn professions_specialization_icons_cut_corners_with_authored_circle_mask() {
        use game_engine_ui_professions::professions_frame::{
            ProfessionPage, ProfessionView, professions_screen,
        };
        use shared::protocol::*;
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let unlock = ProfessionSpecNodeSnapshot {
            node_id: 28546,
            entry_id: 36338,
            name: "Leather Armor Crafting".into(),
            description: String::new(),
            icon: 4635265,
            spell_id: 0,
            rank: 1,
            granted_rank: 0,
            max_rank: 1,
            pos_x: 0,
            pos_y: 0,
            kind: 1,
            available: false,
            unavailable_reason: None,
            costs: vec![],
            path: None,
            perk: None,
        };
        let mut knowledge = unlock.clone();
        knowledge.entry_id = 36327;
        knowledge.rank = 0;
        knowledge.max_rank = 30;
        knowledge.available = true;
        let mut view = ProfessionView {
            page: ProfessionPage::Specializations,
            profession_name: "Leatherworking".into(),
            ..Default::default()
        };
        view.book.visible = true;
        view.specializations.selected_tree = Some(350);
        view.specializations.selected_node = Some(28546);
        view.specializations.snapshot = Some(ProfessionSpecializationsSnapshot {
            skill_line: 2830,
            knowledge_currency_id: 2025,
            knowledge_available: 1,
            currencies: vec![ProfessionSpecCurrencySnapshot {
                trait_currency_id: 9,
                currency_id: 2025,
                available: 1,
            }],
            trees: vec![ProfessionSpecTreeSnapshot {
                tree_id: 350,
                name: "Leather Armor Crafting".into(),
                root_node_id: 28546,
                unlocked: true,
                nodes: vec![unlock, knowledge],
                edges: vec![],
            }],
        });
        let mut shared = SharedContext::new();
        shared.insert(view);
        let mut registry = FrameRegistry::new(1280.0, 900.0);
        Screen::new(professions_screen).sync(&shared, &mut registry);
        IconMasks::default().apply(&mut registry);
        for name in ["ProfessionSpecNode28546Icon", "ProfessionSpecDetailedIcon"] {
            let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
            let Some(WidgetData::Texture(rendered)) = &frame.widget_data else {
                panic!("path icon texture")
            };
            let rgba = match rendered.source {
                TextureSource::FileDataId(fdid) => texture(fdid),
                TextureSource::Dynamic(id) => {
                    let pixels = registry.dynamic_texture(id).unwrap();
                    RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone()).unwrap()
                }
                _ => panic!("path icon must retain its authored pixels"),
            };
            assert_eq!(rgba.get_pixel(0, 0)[3], 0, "{name} top-left corner");
            assert_eq!(
                rgba.get_pixel(rgba.width() / 10, rgba.height() / 10)[3],
                0,
                "{name} diagonal outside circle"
            );
            assert_eq!(
                rgba.get_pixel(rgba.width() - 1, rgba.height() - 1)[3],
                0,
                "{name} bottom-right corner"
            );
            assert!(
                rgba.get_pixel(rgba.width() / 2, rgba.height() / 2)[3] > 200,
                "{name} opaque centre"
            );
        }
    }

    #[test]
    fn talent_tree3_choice_icons_use_authored_half_over_full_octagon_masks() {
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(|_| ui_toolkit::rsx! {
            texture { name:"TalentNode62087Entry80143ChoiceLeftIcon", texture_fdid:135729, mask:IconMask::TalentChoiceLeft, width:36.0, height:36.0 }
            texture { name:"TalentNode62087Entry134199ChoiceRightIcon", texture_fdid:135729, mask:IconMask::TalentChoiceRight, width:36.0, height:36.0 }
        }).sync(&SharedContext::new(), &mut registry);
        IconMasks::default().apply(&mut registry);
        let images: Vec<_> = [
            "TalentNode62087Entry80143ChoiceLeftIcon",
            "TalentNode62087Entry134199ChoiceRightIcon",
        ]
        .into_iter()
        .map(|name| {
            let frame = registry.get(registry.get_by_name(name).unwrap()).unwrap();
            let Some(WidgetData::Texture(texture)) = &frame.widget_data else {
                panic!("choice icon")
            };
            let TextureSource::Dynamic(id) = texture.source else {
                panic!("choice icon must be masked")
            };
            let image = registry.dynamic_texture(id).unwrap();
            RgbaImage::from_raw(image.width, image.height, image.rgba8.clone()).unwrap()
        })
        .collect();
        for image in &images {
            assert_eq!(image.get_pixel(0, 0)[3], 0);
        }
        let (w, h) = images[0].dimensions();
        assert!(images[0].get_pixel(w / 4, h / 2)[3] > 200);
        assert_eq!(images[0].get_pixel(3 * w / 4, h / 2)[3], 0);
        // Retail Icon2Mask is a full octagon below IconSplitMask's left half.
        assert!(images[1].get_pixel(w / 4, h / 2)[3] > 200);
        assert!(images[1].get_pixel(3 * w / 4, h / 2)[3] > 200);
        // Preserve decoded authentic art for the visual audit, not generated art.
        if let Ok(directory) = std::env::var("TALENT_TREE3_DECODE_DIR") {
            for fdid in [8116735, 4641164, 4633071, 4638369] {
                let image = texture(fdid);
                let header = format!(
                    "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
                    image.width(),
                    image.height()
                );
                let bytes = [header.as_bytes(), image.as_raw()].concat();
                std::fs::write(
                    std::path::Path::new(&directory).join(format!("atlas-{fdid}.pam")),
                    bytes,
                )
                .unwrap();
            }
        }
    }

    /// The open backpack's portrait is its bag icon, and its template declares the
    /// `TempPortraitAlphaMask` circle: the composed image is transparent in the corners and
    /// keeps the icon's pixels in the middle.
    #[test]
    fn container_portrait_is_the_bag_icon_masked_round() {
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut ctx = SharedContext::new();
        ctx.insert(BagFrameState {
            bags: vec![BagContainerState {
                bag_index: 0,
                title: "Backpack".into(),
                portrait_fdid: Some(BACKPACK_PORTRAIT),
                slots: Vec::new(),
                visible: true,
            }],
            ..Default::default()
        });
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(bag_frame_screen).sync(&ctx, &mut registry);
        let declared: Vec<_> = registry
            .frames_iter()
            .filter_map(|frame| match &frame.widget_data {
                Some(WidgetData::Texture(texture)) => texture
                    .mask
                    .as_deref()
                    .map(|mask| (frame.name.clone().unwrap_or_default(), mask.to_owned())),
                _ => None,
            })
            .collect();
        assert_eq!(
            declared,
            [("ContainerFrame0Portrait".to_owned(), "Circle".to_owned())],
            "one masked texture: the portrait"
        );
        IconMasks::default().apply(&mut registry);
        let masked = dynamic_icon_pixels(&registry, "ContainerFrame0Portrait");
        let expected = compose_masked_icon(
            texture(BACKPACK_PORTRAIT),
            &mask_alpha(&texture(PORTRAIT_MASK_FDID)),
        );
        assert_eq!(
            masked, expected,
            "the composed portrait is the masked bag icon"
        );
        let (w, h) = masked.dimensions();
        assert_eq!(masked.get_pixel(0, 0)[3], 0, "corner cut away");
        assert_eq!(masked.get_pixel(w - 1, h - 1)[3], 0, "corner cut away");
        assert!(masked.get_pixel(w / 2, h / 2)[3] > 200, "centre kept");
    }

    /// The mask belongs to the element: a portrait-named texture without one stays square,
    /// and a texture whose name says nothing is masked once it declares one.
    #[test]
    fn masks_follow_the_declaration_not_the_frame_name() {
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(|_| ui_toolkit::rsx! {
            texture { name:"ProfessionsPortrait", texture_fdid:618_976, width:58.0, height:58.0 }
            texture { name:"BrandNewPanelArt", texture_fdid:618_976, mask:IconMask::Circle, width:58.0, height:58.0 }
        })
        .sync(&SharedContext::new(), &mut registry);
        IconMasks::default().apply(&mut registry);
        let frame = registry
            .get(registry.get_by_name("ProfessionsPortrait").unwrap())
            .unwrap();
        let Some(WidgetData::Texture(unmasked)) = &frame.widget_data else {
            panic!("portrait texture");
        };
        assert_eq!(unmasked.source, TextureSource::FileDataId(618_976));
        let masked = dynamic_icon_pixels(&registry, "BrandNewPanelArt");
        let (w, h) = masked.dimensions();
        assert_eq!(
            masked.get_pixel(0, 0)[3],
            0,
            "declared circle cuts the corner"
        );
        assert!(masked.get_pixel(w / 2, h / 2)[3] > 200, "centre kept");
    }

    /// The Forever bar fill shows only where the bar's `common-stat-bar-Mask` covers it:
    /// the mask's rounded left end hides the fill's first column on its lower rows, and a
    /// 0% fill draws nothing (ColoredProgressBar.xml:15-32).
    #[test]
    fn forever_bar_fill_is_clipped_by_the_bar_mask() {
        use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        set_thread_skin(ActiveSkin::Forever);
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(|_| ui_toolkit::rsx! {
            r#frame { name:"Bar", width:160.0, height:29.0, pos_type:"absolute", left:0.0, top:0.0,
                texture { name:"BarFill", texture_atlas:"common-stat-bar-white", mask:IconMask::ForeverStatBar,
                    width:74.0, height:15.0, pos_type:"absolute", left:6.0, top:7.0 }
                texture { name:"EmptyFill", texture_atlas:"common-stat-bar-white", mask:IconMask::ForeverStatBar,
                    width:0.0, height:15.0, pos_type:"absolute", left:6.0, top:7.0 }
            }
        })
        .sync(&SharedContext::new(), &mut registry);
        IconMasks::default().apply(&mut registry);
        set_thread_skin(ActiveSkin::Modern);
        let fill = dynamic_icon_pixels(&registry, "BarFill");
        assert_eq!(fill.dimensions(), (148, 30), "two pixels per display unit");
        assert!(
            fill.get_pixel(74, 15)[3] > 200,
            "mask interior shows the fill"
        );
        // Bar row 21.5 (fill row 14.5): the mask row-21 edge starts at column 8.
        assert_eq!(
            fill.get_pixel(0, 29)[3],
            0,
            "rounded mask end hides the first column"
        );
        let empty = registry
            .get(registry.get_by_name("EmptyFill").unwrap())
            .unwrap();
        let Some(WidgetData::Texture(empty)) = &empty.widget_data else {
            panic!("empty fill texture");
        };
        assert_eq!(empty.source, TextureSource::None);
    }

    /// A mask name the host does not know draws nothing rather than the square art.
    #[test]
    fn unknown_mask_draws_no_icon() {
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(|_| ui_toolkit::rsx! {
            texture { name:"OldNameRound", texture_fdid:618_976, mask:"Round", width:58.0, height:58.0 }
        })
        .sync(&SharedContext::new(), &mut registry);
        IconMasks::default().apply(&mut registry);
        let frame = registry
            .get(registry.get_by_name("OldNameRound").unwrap())
            .unwrap();
        let Some(WidgetData::Texture(icon)) = &frame.widget_data else {
            panic!("icon texture");
        };
        assert_eq!(icon.source, TextureSource::None);
    }

    #[test]
    fn capturepolish_flight_map_portrait_keeps_art_and_cuts_corners() {
        use game_engine_ui_model::quest_art::{window_portrait_slot, window_portrait_texture};
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(|_| {
            window_portrait_texture(&window_portrait_slot("FlightMapPortrait"), 618_976)
        })
        .sync(&SharedContext::new(), &mut registry);
        let portrait = registry
            .get(registry.get_by_name("FlightMapPortrait").unwrap())
            .unwrap();
        let Some(WidgetData::Texture(source)) = &portrait.widget_data else {
            panic!()
        };
        let TextureSource::FileDataId(fdid) = source.source else {
            panic!("portrait has no authored art")
        };
        assert_eq!(
            source.mask.as_deref(),
            Some("Circle"),
            "PortraitFrameTemplate CircleMask"
        );
        let rgba = compose_masked_icon(texture(fdid), &mask_alpha(&texture(PORTRAIT_MASK_FDID)));
        let (width, height) = rgba.dimensions();
        assert_eq!(rgba.get_pixel(0, 0)[3], 0);
        assert_eq!(rgba.get_pixel(width - 1, height - 1)[3], 0);
        let middle = rgba.get_pixel(width / 2, height / 2);
        assert!(middle[3] > 200);
        assert!(
            middle.0[0..3].iter().any(|channel| *channel > 30),
            "authored art is not black"
        );
    }

    /// Without a specialization the spellbook portrait's FDID is 0, an empty ring
    /// (`SpellbookFrameState::portrait_fdid`): nothing to mask, not a missing file.
    #[test]
    fn spellbook_portrait_without_a_specialization_draws_no_icon() {
        game_engine_ui_model::paths::set_data_root(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
        )
        .unwrap();
        let mut ctx = SharedContext::new();
        ctx.insert(SpellbookFrameState {
            viewport: [1920.0, 1080.0],
            ..Default::default()
        });
        let mut registry = FrameRegistry::new(1920.0, 1080.0);
        Screen::new(spellbook_frame_screen).sync(&ctx, &mut registry);
        IconMasks::default().apply(&mut registry);
        let portrait = registry
            .frames_iter()
            .find(|frame| frame.name.as_deref() == Some("SpellBookPortrait"))
            .expect("spellbook portrait");
        let Some(WidgetData::Texture(texture)) = &portrait.widget_data else {
            panic!("portrait is not a texture");
        };
        assert!(matches!(texture.source, TextureSource::None));
    }
}
