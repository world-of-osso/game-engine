//! Guard for round portraits and icons across the built panels, in both skins.
//!
//! Retail rounds a portrait with its template's `CircleMask` (`PortraitFrameBaseTemplate`,
//! SharedUIPanelTemplates.xml:564-574), never by frame name. Every panel canvas here is
//! built through the production `RegistryModel` sync and mask pass, then checked:
//! - every declared mask is composed, and a round one leaves its corners transparent;
//! - inside each portrait ring, a texture named as the portrait declares a mask, and no
//!   portrait-sized texture draws past the ring: the corners of the portrait well, outside
//!   its circle, stay transparent (square icons, square backdrops), and a masked portrait
//!   stays inside the well's circle (art larger than its `CircleMask`). Retail's own pre-rounded
//!   art, such as `FriendsFrameIcon` (FriendsFrame.xml:482), passes on its pixels.

use std::collections::HashMap;
use std::path::PathBuf;

use game_engine_ui_model::icon_mask::IconMask;
use game_engine_ui_model::quest_art::window_portrait_slot;
use image::RgbaImage;
use ui_toolkit::atlas::{ActiveSkin, set_thread_skin};
use ui_toolkit::frame::{Frame, WidgetData};
use ui_toolkit::layout::LayoutRect;
use ui_toolkit::registry::FrameRegistry;
use ui_toolkit::screen::{Screen, SharedContext};
use ui_toolkit::widget_def::Element;
use ui_toolkit::widgets::texture::{TextureData, TextureSource};

use super::icon_masks::{crop_normalized, load_rgba, read_atlas_art};
use super::layout::compute_layout_with_intrinsics;
use super::{RegistryModel, ScreenPostsetup};

/// Alpha above which a pixel outside a ring reads as a visible square corner.
const VISIBLE_ALPHA: f32 = 0.1;
/// Well corner samples sit this far inside the 58px mask square's corners: 37px from its
/// centre, outside the 29px circle.
const WELL_CORNER_INSET: f32 = 3.0;
/// A round icon's own corner samples, inside its rect.
const ICON_CORNER_INSET: f32 = 1.5;
/// Rim samples sit this far outside the well's circle, the gold ring's outer edge: a
/// portrait drawn larger or off-centre shows there.
const WELL_RIM_OFFSET: f32 = 1.5;
const WELL_RIM_SAMPLES: usize = 24;
/// Larger textures are the panel backgrounds a portrait sits on, not portrait art.
const MAX_PORTRAIT_ART: f32 = 120.0;
const VIEWPORT: [f32; 2] = [1920.0, 1080.0];

fn canvas<T: 'static>(state: T, build: fn(&SharedContext) -> Element) -> RegistryModel {
    let mut shared = SharedContext::new();
    shared.insert(state);
    RegistryModel {
        screen: Screen::new(build),
        shared,
        registry: FrameRegistry::new(VIEWPORT[0], VIEWPORT[1]),
        icon_masks: Default::default(),
        postsetup: ScreenPostsetup::None,
    }
}

fn backpack() -> game_engine_ui_model::bag_frame_component::BagFrameState {
    use game_engine_ui_model::bag_frame_component::{
        BACKPACK_PORTRAIT, BagContainerState, BagFrameState,
    };
    BagFrameState {
        bags: vec![BagContainerState {
            bag_index: 0,
            title: "Backpack".into(),
            portrait_fdid: Some(BACKPACK_PORTRAIT),
            slots: Vec::new(),
            visible: true,
        }],
        ..Default::default()
    }
}

fn professions() -> RegistryModel {
    canvas(
        super::professions_preview::preview_view(),
        game_engine_ui_professions::professions_frame::professions_screen,
    )
}

fn customer_orders() -> RegistryModel {
    canvas(
        super::professions_preview::customer_orders_view(false),
        game_engine_ui_professions::professions_frame::professions_screen,
    )
}

fn spellbook() -> RegistryModel {
    use game_engine_ui_player_spells::spellbook_frame_component::{
        SpellbookFrameState, spellbook_frame_screen,
    };
    let state = SpellbookFrameState {
        viewport: VIEWPORT,
        // Interface/Icons/Spell_holy_holybolt, a specialization icon.
        portrait_fdid: 135_920,
        ..Default::default()
    };
    canvas(state, spellbook_frame_screen)
}

