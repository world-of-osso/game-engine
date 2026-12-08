//! Canonical UI layout file operation shared with the legacy client schema.
mod edit_layouts;
pub use edit_layouts::{
    create_layout, delete_layout, edit_mode_account_settings, rename_layout, save_layout_draft,
    set_edit_mode_system_shown,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Default, Serialize, Deserialize)]
struct LayoutFile {
    #[serde(default)]
    window_positions: BTreeMap<String, BTreeMap<String, [f32; 2]>>,
    #[serde(default)]
    edit_mode: EditModeLayoutsFile,
    #[serde(default)]
    housing_storage_panel: crate::housing::StoragePanelSettings,
    #[serde(default)]
    last_game_mode: Option<u32>,
}

#[derive(Serialize, Deserialize)]
struct EditModeLayoutsFile {
    /// Account-wide editor visibility, independent of layouts/character selection.
    #[serde(default)]
    show_systems: BTreeMap<String, bool>,
    #[serde(default)]
    layouts: BTreeMap<String, EditLayout>,
    #[serde(default)]
    active_layout: BTreeMap<String, String>,
    /// Absent in old files; prevents migrating a later explicit Modern selection.
    #[serde(default)]
    forever_default_migrated: bool,
}

impl Default for EditModeLayoutsFile {
    fn default() -> Self {
        Self {
            show_systems: BTreeMap::new(),
            layouts: BTreeMap::new(),
            active_layout: BTreeMap::new(),
            forever_default_migrated: true,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct EditLayout {
    #[serde(default)]
    skin: LayoutSkin,
    #[serde(default)]
    elements: BTreeMap<String, SavedElement>,
    #[serde(default)]
    settings: LayoutSettings,
}

/// An Edit Mode slider's display range (`Blizzard_EditMode/Shared/EditModeSettingDisplayInfo.lua`
/// `minValue`/`maxValue`/`stepSize`). A stored value outside it is clamped when applied
/// (`ClampValue`, :1435-1437).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingRange {
    pub min: u16,
    pub max: u16,
    pub step: u16,
}

impl SettingRange {
    const fn new(min: u16, max: u16, step: u16) -> Self {
        Self { min, max, step }
    }

    pub fn clamp(&self, value: u16) -> u16 {
        value.clamp(self.min, self.max)
    }

    /// A slider position as the nearest step inside the range.
    pub fn snap(&self, value: f32) -> u16 {
        let (min, step) = (f32::from(self.min), f32::from(self.step));
        let steps = ((value - min) / step).round().max(0.0);
        self.clamp((min + steps * step) as u16)
    }
}

/// `EditModeUnitFrameSetting.FrameSize`, percent (:357-362).
pub const UNIT_FRAME_SIZE_RANGE: SettingRange = SettingRange::new(100, 200, 5);
/// Unit frame text size, percent: not a Retail unit-frame setting; the range of the damage
/// meter's `TextSize` (:1357-1362).
pub const UNIT_FRAME_TEXT_SIZE_RANGE: SettingRange = SettingRange::new(50, 150, 10);
/// `EditModeChatFrameSetting` width and height (:560-591).
pub const CHAT_WIDTH_RANGE: SettingRange = SettingRange::new(250, 800, 1);
pub const CHAT_HEIGHT_RANGE: SettingRange = SettingRange::new(120, 800, 1);
/// `EditModeDamageMeterSetting.FrameWidth` / `FrameHeight` (:1278-1297).
pub const DAMAGE_METER_WIDTH_RANGE: SettingRange = SettingRange::new(200, 600, 1);
pub const DAMAGE_METER_HEIGHT_RANGE: SettingRange = SettingRange::new(120, 400, 1);

/// A font the client ships in `data/fonts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutFont {
    FrizQuadrata,
    ArialNarrow,
}

/// One unit frame's settings; `None` keeps the layout's preset value.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UnitFrameSettings {
    /// [`UNIT_FRAME_SIZE_RANGE`].
    pub frame_size: Option<u16>,
    /// The face of the frame's name, level, health and power text.
    pub font: Option<LayoutFont>,
    /// [`UNIT_FRAME_TEXT_SIZE_RANGE`].
    pub text_size: Option<u16>,
}

/// A frame's width and height in UI units; `None` keeps the layout's preset value.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameSizeSettings {
    pub width: Option<u16>,
    pub height: Option<u16>,
}