fn mail() -> RegistryModel {
    use game_engine_ui_model::mail::{NativeMailView, native_mail_screen};
    use game_engine_ui_model::mail_frame_component::{MailFrameState, OpenMailView};
    let view = NativeMailView {
        frame: MailFrameState {
            visible: true,
            open: Some(OpenMailView::default()),
            ..Default::default()
        },
        bags: backpack(),
    };
    canvas(view, native_mail_screen)
}

fn bags() -> RegistryModel {
    canvas(
        backpack(),
        game_engine_ui_model::bag_frame_component::bag_frame_screen,
    )
}

fn bag_bar() -> RegistryModel {
    use game_engine_ui_model::bags_bar_component::{BagBarState, bags_bar_screen};
    let state = BagBarState {
        free_slots: 12,
        // Inv_misc_bag_08 in every bag slot and the reagent bag.
        bag_icons: [Some(133_633); 5],
        collapsed: false,
    };
    canvas(state, bags_bar_screen)
}

fn collections() -> RegistryModel {
    use game_engine_ui_collections::toybox::ToyBox;
    use game_engine_ui_collections::toybox_component::{ToyBoxView, toybox_screen};
    let view = ToyBoxView {
        model: ToyBox::default(),
        viewport: VIEWPORT,
    };
    canvas(view, toybox_screen)
}

fn adventure_guide() -> RegistryModel {
    use game_engine_core::adventure_guide::Catalog;
    use game_engine_ui_adventure::adventure_guide::{View, adventure_guide_screen};
    let catalog = game_engine_ui_model::paths::resolve_data_path("cache/adventure_guide.sqlite");
    let view = View {
        visible: true,
        viewport: VIEWPORT,
        catalog: std::sync::Arc::new(Catalog::load(&catalog).expect("adventure guide catalog")),
        // An instance page shows the instance button's round icon too.
        instance: Some(67),
        ..Default::default()
    };
    canvas(view, adventure_guide_screen)
}

fn flight_map() -> RegistryModel {
    use game_engine_ui_model::flight_map::FlightProjection;
    use game_engine_ui_model::flight_map_component::{FlightMapView, flight_map_screen};
    use game_engine_ui_model::world_map_frame_component::WorldMapFrameState;
    let view = FlightMapView {
        map: WorldMapFrameState {
            viewport: VIEWPORT,
            ..Default::default()
        },
        projection: FlightProjection {
            pins: vec![],
            routes: vec![],
        },
        hovered: None,
    };
    canvas(view, flight_map_screen)
}

fn character() -> RegistryModel {
    use game_engine_ui_model::character_frame::{CharacterFrameView, character_frame_screen};
    let view = CharacterFrameView {
        visible: true,
        ..CharacterFrameView::default()
    };
    canvas(view, character_frame_screen)
}

fn cooldown_settings() -> RegistryModel {
    use game_engine_ui_model::cooldown_assist::CooldownViewerView;
    use game_engine_ui_model::cooldown_settings_component::CooldownSettingsView;
    use game_engine_ui_model::cooldown_viewer_component::cooldown_viewer_screen;
    let view = CooldownViewerView {
        settings: CooldownSettingsView {
            open: true,
            portrait_fdid: 135_920,
            ..Default::default()
        },
        ..Default::default()
    };
    canvas(view, cooldown_viewer_screen)
}

fn petition() -> RegistryModel {
    use game_engine_ui_model::guild_charter_frame::charter_screen;
    use game_engine_ui_model::guild_charters::GuildCharters;
    use shared::protocol::GuildPetitionSnapshot;
    let view = GuildCharters {
        petition: Some(GuildPetitionSnapshot {
            charter_guid: 1,
            guild_name: "Osso".into(),
            owner_name: "Fbguard".into(),
            signatures: vec![],
            required_signatures: 4,
            is_owner: true,
            can_sign: false,
        }),
        ..Default::default()
    };
    canvas(view, charter_screen)
}

fn transmog() -> RegistryModel {
    use game_engine_ui_collections::transmog::TransmogBook;
    use game_engine_ui_collections::transmog_frame::{TransmogView, transmog_screen};
    let mut book = TransmogBook::default();
    book.receive(shared::protocol::TransmogState::default());
    let view = TransmogView {
        book,
        viewport_width: VIEWPORT[0],
        race_id: 1,
        sheathed: false,
    };
    canvas(view, transmog_screen)
}