/// Retail party sliders use displayed values, not the preset's zero-based indices.
pub const PARTY_WIDTH_RANGE: SettingRange = SettingRange::new(72, 144, 2);
pub const PARTY_HEIGHT_RANGE: SettingRange = SettingRange::new(36, 72, 2);
pub const PARTY_OPACITY_RANGE: SettingRange = SettingRange::new(50, 100, 1);
pub const PARTY_ICON_RANGE: SettingRange = SettingRange::new(50, 200, 10);
pub const PARTY_DEFENSIVE_RANGE: SettingRange = SettingRange::new(50, 100, 5);

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartySort {
    Role,
    #[default]
    Group,
    Alphabetical,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PartyAuraOrganization {
    #[default]
    Legacy,
    BuffsTop,
    BuffsRight,
}

/// Unset settings preserve both skins' authored party appearance.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PartyFrameSettings {
    pub background: Option<bool>,
    pub horizontal: Option<bool>,
    pub border: Option<bool>,
    pub width: Option<u16>,
    pub height: Option<u16>,
    pub frame_size: Option<u16>,
    pub sort: Option<PartySort>,
    pub aura_organization: Option<PartyAuraOrganization>,
    pub opacity: Option<u16>,
    pub debuff_size: Option<u16>,
    pub buff_size: Option<u16>,
    pub defensive_size: Option<u16>,
    /// Retail's showPartyPets CVar, not an EditModeUnitFrameSetting.
    pub show_pets: Option<bool>,
}

impl PartyFrameSettings {
    pub fn size(self) -> (f32, f32) {
        (
            f32::from(PARTY_WIDTH_RANGE.clamp(self.width.unwrap_or(98))),
            f32::from(PARTY_HEIGHT_RANGE.clamp(self.height.unwrap_or(44))),
        )
    }

    pub fn scale(self) -> f32 {
        f32::from(UNIT_FRAME_SIZE_RANGE.clamp(self.frame_size.unwrap_or(100))) / 100.0
    }

    pub fn alpha(self) -> f32 {
        f32::from(PARTY_OPACITY_RANGE.clamp(self.opacity.unwrap_or(100))) / 100.0
    }
}

/// `Enum.PersonalResourceDisplayVisibleSetting` (Edit Mode → Personal Resource Display).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PersonalResourceVisibility {
    #[default]
    Always,
    InCombat,
    Hidden,
}

/// A layout's per-system settings over its preset: every field absent means the preset's
/// own value, so a file saved before a setting existed loads unchanged.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutSettings {
    /// Compact party remains the project default; false selects Retail portraits.
    pub use_raid_style_party_frames: Option<bool>,
    pub party: PartyFrameSettings,
    /// User decision 2026-10-05: both presets hide the mounted micro menu by default.
    pub show_micro_menu: Option<bool>,
    pub player_frame: UnitFrameSettings,
    /// Also the target-of-target frame, a child of Retail's TargetFrame.
    pub target_frame: UnitFrameSettings,
    pub focus_frame: UnitFrameSettings,
    pub pet_frame: UnitFrameSettings,
    /// [`CHAT_WIDTH_RANGE`] × [`CHAT_HEIGHT_RANGE`].
    pub chat: FrameSizeSettings,
    /// [`DAMAGE_METER_WIDTH_RANGE`] × [`DAMAGE_METER_HEIGHT_RANGE`].
    pub damage_meter: FrameSizeSettings,
    pub personal_resource_visibility: PersonalResourceVisibility,
}

/// The art a layout draws its frames with: Retail atlases, or Forever's set-1 re-skin.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutSkin {
    #[default]
    Modern,
    Forever,
}

/// Built-in layouts, listed before saved ones as Retail lists its presets
/// (`Blizzard_EditMode/Shared/EditModePresetLayoutsManager.lua:5-21`); ours also pick a skin.
pub const SYSTEM_PRESETS: [(&str, LayoutSkin); 2] = [
    ("Modern", LayoutSkin::Modern),
    ("Forever", LayoutSkin::Forever),
];

#[derive(Debug, Clone, PartialEq)]
pub struct ActiveLayout {
    pub name: String,
    pub skin: LayoutSkin,
    pub settings: LayoutSettings,
    pub elements: BTreeMap<String, SavedElement>,
}

/// The Forever preset: the layout of a character that never chose one.
impl Default for ActiveLayout {
    fn default() -> Self {
        let (name, skin) = ("Forever", LayoutSkin::Forever);
        Self {
            name: name.to_string(),
            skin,
            settings: LayoutSettings::default(),
            elements: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedElement {
    pub anchor: HudAnchor,
    pub offset: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudAnchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

fn read_layout(path: &Path) -> Result<LayoutFile, String> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LayoutFile::default());
        }
        Err(error) => {
            return Err(format!(
                "failed to read UI layout {}: {error}",
                path.display()
            ));
        }
    };
    let mut file: LayoutFile = ron::from_str(&raw)
        .map_err(|error| format!("invalid UI layout {}: {error}", path.display()))?;
    if migrate_forever_default(&mut file.edit_mode) {
        write_layout(path, &file)?;
    }
    Ok(file)
}

/// User follow-up 2026-10-09: reset all layouts to the built-in Forever preset once.
fn migrate_forever_default(edit_mode: &mut EditModeLayoutsFile) -> bool {
    if edit_mode.forever_default_migrated {
        return false;
    }
    for name in edit_mode.active_layout.values_mut() {
        *name = "Forever".into();
    }
    edit_mode.layouts.clear();
    edit_mode.forever_default_migrated = true;
    true
}

fn write_layout(path: &Path, file: &LayoutFile) -> Result<(), String> {
    let serialized = ron::ser::to_string_pretty(file, ron::ser::PrettyConfig::new())
        .map_err(|error| format!("failed to serialize UI layout {}: {error}", path.display()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "failed to create UI layout directory {}: {error}",
                parent.display()
            )
        })?;
    }
    fs::write(path, serialized)
        .map_err(|error| format!("failed to write UI layout {}: {error}", path.display()))
}

fn preset_skin(name: &str) -> Option<LayoutSkin> {
    SYSTEM_PRESETS
        .iter()
        .find(|(preset, _)| *preset == name)
        .map(|&(_, skin)| skin)
}

/// `name` as a system preset (its own values) or a saved player layout.
fn layout_named(file: &LayoutFile, name: &str) -> Result<ActiveLayout, String> {
    let (skin, settings) = match preset_skin(name) {
        Some(skin) => (skin, LayoutSettings::default()),
        None => file
            .edit_mode
            .layouts
            .get(name)
            .map(|layout| (layout.skin, layout.settings))
            .ok_or_else(|| format!("unknown UI layout {name:?}"))?,
    };
    Ok(ActiveLayout {
        name: name.to_string(),
        skin,
        settings,
        elements: file
            .edit_mode
            .layouts
            .get(name)
            .map(|layout| layout.elements.clone())
            .unwrap_or_default(),
    })
}

fn active_layout_in(file: &LayoutFile, character_id: u64) -> Result<ActiveLayout, String> {
    match file.edit_mode.active_layout.get(&character_id.to_string()) {
        Some(name) => layout_named(file, name),
        None => Ok(ActiveLayout::default()),
    }
}

/// Load the character's active layout, migrating old built-in Modern choices once.
/// A character that never chose a layout uses the Forever preset.
pub fn active_layout(path: &Path, character_id: u64) -> Result<ActiveLayout, String> {
    active_layout_in(&read_layout(path)?, character_id)
}

/// Save `name` (a system preset or saved layout) as the character's active layout.
pub fn set_active_layout(
    path: &Path,
    character_id: u64,
    name: &str,
) -> Result<ActiveLayout, String> {
    let mut file = read_layout(path)?;
    let layout = layout_named(&file, name)?;
    file.edit_mode
        .active_layout
        .insert(character_id.to_string(), name.to_string());
    write_layout(path, &file)?;
    Ok(layout)
}

/// Every layout a character can select: the system presets, then the saved player layouts
/// (Retail's Layout dropdown, `EditModeManager.lua:1277-1310`).
pub fn layout_names(path: &Path) -> Result<Vec<String>, String> {
    let presets = SYSTEM_PRESETS.iter().map(|&(name, _)| name.to_string());
    let saved = read_layout(path)?.edit_mode.layouts.into_keys();
    Ok(presets.chain(saved).collect())
}

/// The first "Layout N" no saved layout uses.
fn unused_layout_name(file: &LayoutFile) -> String {
    (1..)
        .map(|index| format!("Layout {index}"))
        .find(|name| !file.edit_mode.layouts.contains_key(name))
        .expect("an unused layout name")
}