fn housing() -> RegistryModel {
    use game_engine_core::housing::HousingCatalog;
    use game_engine_ui_housing::housing::{HousingAuthority, HousingDashboard};
    use game_engine_ui_housing::housing_component::{HousingView, housing_screen};
    let view = HousingView {
        model: HousingDashboard::new(std::sync::Arc::new(HousingCatalog::default())),
        authority: HousingAuthority::default(),
        viewport: VIEWPORT,
        money: None,
        missing_thumbnails: Default::default(),
        vendor_names: Default::default(),
    };
    canvas(view, housing_screen)
}

fn group_finder() -> RegistryModel {
    use game_engine_ui_model::follower_dungeons::{View, follower_screen};
    let view = View {
        visible: true,
        ..Default::default()
    };
    canvas(view, follower_screen)
}

fn friends() -> RegistryModel {
    use game_engine_ui_model::friends_frame::FriendsTab;
    use game_engine_ui_model::friends_frame_component::{FriendsFrameView, friends_frame_screen};
    let view = FriendsFrameView {
        visible: true,
        position: [16.0, 104.0],
        tab: FriendsTab::Friends,
        friends: Vec::new(),
        selected_friend: None,
        who: Vec::new(),
        selected_who: None,
        raid_members: Vec::new(),
        is_raid: false,
        can_convert_to_raid: false,
        has_raid_info: false,
        add_friend_open: false,
        feedback: None,
        error: None,
        context_menu_open: false,
    };
    canvas(view, friends_frame_screen)
}

fn merchant_buyback() -> RegistryModel {
    use game_engine_ui_model::merchant_frame_component::{
        MerchantFrameState, merchant_frame_screen,
    };
    let state = MerchantFrameState {
        visible: true,
        buyback_tab: true,
        ..Default::default()
    };
    canvas(state, merchant_frame_screen)
}

fn bank() -> RegistryModel {
    use game_engine_ui_model::bank_frame_component::{BankFrameState, bank_frame_screen};
    let state = BankFrameState {
        visible: true,
        ..Default::default()
    };
    canvas(state, bank_frame_screen)
}

fn auction_house() -> RegistryModel {
    use game_engine_ui_model::auction_house_frame_component::{
        AuctionHouseFrameState, auction_house_frame_screen,
    };
    let state = AuctionHouseFrameState {
        visible: true,
        ..Default::default()
    };
    canvas(state, auction_house_frame_screen)
}

fn trade() -> RegistryModel {
    use game_engine_ui_model::trade_frame_component::{TradeFrameState, trade_frame_screen};
    let state = TradeFrameState {
        visible: true,
        ..Default::default()
    };
    canvas(state, trade_frame_screen)
}

fn pet_stable() -> RegistryModel {
    use game_engine_ui_collections::pet_stable_component::{StableFrameView, pet_stable_screen};
    let view = StableFrameView {
        viewport: VIEWPORT,
        contents: None,
        selected: None,
        pending: false,
        rows: Vec::new(),
        row_count: 0,
        first_row: 0,
        rename: false,
        spec_picker: false,
        secondary: false,
    };
    canvas(view, pet_stable_screen)
}

fn communities() -> RegistryModel {
    use game_engine_ui_model::guild_rank_frame::{guild_screen, preview};
    let mut session = preview();
    session.settings_open = false;
    canvas(session, guild_screen)
}

fn quest() -> RegistryModel {
    use game_engine_ui_model::quest_frame_component::{QuestFrameState, quest_frame_screen};
    let state = QuestFrameState {
        visible: true,
        npc_name: "Marshal Dughan".into(),
        ..Default::default()
    };
    canvas(state, quest_frame_screen)
}

/// Every panel canvas the guard builds, by the Retail frame it implements.
const PANELS: [(&str, fn() -> RegistryModel); 23] = [
    ("Professions", professions),
    ("ProfessionsCustomerOrders", customer_orders),
    ("PlayerSpells", spellbook),
    ("Mail", mail),
    ("Backpack", bags),
    ("BagBar", bag_bar),
    ("Collections", collections),
    ("AdventureGuide", adventure_guide),
    ("FlightMap", flight_map),
    ("Character", character),
    ("CooldownSettings", cooldown_settings),
    ("Petition", petition),
    ("Transmog", transmog),
    ("HousingDashboard", housing),
    ("GroupFinder", group_finder),
    ("Friends", friends),
    ("MerchantBuyback", merchant_buyback),
    ("Bank", bank),
    ("AuctionHouse", auction_house),
    ("Trade", trade),
    ("PetStable", pet_stable),
    ("Communities", communities),
    ("Quest", quest),
];

/// Decoded source images by FileDataID, so a canvas decodes each BLP once.
#[derive(Default)]
struct Pixels {
    files: HashMap<u32, RgbaImage>,
}

impl Pixels {
    /// The image the texture draws, already cut to its normalized crop.
    fn read_drawn(
        &mut self,
        registry: &FrameRegistry,
        texture: &TextureData,
    ) -> Result<Option<RgbaImage>, String> {
        let (fdid, crop) = match &texture.source {
            TextureSource::FileDataId(fdid) => (*fdid, texture.tex_coords),
            TextureSource::Atlas(name) => read_atlas_art(name, texture.tex_coords)?,
            TextureSource::Dynamic(id) => {
                let pixels = registry
                    .dynamic_texture(*id)
                    .ok_or("composed texture missing")?;
                let image = RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone())
                    .ok_or("composed texture has a bad size")?;
                return Ok(Some(crop_normalized(image, texture.tex_coords)));
            }
            TextureSource::None => return Ok(None),
            other => return Err(format!("unsampled source {other:?}")),
        };
        if !self.files.contains_key(&fdid) {
            self.files.insert(fdid, load_rgba(fdid, "guard")?);
        }
        Ok(Some(crop_normalized(self.files[&fdid].clone(), crop)))
    }
}

/// Alpha the texture draws at screen `point`, 0 outside its rect.
fn drawn_alpha(
    image: &RgbaImage,
    texture: &TextureData,
    rect: &LayoutRect,
    point: [f32; 2],
) -> f32 {
    let u = (point[0] - rect.x) / rect.width;
    let v = (point[1] - rect.y) / rect.height;
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return 0.0;
    }
    let x = (u * image.width() as f32) as u32;
    let y = (v * image.height() as f32) as u32;
    f32::from(image.get_pixel(x, y)[3]) / 255.0 * texture.vertex_color[3]
}

fn is_shown(registry: &FrameRegistry, frame: &Frame) -> bool {
    let mut current = Some(frame);
    while let Some(frame) = current {
        if frame.hidden || !frame.visible || frame.alpha <= 0.0 {
            return false;
        }
        current = frame.parent_id.and_then(|id| registry.get(id));
    }
    true
}

fn rect_corners(rect: &LayoutRect, inset: f32) -> [[f32; 2]; 4] {
    let (left, top) = (rect.x + inset, rect.y + inset);
    let (right, bottom) = (rect.x + rect.width - inset, rect.y + rect.height - inset);
    [[left, top], [right, top], [left, bottom], [right, bottom]]
}

/// Masks whose template shape is a circle: their corners must be transparent.
fn is_round(mask: IconMask) -> bool {
    matches!(
        mask,
        IconMask::Circle
            | IconMask::CircularGiantItem
            | IconMask::GroupFinderButton
            | IconMask::TalentCircle
    )
}

fn is_portrait_name(name: &str) -> bool {
    name.ends_with("Portrait") || name.ends_with("PortraitIcon")
}

struct Audit<'a> {
    label: String,
    registry: &'a FrameRegistry,
    rects: HashMap<u64, LayoutRect>,
    pixels: Pixels,
    failures: Vec<String>,
}

impl<'a> Audit<'a> {
    fn shown_textures(&self) -> Vec<(&'a Frame, &'a TextureData)> {
        let registry = self.registry;
        registry
            .frames_iter()
            .filter(|frame| is_shown(registry, frame))
            .filter_map(|frame| match &frame.widget_data {
                Some(WidgetData::Texture(texture)) => Some((frame, texture)),
                _ => None,
            })
            .collect()
    }

    fn fail(&mut self, frame: &Frame, problem: String) {
        let name = frame.name.as_deref().unwrap_or("<unnamed>");
        self.failures
            .push(format!("{} {name}: {problem}", self.label));
    }