/// Save `settings` to the character's active layout. A system preset is never written:
/// while one is active the settings go to a new player layout with the preset's skin, which
/// becomes the character's active layout (Retail `SaveLayoutChanges` opens the new-layout
/// dialog for a preset, `EditModeManager.lua:1568-1574`).
pub fn save_layout_settings(
    path: &Path,
    character_id: u64,
    settings: LayoutSettings,
) -> Result<ActiveLayout, String> {
    let mut file = read_layout(path)?;
    let active = active_layout_in(&file, character_id)?;
    let name = if preset_skin(&active.name).is_some() {
        unused_layout_name(&file)
    } else {
        active.name
    };
    let layout = file.edit_mode.layouts.entry(name.clone()).or_default();
    layout.skin = active.skin;
    layout.settings = settings;
    let elements = layout.elements.clone();
    file.edit_mode
        .active_layout
        .insert(character_id.to_string(), name.clone());
    write_layout(path, &file)?;
    Ok(ActiveLayout {
        name,
        skin: active.skin,
        settings,
        elements,
    })
}

pub fn window_position(
    path: &Path,
    character_id: u64,
    root: &str,
) -> Result<Option<[f32; 2]>, String> {
    Ok(read_layout(path)?
        .window_positions
        .get(&character_id.to_string())
        .and_then(|windows| windows.get(root).copied()))
}

pub fn last_game_mode(path: &Path) -> Result<Option<u32>, String> {
    Ok(read_layout(path)?.last_game_mode)
}

pub fn save_last_game_mode(path: &Path, mode_id: u32) -> Result<(), String> {
    let mut file = read_layout(path)?;
    if file.last_game_mode == Some(mode_id) {
        return Ok(());
    }
    file.last_game_mode = Some(mode_id);
    write_layout(path, &file)
}

pub fn load_housing_storage_panel(
    path: &Path,
) -> Result<crate::housing::StoragePanelSettings, String> {
    let mut panel = read_layout(path)?.housing_storage_panel;
    panel.resize(panel.size)?;
    Ok(panel)
}

pub fn save_housing_storage_panel(
    path: &Path,
    mut panel: crate::housing::StoragePanelSettings,
) -> Result<(), String> {
    panel.resize(panel.size)?;
    let mut file = read_layout(path)?;
    file.housing_storage_panel = panel;
    write_layout(path, &file)
}

pub fn save_window_position(
    path: &Path,
    character_id: u64,
    root: &str,
    position: [f32; 2],
) -> Result<(), String> {
    let mut file = read_layout(path)?;
    file.window_positions
        .entry(character_id.to_string())
        .or_default()
        .insert(root.to_string(), position);
    write_layout(path, &file)
}