    fn check_declared_masks_compose_round(&mut self) {
        for (frame, texture) in self.shown_textures() {
            let Some(declared) = texture.mask.as_deref() else {
                continue;
            };
            let mask: IconMask = match declared.parse() {
                Ok(mask) => mask,
                Err(error) => {
                    self.fail(frame, error);
                    continue;
                }
            };
            if !matches!(
                texture.source,
                TextureSource::Dynamic(_) | TextureSource::None
            ) {
                self.fail(frame, format!("{mask} declared but never composed"));
                continue;
            }
            if is_round(mask) {
                if let Some(rect) = self.rects.get(&frame.id).cloned() {
                    self.check_transparent_at(
                        frame,
                        texture,
                        &rect_corners(&rect, ICON_CORNER_INSET),
                    );
                }
            }
        }
    }

    /// The portrait well each shown `<prefix>PortraitRing` frames, relative to the ring's panel.
    fn portrait_wells(&self) -> Vec<LayoutRect> {
        let registry = self.registry;
        registry
            .frames_iter()
            .filter(|frame| is_shown(registry, frame))
            .filter(|frame| {
                frame
                    .name
                    .as_deref()
                    .is_some_and(|name| name.ends_with("PortraitRing"))
            })
            .filter_map(|ring| {
                let Some(WidgetData::Texture(art)) = &ring.widget_data else {
                    return None;
                };
                let (left, top, size) = ring_well(art);
                let panel = self.rects.get(&ring.parent_id?)?;
                Some(LayoutRect {
                    x: panel.x + left,
                    y: panel.y + top,
                    width: size,
                    height: size,
                })
            })
            .collect()
    }

    fn check_portrait_wells(&mut self) {
        for well in self.portrait_wells() {
            let centre = [well.x + well.width / 2.0, well.y + well.height / 2.0];
            for (frame, texture) in self.shown_textures() {
                let name = frame.name.as_deref().unwrap_or_default();
                let Some(rect) = self.rects.get(&frame.id).cloned() else {
                    continue;
                };
                let portrait_sized =
                    rect.width <= MAX_PORTRAIT_ART && rect.height <= MAX_PORTRAIT_ART;
                let covers_centre = contains(&rect, centre);
                let plain = !texture.horiz_tile && !texture.vert_tile && texture.rotation == 0.0;
                if name.ends_with("PortraitRing") || !portrait_sized || !covers_centre || !plain {
                    continue;
                }
                if is_portrait_name(name) && texture.mask.is_none() {
                    self.fail(frame, "portrait texture declares no mask".into());
                }
                let mut points = rect_corners(&well, WELL_CORNER_INSET).to_vec();
                // Retail's own unmasked art keeps its authored size; masked art fits the mask.
                if texture.mask.is_some() {
                    points.extend(well_rim(&well));
                }
                self.check_transparent_at(frame, texture, &points);
            }
        }
    }

    /// Fail when `texture` draws visibly at any of the screen `points`.
    fn check_transparent_at(&mut self, frame: &Frame, texture: &TextureData, points: &[[f32; 2]]) {
        let Some(rect) = self.rects.get(&frame.id).cloned() else {
            self.fail(frame, "no layout rect".into());
            return;
        };
        let image = match self.pixels.read_drawn(self.registry, texture) {
            Ok(Some(image)) => image,
            Ok(None) => return,
            Err(error) => return self.fail(frame, error),
        };
        for &point in points {
            let alpha = drawn_alpha(&image, texture, &rect, point);
            if alpha > VISIBLE_ALPHA {
                self.fail(
                    frame,
                    format!("draws alpha {alpha:.2} at {point:?}, outside the ring"),
                );
            }
        }
    }
}

/// `HeldBagLayout`'s small corner (NineSliceLayouts.lua:364) rings a 36px circle centred
/// at its authored (53, 65) in the 2x cell (`bag_window.rs` measures the art); the
/// `PortraitFrameTemplate` corner rings the 58px `CircleMask` of `window_portrait_slot`.
/// `(left, top, size)` of the well, relative to the ring's panel.
fn ring_well(ring: &TextureData) -> (f32, f32, f32) {
    const HELD_BAG_CORNER: &str = "ui-frame-portraitmetal-cornertopleftsmall";
    const HELD_BAG_RING_CENTRE: [f32; 2] = [53.0 / 2.0, 65.0 / 2.0];
    const HELD_BAG_RING_SIZE: f32 = 36.0;
    // portrait_ring places every corner at TOPLEFT (-13, 16) of its panel.
    const RING_OFFSET: [f32; 2] = [-13.0, -16.0];
    let held_bag =
        read_atlas_art(HELD_BAG_CORNER, [0.0, 1.0, 0.0, 1.0]).is_ok_and(|(fdid, crop)| {
            ring.source == TextureSource::FileDataId(fdid)
                && ring
                    .tex_coords
                    .iter()
                    .zip(crop)
                    .all(|(a, b)| (a - b).abs() < 1e-3)
        });
    if held_bag {
        let half = HELD_BAG_RING_SIZE / 2.0;
        let left = RING_OFFSET[0] + HELD_BAG_RING_CENTRE[0] - half;
        let top = RING_OFFSET[1] + HELD_BAG_RING_CENTRE[1] - half;
        return (left, top, HELD_BAG_RING_SIZE);
    }
    let (left, top, size, _) = window_portrait_slot("").mask_rect;
    (left, top, size)
}