/// Remove only the server-selected character's managed window placements.
/// Missing files are empty; existing unreadable/invalid files fail without replacement.
pub fn reset_window_positions(
    path: &Path,
    selected_character_id: Option<u64>,
) -> Result<(), String> {
    let id = selected_character_id
        .ok_or("Reset Window Positions requires a selected server character ID")?;
    let mut file = read_layout(path)?;
    if file.window_positions.remove(&id.to_string()).is_none() {
        return Ok(());
    }
    write_layout(path, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_game_mode_round_trips_in_the_account_layout() {
        let path = temp_layout("game-mode");
        let other = temp_layout("other-game-mode");
        assert_eq!(last_game_mode(&path).unwrap(), None);
        save_window_position(&path, 17, "WorldMapFrame", [210.0, 104.0]).unwrap();
        save_last_game_mode(&path, 100001).unwrap();
        assert_eq!(last_game_mode(&path).unwrap(), Some(100001));
        assert_eq!(last_game_mode(&other).unwrap(), None);
        save_last_game_mode(&path, 8).unwrap();
        assert_eq!(last_game_mode(&path).unwrap(), Some(8));
        assert_eq!(
            window_position(&path, 17, "WorldMapFrame").unwrap(),
            Some([210.0, 104.0])
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn housing_storage_panel_clamps_snaps_and_persists_without_replacing_other_layout_state() {
        use crate::housing::StoragePanelSettings;
        let path = temp_layout("housing-storage-panel");
        save_window_position(&path, 17, "WorldMapFrame", [210.0, 104.0]).unwrap();
        let layout = set_active_layout(&path, 17, "Modern").unwrap();
        assert_eq!(
            load_housing_storage_panel(&path).unwrap(),
            StoragePanelSettings::default()
        );
        let mut panel = StoragePanelSettings::default();
        panel.resize([700.0, 730.0]).unwrap();
        assert_eq!(panel.size, [700.0, 730.0]); // During capture, no column snap.
        panel.finish_resize();
        assert_eq!(panel.size, [725.0, 730.0]); // (700-113) rounded to6*102, plus113.
        assert_eq!(panel.columns(), 6);
        panel.collapsed = true;
        save_housing_storage_panel(&path, panel).unwrap();
        assert_eq!(load_housing_storage_panel(&path).unwrap(), panel);
        assert_eq!(active_layout(&path, 17).unwrap(), layout);
        assert_eq!(
            window_position(&path, 17, "WorldMapFrame").unwrap(),
            Some([210.0, 104.0])
        );
        panel.resize([100.0, 900.0]).unwrap();
        panel.finish_resize();
        assert_eq!(panel.size, [415.0, 800.0]); // Clamp boundaries do not snap inward.
        assert_eq!(panel.columns(), 3);
        panel.resize([900.0, 100.0]).unwrap();
        panel.finish_resize();
        assert_eq!(panel.size, [827.0, 651.0]);
        assert_eq!(panel.columns(), 7);
        let before = panel;
        assert!(panel.resize([f32::NAN, 720.0]).is_err());
        assert_eq!(panel, before);
        fs::write(&path, "(window_positions: invalid)").unwrap();
        assert!(save_housing_storage_panel(&path, panel).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "(window_positions: invalid)"
        );
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn invalid_layout_and_missing_character_never_replace_saved_data() {
        let path = std::env::temp_dir().join(format!(
            "ui-layout-reset-{}-{}-test.ron",
            std::process::id(),
            std::thread::current().name().unwrap_or("worker")
        ));
        let malformed = "(window_positions: not valid)";
        fs::write(&path, malformed).expect("seed invalid layout");
        let no_character = reset_window_positions(&path, None).unwrap_err();
        assert!(no_character.contains("selected server character ID"));
        let invalid_layout = reset_window_positions(&path, Some(17)).unwrap_err();
        assert!(invalid_layout.contains("invalid UI layout"));
        assert_eq!(fs::read_to_string(&path).unwrap(), malformed);
        fs::remove_file(&path).expect("remove isolated test layout");
    }

    #[test]
    fn map_position_round_trips_by_character_and_reset_preserves_others() {
        let path = std::env::temp_dir().join(format!(
            "ui-layout-map-{}-{}-test.ron",
            std::process::id(),
            std::thread::current().name().unwrap_or("worker")
        ));
        assert_eq!(window_position(&path, 17, "SpellBookRoot").unwrap(), None);
        save_window_position(&path, 17, "WorldMapFrame", [210.0, 104.0]).unwrap();
        save_window_position(&path, 17, "SpellBookRoot", [40.0, 120.0]).unwrap();
        save_window_position(&path, 18, "WorldMapFrame", [75.0, 80.0]).unwrap();
        save_window_position(&path, 18, "SpellBookRoot", [70.0, 90.0]).unwrap();
        assert_eq!(
            window_position(&path, 17, "WorldMapFrame").unwrap(),
            Some([210.0, 104.0])
        );
        assert_eq!(
            window_position(&path, 17, "SpellBookRoot").unwrap(),
            Some([40.0, 120.0])
        );
        reset_window_positions(&path, Some(17)).unwrap();
        assert_eq!(window_position(&path, 17, "WorldMapFrame").unwrap(), None);
        assert_eq!(window_position(&path, 17, "SpellBookRoot").unwrap(), None);
        assert_eq!(
            window_position(&path, 18, "WorldMapFrame").unwrap(),
            Some([75.0, 80.0])
        );
        assert_eq!(
            window_position(&path, 18, "SpellBookRoot").unwrap(),
            Some([70.0, 90.0])
        );
        let raw = fs::read_to_string(&path).unwrap();
        fs::write(&path, "(window_positions: invalid)").unwrap();
        assert!(window_position(&path, 18, "SpellBookRoot").is_err());
        assert!(save_window_position(&path, 17, "SpellBookRoot", [1.0, 2.0]).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "(window_positions: invalid)"
        );
        fs::write(&path, raw).unwrap();
        fs::remove_file(path).unwrap();
    }

    fn temp_layout(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ui-layout-{name}-{}.ron", std::process::id()))
    }

    fn custom_settings() -> LayoutSettings {
        LayoutSettings {
            player_frame: UnitFrameSettings {
                frame_size: Some(150),
                font: Some(LayoutFont::ArialNarrow),
                text_size: Some(120),
            },
            chat: FrameSizeSettings {
                width: Some(640),
                height: None,
            },
            damage_meter: FrameSizeSettings {
                width: Some(300),
                height: Some(260),
            },
            ..Default::default()
        }
    }

    #[test]
    fn editing_a_preset_saves_a_player_layout_and_leaves_the_preset_unchanged() {
        let path = temp_layout("preset-edit");
        set_active_layout(&path, 17, "Forever").unwrap();
        set_active_layout(&path, 18, "Forever").unwrap();
        let saved = save_layout_settings(&path, 17, custom_settings()).unwrap();
        assert_eq!(saved.name, "Layout 1");
        assert_eq!(saved.skin, LayoutSkin::Forever);
        // Restart: the character's layout and its values come back from the file.
        let reloaded = active_layout(&path, 17).unwrap();
        assert_eq!(reloaded, saved);
        assert_eq!(reloaded.settings, custom_settings());
        // The preset another character uses, and the preset chosen again, keep their values.
        let other = active_layout(&path, 18).unwrap();
        assert_eq!(other.name, "Forever");
        assert_eq!(other.settings, LayoutSettings::default());
        let preset = set_active_layout(&path, 17, "Forever").unwrap();
        assert_eq!(preset.settings, LayoutSettings::default());
        // The player layout is still there to return to.
        assert_eq!(set_active_layout(&path, 17, "Layout 1").unwrap(), saved);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn editing_a_player_layout_updates_it_in_place_and_a_second_preset_edit_gets_its_own() {
        let path = temp_layout("layout-edit");
        save_layout_settings(&path, 17, custom_settings()).unwrap();
        let mut changed = custom_settings();
        changed.chat.height = Some(300);
        let saved = save_layout_settings(&path, 17, changed).unwrap();
        assert_eq!(saved.name, "Layout 1");
        assert_eq!(saved.skin, LayoutSkin::Forever);
        assert_eq!(active_layout(&path, 17).unwrap().settings, changed);
        // Another character edits the default Forever preset: its own layout, the first untouched.
        let second = save_layout_settings(&path, 18, LayoutSettings::default()).unwrap();
        assert_eq!(second.name, "Layout 2");
        assert_eq!(active_layout(&path, 17).unwrap().settings, changed);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn layout_names_list_the_presets_then_each_saved_player_layout() {
        let path = temp_layout("names");
        assert_eq!(layout_names(&path).unwrap(), ["Modern", "Forever"]);
        set_active_layout(&path, 17, "Forever").unwrap();
        save_layout_settings(&path, 17, custom_settings()).unwrap();
        save_layout_settings(&path, 18, LayoutSettings::default()).unwrap();
        assert_eq!(
            layout_names(&path).unwrap(),
            ["Modern", "Forever", "Layout 1", "Layout 2"]
        );
        // Clearing a player layout's settings keeps the layout, drawn as its preset.
        let reset = save_layout_settings(&path, 17, LayoutSettings::default()).unwrap();
        assert_eq!(reset.name, "Layout 1");
        assert_eq!(reset.skin, LayoutSkin::Forever);
        assert_eq!(active_layout(&path, 17).unwrap(), reset);
        assert_eq!(layout_names(&path).unwrap().len(), 4);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn slider_positions_snap_to_the_nearest_step_inside_the_range() {
        assert_eq!(UNIT_FRAME_SIZE_RANGE.snap(148.0), 150);
        assert_eq!(UNIT_FRAME_SIZE_RANGE.snap(147.4), 145);
        assert_eq!(UNIT_FRAME_SIZE_RANGE.snap(40.0), 100);
        assert_eq!(UNIT_FRAME_SIZE_RANGE.snap(900.0), 200);
        assert_eq!(UNIT_FRAME_TEXT_SIZE_RANGE.snap(126.0), 130);
        assert_eq!(CHAT_WIDTH_RANGE.snap(600.4), 600);
    }

    #[test]
    fn unreadable_layout_reports_path_without_creating_replacement() {
        let path = std::env::temp_dir().join(format!("ui-layout-reset-{}-dir", std::process::id()));
        fs::create_dir(&path).expect("create unreadable layout path");
        let error = reset_window_positions(&path, Some(17)).unwrap_err();
        assert!(error.contains("failed to read UI layout"));
        assert!(error.contains(path.to_str().unwrap()));
        assert!(path.is_dir());
        fs::remove_dir(&path).expect("remove isolated test directory");
    }
}