/// Points evenly around the well's circle, just outside the gold ring.
fn well_rim(well: &LayoutRect) -> Vec<[f32; 2]> {
    let centre = [well.x + well.width / 2.0, well.y + well.height / 2.0];
    let radius = well.width / 2.0 + WELL_RIM_OFFSET;
    (0..WELL_RIM_SAMPLES)
        .map(|index| {
            let angle = std::f32::consts::TAU * index as f32 / WELL_RIM_SAMPLES as f32;
            [
                centre[0] + radius * angle.cos(),
                centre[1] + radius * angle.sin(),
            ]
        })
        .collect()
}

fn contains(rect: &LayoutRect, [x, y]: [f32; 2]) -> bool {
    (rect.x..rect.x + rect.width).contains(&x) && (rect.y..rect.y + rect.height).contains(&y)
}

fn audit_panel((name, build): (&str, fn() -> RegistryModel), skin: ActiveSkin) -> Vec<String> {
    set_thread_skin(skin);
    let mut model = build();
    model.sync_skin(skin);
    let rects = compute_layout_with_intrinsics(&model.registry, &HashMap::new())
        .unwrap_or_else(|error| panic!("{skin:?} {name} layout: {error}"));
    let mut audit = Audit {
        label: format!("{skin:?} {name}"),
        registry: &model.registry,
        rects,
        pixels: Pixels::default(),
        failures: Vec::new(),
    };
    audit.check_declared_masks_compose_round();
    audit.check_portrait_wells();
    audit.failures
}

fn set_data_root() {
    game_engine_ui_model::paths::set_data_root(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data"),
    )
    .unwrap();
}

#[test]
fn every_panel_portrait_and_round_icon_is_masked_in_both_skins() {
    set_data_root();
    let failures: Vec<String> = [ActiveSkin::Modern, ActiveSkin::Forever]
        .into_iter()
        .flat_map(|skin| {
            PANELS
                .into_iter()
                .flat_map(move |panel| audit_panel(panel, skin))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "square portrait art:\n{}",
        failures.join("\n")
    );
}

/// The user's case: the Professions portrait is composed through its `CircleMask`, whatever
/// postsetup the canvas has: transparent corners, the icon's own pixels in the middle.
#[test]
fn professions_portrait_is_composed_round_in_both_skins() {
    set_data_root();
    for skin in [ActiveSkin::Modern, ActiveSkin::Forever] {
        set_thread_skin(skin);
        let mut model = professions();
        model.sync_skin(skin);
        let id = model.registry.get_by_name("ProfessionsPortrait").unwrap();
        let Some(WidgetData::Texture(portrait)) = &model.registry.get(id).unwrap().widget_data
        else {
            panic!("ProfessionsPortrait is a texture");
        };
        assert_eq!(portrait.mask.as_deref(), Some("Circle"));
        let TextureSource::Dynamic(composed) = portrait.source else {
            panic!(
                "{skin:?} ProfessionsPortrait is not composed: {:?}",
                portrait.source
            );
        };
        let pixels = model.registry.dynamic_texture(composed).unwrap();
        let image = RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba8.clone()).unwrap();
        let source = load_rgba(136_249, "Tailoring icon").unwrap();
        let (w, h) = image.dimensions();
        assert_eq!(image.get_pixel(0, 0)[3], 0, "{skin:?} corner cut");
        assert_eq!(image.get_pixel(w - 1, h - 1)[3], 0, "{skin:?} corner cut");
        assert_eq!(
            image.get_pixel(w / 2, h / 2),
            source.get_pixel(w / 2, h / 2),
            "{skin:?} centre keeps the icon"
        );
    }
}
