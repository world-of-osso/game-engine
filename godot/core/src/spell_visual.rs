//! Retail spell visuals from the local-CASC DB2 exports (`scripts/export_db2_csv.py`):
//! `SpellXSpellVisual` picks a spell's `SpellVisual` by priority among the rows whose
//! caster `PlayerCondition` holds (TrinityCore `ConditionMgr::IsPlayerMeetingCondition`);
//! `SpellVisualEvent` starts a `SpellVisualKit` on the caster or target at a cast event;
//! the kit's `SpellVisualKitEffect` rows are model attachments
//! (`SpellVisualKitModelAttach` → `SpellVisualEffectName` model) and a unit animation
//! (`SpellVisualAnim`, directly or through `AnimKit` → `AnimKitSegment`) and sounds
//! (`SoundKit` → `SoundKitEntry` files). Missiles come
//! from the visual's `SpellVisualMissile` set. `AnimationData.Fallback`
//! ([`read_animation_fallbacks`]) substitutes a clip a model lacks.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::csv_util::{parse_csv_line, parse_csv_records};
use crate::db2_cache::{CacheKey, load_or_build};

mod conditions;
#[path = "sound/footstep_kits.rs"]
pub mod footstep_kits;
mod kits;
#[path = "spell_visual_melee.rs"]
mod melee;
mod sounds;
#[path = "spell_visual_voice.rs"]
mod voice;
pub use melee::{MeleeHand, SwingResult};
pub use sounds::{BOW_RELEASE_KIT, CROSSBOW_RELEASE_KIT, GUN_RELEASE_KIT};
pub use voice::{UnitSound, VoiceSource, player_displays};

/// Bump when the cached catalog layout or its build rules change.
const CACHE_FORMAT: u32 = 22;

const SOURCE_TABLES: [&str; 31] = [
    "SpellEffect",
    "ChrSpecialization",
    "SpellXSpellVisual",
    "SpellVisual",
    "SpellVisualEvent",
    "SpellVisualKitEffect",
    "ShadowyEffect",
    "SpellProceduralEffect",
    "SpellVisualKitModelAttach",
    "Positioner",
    "PositionerState",
    "PositionerStateEntry",
    "SpellVisualEffectName",
    "SpellVisualAnim",
    "SpellVisualMissile",
    "AnimKitSegment",
    "PlayerCondition",
    "SpellMisc",
    "SoundKit",
    "SoundKitEntry",
    "CreatureSoundData",
    "CreatureDisplayInfo",
    "CreatureModelData",
    "ChrModel",
    "ChrRaceXChrModel",
    "WeaponSwingSounds2",
    "WeaponImpactSounds",
    "ItemSubClass",
    "Item",
    "ItemDisplayInfo",
    "Material",
];

/// `SpellVisualKitEffect.EffectType` of a model attachment, a sound kit and a unit
/// animation (WoWDBDefs `SpellVisualKitEffect.dbd`: "5: SoundKitID").
const EFFECT_PROCEDURAL: u32 = 1;
const EFFECT_MODEL_ATTACH: u32 = 2;
const EFFECT_SOUND_KIT: u32 = 5;
const EFFECT_ANIM: u32 = 6;
const EFFECT_SHADOWY: u32 = 7;
/// A unit sound: the kit's unit plays its own `CreatureSoundData` sound of this type
/// (WoWDBDefs `SpellVisualKitEffectType.dbde`: "10 UnitSoundType").
const EFFECT_UNIT_SOUND: u32 = 10;
/// `SoundKit.Flags` 0x200: the sound loops (WoWDBDefs `SoundKit.dbd`).
const SOUND_KIT_LOOPING: i64 = 0x200;

/// `PlayerCondition.Flags` (TrinityCore `PlayerConditionFlags`).
const CONDITION_INVERT: i64 = 0x0008;
const CONDITION_DISABLED: i64 = 0x0100;

/// `SpellVisualEvent.StartEvent` / `EndEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VisualEvent {
    PrecastStart,
    PrecastEnd,
    Cast,
    TravelStart,
    TravelEnd,
    Impact,
    AuraStart,
    AuraEnd,
    ChannelStart,
    ChannelEnd,
    OneShot,
    Other(u32),
    /// Display kit start/end (DB2 `StartEvent` 9, `EndEvent` 10): art held for as long as
    /// the display lasts, which for an area trigger is its whole lifetime.
    DisplayStart,
    DisplayEnd,
}

impl VisualEvent {
    fn from_db2(value: u32) -> Self {
        match value {
            1 => Self::PrecastStart,
            2 => Self::PrecastEnd,
            3 => Self::Cast,
            4 => Self::TravelStart,
            5 => Self::TravelEnd,
            6 => Self::Impact,
            7 => Self::AuraStart,
            8 => Self::AuraEnd,
            // 9/10 are authored `SpellVisualEvent` rows too: the display kit that an area
            // trigger holds for its lifetime.
            9 => Self::DisplayStart,
            10 => Self::DisplayEnd,
            11 => Self::ChannelStart,
            12 => Self::ChannelEnd,
            13 => Self::OneShot,
            other => Self::Other(other),
        }
    }
}

/// A kit's target (`SpellVisualEvent.TargetType`): 1 caster, 2 every unit the spell hit,
/// 3 area trigger, 4 explicit target, and 5 missile. Unknown values stay explicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum KitTarget {
    Caster,
    HitUnits,
    AreaTrigger,
    PrimaryTarget,
    Missile,
    Other(u32),
}

impl KitTarget {
    fn from_db2(value: u32) -> Self {
        match value {
            1 => Self::Caster,
            2 => Self::HitUnits,
            3 => Self::AreaTrigger,
            4 => Self::PrimaryTarget,
            5 => Self::Missile,
            other => Self::Other(other),
        }
    }
}

/// What a caster's `PlayerCondition` is evaluated against.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CasterContext {
    /// Replicated PlayerCondition encoding: 0 unknown, 1 Horde, 2 Alliance.
    pub current_pvp_faction: u8,
    pub race: u8,
    pub class: u8,
    pub gender: u8,
    pub level: u32,
    /// `ChrSpecialization.OrderIndex` of the primary spec; `None` passes spec checks.
    pub spec_order_index: Option<u8>,
    /// `Item.SubclassID` of the equipped main-hand weapon.
    pub main_hand_subclass: Option<u8>,
    /// Replicated active spell IDs and stack counts of this caster.
    pub auras: Vec<(u32, u32)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PlayerCondition {
    flags: i64,
    class_mask: i64,
    race_mask: u64,
    gender: i64,
    min_level: i64,
    max_level: i64,
    spec_index: i64,
    weapon_subclass_mask: i64,
    aura_spell: u32,
    aura_stacks: u32,
    aura_inverted: bool,
    current_pvp_faction: u8,
    /// Some other requirement the client cannot evaluate here is set.
    unsupported: bool,
}

impl PlayerCondition {
    /// `ConditionMgr::IsPlayerMeetingCondition` over the evaluable fields, inverted by
    /// `Invert`. A condition with an unsupported requirement never holds.
    fn holds(&self, caster: &CasterContext) -> bool {
        if self.unsupported {
            return false;
        }
        self.meets(caster) != (self.flags & CONDITION_INVERT != 0)
    }

    fn meets(&self, caster: &CasterContext) -> bool {
        if self.flags & CONDITION_DISABLED != 0 {
            return true;
        }
        let level = i64::from(caster.level);
        let race_bit = 1u64.checked_shl(u32::from(caster.race).wrapping_sub(1));
        let checks = [
            self.min_level == 0 || level >= self.min_level,
            self.max_level == 0 || level <= self.max_level,
            self.race_mask == 0 || race_bit.is_some_and(|bit| self.race_mask & bit != 0),
            self.class_mask == 0 || self.class_mask & (1 << (caster.class.max(1) - 1)) != 0,
            self.gender < 0 || self.gender == i64::from(caster.gender),
            self.spec_index < 0
                || caster
                    .spec_order_index
                    .is_none_or(|index| i64::from(index) == self.spec_index),
            self.weapon_subclass_mask == 0
                || caster
                    .main_hand_subclass
                    .is_some_and(|subclass| self.weapon_subclass_mask & (1 << subclass) != 0),
            self.meets_aura(caster),
            self.current_pvp_faction == 0 || self.current_pvp_faction == caster.current_pvp_faction,
        ];
        checks.into_iter().all(|check| check)
    }

    fn meets_aura(&self, caster: &CasterContext) -> bool {
        if self.aura_spell == 0 {
            return true;
        }
        let present = caster
            .auras
            .iter()
            .any(|&(spell, stacks)| spell == self.aura_spell && stacks >= self.aura_stacks);
        present != self.aura_inverted
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct VisualChoice {
    visual_id: u32,
    priority: i64,
    difficulty: i64,
    caster_condition: u32,
    /// A unit or viewer condition is required; those are not evaluated.
    other_condition: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EventRow {
    start: VisualEvent,
    end: VisualEvent,
    target: KitTarget,
    kit_id: u32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct VisualRow {
    missile_set: u32,
    events: Vec<EventRow>,
}

/// One model a kit attaches to its unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitModel {
    pub model_fdid: u32,
    /// M2 attachment id; `None` (-1) places the model at the unit's origin.
    pub attachment: Option<u8>,
    /// Offset in the attachment's WoW-space frame (yards).
    pub offset: [f32; 3],
    /// Radians about the attachment's up, right and forward axes.
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    /// `SpellVisualKitModelAttach.Scale` × `SpellVisualEffectName.Scale`.
    pub scale: f32,
    /// Effect-name scale bounds, absent when both exported bounds are zero.
    pub allowed_scale: Option<(f32, f32)>,
    /// SpellVisualEffectName.Alpha, applied to both meshes and particles.
    pub alpha: f32,
    /// Seconds after the kit starts before the model appears.
    pub start_delay: f32,
    /// `StartAnimID`, `AnimID` and `EndAnimID`: the model's clip when the kit starts,
    /// while it is held and when it ends; `None` is unset (-1).
    pub start_anim_id: Option<u16>,
    pub anim_id: Option<u16>,
    pub end_anim_id: Option<u16>,
}

impl KitModel {
    /// Return the authored scale product clamped to its EffectName range, when present.
    pub fn scale_with_allowed_range(&self) -> f32 {
        self.allowed_scale
            .map_or(self.scale, |(min, max)| self.scale.clamp(min, max))
    }
}

/// One `SoundKitEntry` file of a sound kit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundFile {
    pub fdid: u32,
    /// Relative chance of being the one played.
    pub frequency: u32,
    pub volume: f32,
}

/// A `SoundKit` a kit plays on its unit: one of its files, picked by frequency.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KitSound {
    pub sound_kit_id: u32,
    /// `SoundKit.VolumeFloat`.
    pub volume: f32,
    /// Loops while its kit lasts (Flags 0x200).
    pub looping: bool,
    /// Full volume up to `min_distance` yards; silent past `distance_cutoff`.
    pub min_distance: f32,
    pub distance_cutoff: f32,
    /// Its `SoundKitEntry` files in ID order (no spell kit's entry has a
    /// `PlayerConditionID` in 12.1.0.69933).
    pub files: Vec<SoundFile>,
}

/// The unit animation a kit requests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KitAnimation {
    pub anim_id: u16,
    /// Held until the kit ends (a precast or channel loop) rather than played once.
    pub looping: bool,
}

/// A `ShadowyEffect` row referenced by `SpellVisualKitEffect` type 7.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ShadowyEffect {
    pub id: u32,
    /// Raw DB2 RGB integer; its renderer conversion is an inferred choice.
    pub primary_color: u32,
    /// Raw DB2 RGB integer; its renderer conversion is an inferred choice.
    pub secondary_color: u32,
    pub duration: f32,
    pub value: f32,
    pub fade_in_time: f32,
    pub fade_out_time: f32,
    /// Raw enum value. Its local DB2 definition is unavailable.
    pub attach_pos: u32,
    pub flags: u32,
    pub inner_strength: f32,
    pub outer_strength: f32,
    pub initial_delay: f32,
    /// Raw curve ID; curve evaluation is not implemented.
    pub curve_id: u32,
    pub priority: i32,
}

impl ShadowyEffect {
    /// INFERRED: linear fade-in and fade-out multiply to form the local render envelope.
    pub fn render_strength_at(&self, elapsed: f32) -> f32 {
        let age = elapsed - self.initial_delay;
        if age < 0.0 || age >= self.duration {
            return 0.0;
        }
        let fade_in = if self.fade_in_time <= 0.0 {
            1.0
        } else {
            (age / self.fade_in_time).clamp(0.0, 1.0)
        };
        let fade_out = if self.fade_out_time <= 0.0 {
            1.0
        } else {
            ((self.duration - age) / self.fade_out_time).clamp(0.0, 1.0)
        };
        self.value * fade_in * fade_out
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct KitRow {
    models: Vec<KitModel>,
    sound_kits: Vec<u32>,
    unit_sounds: Vec<UnitSound>,
    alpha: Option<f32>,
    shadowy_effects: Vec<ShadowyEffect>,
    /// (`SpellVisualAnim.InitialAnimID`, `LoopAnimID`, `AnimKitID`).
    anim: Option<(i32, i32, u32)>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct SegmentRow {
    order: u32,
    anim_id: i32,
    loop_to: i32,
}

/// A kit started at one visual event.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualKit {
    pub kit_id: u32,
    pub target: KitTarget,
    /// The event that ends the kit (`OneShot` when it plays out once).
    pub end: VisualEvent,
    pub models: Vec<KitModel>,
    pub animation: Option<KitAnimation>,
    /// Model alpha while an authored aura kit is active.
    pub alpha: Option<f32>,
    /// Type-7 `ShadowyEffect` rows in authored kit-effect order.
    pub shadowy_effects: Vec<ShadowyEffect>,
    pub sounds: Vec<KitSound>,
    /// Sounds of the kit's unit's own voice (`CreatureSoundData`).
    pub unit_sounds: Vec<UnitSound>,
}

/// A missile the visual launches from the caster at the cast event.
#[derive(Clone, Debug, PartialEq)]
pub struct VisualMissile {
    pub model_fdid: u32,
    pub scale: f32,
    /// Caster attachment it leaves from and target attachment it flies to (`None`: origin).
    pub cast_attachment: Option<u8>,
    pub impact_attachment: Option<u8>,
    /// `SoundEntriesID`: the sound kit the missile plays while it flies.
    pub sound: Option<KitSound>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MissileRow {
    effect_name: u32,
    attachment: i32,
    destination: i32,
    sound_kit: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct EffectName {
    model_fdid: u32,
    scale: f32,
    alpha: f32,
    allowed_scale: Option<(f32, f32)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SpellVisualCatalog {
    spells: HashMap<u32, Vec<VisualChoice>>,
    detection_auras: HashSet<u32>,
    concealment_auras: HashSet<u32>,
    visuals: HashMap<u32, VisualRow>,
    kits: HashMap<u32, KitRow>,
    anim_kits: HashMap<u32, Vec<SegmentRow>>,
    missiles: HashMap<u32, Vec<MissileRow>>,
    effect_names: HashMap<u32, EffectName>,
    conditions: HashMap<u32, PlayerCondition>,
    /// `ChrSpecialization.ID` → zero-based `OrderIndex` (including Initial).
    spec_order_indices: HashMap<u32, u8>,
    /// `SpellMisc.Speed` (yd/s) of spells with a travel speed.
    speeds: HashMap<u32, f32>,
    /// The sound kits spell visual kits, missiles, unit voices and melee play.
    sound_kits: HashMap<u32, KitSound>,
    voices: voice::Voices,
    melee: melee::MeleeSounds,
    /// CreatureDisplayInfo.StateSpellVisualKitID, held while that display is visible.
    display_state_kits: HashMap<u32, u32>,
}

/// Rows of one exported CSV with named column access.
struct Table {
    path: PathBuf,
    columns: HashMap<String, usize>,
    rows: Vec<Vec<String>>,
}

impl Table {
    fn read(dir: &Path, name: &str) -> Result<Self, String> {
        let path = dir.join(format!("{name}.csv"));
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("read {}: {error}", path.display()))?;
        // Condition failure text and specialization descriptions span quoted lines.
        let mut rows = if matches!(name, "PlayerCondition" | "ChrSpecialization") {
            parse_csv_records(&text)
        } else {
            text.lines().map(parse_csv_line).collect()
        };
        if rows.is_empty() {
            return Err(format!("{} is empty", path.display()));
        }
        let header = rows.remove(0);
        let columns = header
            .into_iter()
            .enumerate()
            .map(|(index, column)| (column, index))
            .collect();
        Ok(Self {
            path,
            columns,
            rows,
        })
    }

    fn column(&self, name: &str) -> Result<usize, String> {
        self.columns
            .get(name)
            .copied()
            .ok_or_else(|| format!("{} missing {name} column", self.path.display()))
    }

    fn indices<const N: usize>(&self, names: [&str; N]) -> Result<[usize; N], String> {
        let mut indices = [0; N];
        for (slot, name) in indices.iter_mut().zip(names) {
            *slot = self.column(name)?;
        }
        Ok(indices)
    }

    /// Integer cells of `names`, per row; a malformed cell fails the load.
    fn ints<const N: usize>(&self, names: [&str; N]) -> Result<Vec<[i64; N]>, String> {
        let indices = self.indices(names)?;
        self.rows
            .iter()
            .enumerate()
            .map(|(line, row)| {
                let mut values = [0i64; N];
                for (value, &index) in values.iter_mut().zip(&indices) {
                    let cell = row.get(index).map(String::as_str).unwrap_or_default();
                    *value = parse_number(cell).ok_or_else(|| {
                        format!(
                            "{} row {}: bad value {cell:?}",
                            self.path.display(),
                            line + 2
                        )
                    })?;
                }
                Ok(values)
            })
            .collect()
    }

    fn floats<const N: usize>(&self, names: [&str; N]) -> Result<Vec<[f32; N]>, String> {
        let indices = self.indices(names)?;
        self.rows
            .iter()
            .enumerate()
            .map(|(line, row)| {
                let mut values = [0f32; N];
                for (value, &index) in values.iter_mut().zip(&indices) {
                    let cell = row.get(index).map(String::as_str).unwrap_or_default();
                    *value = cell.parse().map_err(|_| {
                        format!(
                            "{} row {}: bad float {cell:?}",
                            self.path.display(),
                            line + 2
                        )
                    })?;
                }
                Ok(values)
            })
            .collect()
    }
}

/// `AnimationData.Fallback` pairs (clip → substitute) of `dir`'s export.
pub fn read_animation_fallbacks(dir: &Path) -> Result<HashMap<u16, u16>, String> {
    let data = Table::read(dir, "AnimationData")?;
    Ok(data
        .ints(["ID", "Fallback"])?
        .into_iter()
        .filter(|[id, fallback]| id != fallback)
        .map(|[id, fallback]| (id as u16, fallback as u16))
        .collect())
}

fn parse_number(cell: &str) -> Option<i64> {
    if cell.is_empty() {
        return Some(0);
    }
    cell.parse::<i64>()
        .ok()
        .or_else(|| cell.parse::<f64>().ok().map(|value| value as i64))
}

fn attachment(value: i64) -> Option<u8> {
    u8::try_from(value).ok()
}

fn anim_id(value: i64) -> Option<u16> {
    u16::try_from(value).ok().filter(|&id| id != u16::MAX)
}

/// DB2 start events an area trigger must not replay (native-evidence-12.1.5/
/// AT-visual-held-kit.md): the gate events 9, 10, 14, 15, 16 and 17, and the channel events
/// 11 and 12, which the dispatcher's channel gate already skips. An area trigger re-issues
/// every kit that starts at any other event and ends at [`VisualEvent::OneShot`].
const NOT_REPLAYED_START: [u32; 8] = [9, 10, 11, 12, 14, 15, 16, 17];

/// Whether an area trigger's periodic update re-issues this kit: retail's dispatcher replays
/// records whose start event is not a channel/gate event and whose end event is the
/// one-shot sentinel (13).
pub fn replays_kit(start: VisualEvent, end: VisualEvent) -> bool {
    let start = match start {
        VisualEvent::PrecastStart => 1,
        VisualEvent::PrecastEnd => 2,
        VisualEvent::Cast => 3,
        VisualEvent::TravelStart => 4,
        VisualEvent::TravelEnd => 5,
        VisualEvent::Impact => 6,
        VisualEvent::AuraStart => 7,
        VisualEvent::AuraEnd => 8,
        VisualEvent::ChannelStart => 11,
        VisualEvent::ChannelEnd => 12,
        VisualEvent::OneShot => 13,
        VisualEvent::Other(value) => value,
        VisualEvent::DisplayStart | VisualEvent::DisplayEnd => return false,
    };
    end == VisualEvent::OneShot && !NOT_REPLAYED_START.contains(&start)
}

fn visual_cache_sources(db2_dir: &Path) -> Result<Vec<(String, std::path::PathBuf)>, String> {
    let mut receipts = crate::db2_source::TableReceipts::for_catalog(db2_dir)?;
    SOURCE_TABLES
        .iter()
        .map(|table| {
            let name = format!("{table}.csv");
            Ok((
                receipts.key(Path::new(&name), "tables")?,
                db2_dir.join(name),
            ))
        })
        .collect()
}

impl SpellVisualCatalog {
    /// The cache file name for these exact routed DB2 exports.
    pub fn cache_file_name(db2_dir: &Path) -> Result<String, String> {
        let keys: Vec<_> = visual_cache_sources(db2_dir)?
            .into_iter()
            .map(|(key, _)| key)
            .collect();
        let identity = crate::db2_source::namespace(&keys);
        Ok(format!("spell_visuals-{identity}-v{CACHE_FORMAT}.bin"))
    }

    /// The catalog of `db2_dir`'s CSVs, cached (bincode) at `cache_path`.
    pub fn load(db2_dir: &Path, cache_path: &Path) -> Result<Self, String> {
        let sources = visual_cache_sources(db2_dir)?;
        let key = CacheKey::new(CACHE_FORMAT, "routed", sources)?;
        load_or_build(cache_path, &key, || Self::build(db2_dir))
    }

    pub fn build(dir: &Path) -> Result<Self, String> {
        let mut catalog = Self::default();
        catalog.read_spell_visuals(dir)?;
        catalog.read_aura_effects(dir)?;
        catalog.read_visuals(dir)?;
        catalog.read_kits(dir)?;
        catalog.read_anims(dir)?;
        catalog.read_missiles(dir)?;
        catalog.read_conditions(dir)?;
        catalog.read_specializations(dir)?;
        catalog.read_speeds(dir)?;
        catalog.read_voices(dir)?;
        catalog.read_display_state_kits(dir)?;
        catalog.read_melee(dir)?;
        catalog.read_sound_kits(dir)?;
        Ok(catalog)
    }

    fn read_aura_effects(&mut self, dir: &Path) -> Result<(), String> {
        // TrinityCore SpellEffectInfo::IsUnitOwnedAuraEffect: direct, area and pet auras.
        const UNIT_AURA_EFFECTS: [i64; 10] = [6, 35, 65, 119, 128, 129, 143, 174, 202, 271];
        const MOD_STEALTH: i64 = 16;
        const MOD_STEALTH_DETECT: i64 = 17;
        const MOD_INVISIBILITY: i64 = 18;
        const MOD_INVISIBILITY_DETECT: i64 = 19;
        for [spell, effect, aura] in
            Table::read(dir, "SpellEffect")?.ints(["SpellID", "Effect", "EffectAura"])?
        {
            if !UNIT_AURA_EFFECTS.contains(&effect) {
                continue;
            }
            match aura {
                MOD_STEALTH | MOD_INVISIBILITY => {
                    self.concealment_auras.insert(spell as u32);
                }
                MOD_STEALTH_DETECT | MOD_INVISIBILITY_DETECT => {
                    self.detection_auras.insert(spell as u32);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Whether a persistent aura's visual is available to the local viewer.
    pub fn aura_visual_visible(&self, spell_id: u32, viewer_auras: &[u32]) -> bool {
        !self.detection_auras.contains(&spell_id)
            || viewer_auras
                .iter()
                .any(|id| self.concealment_auras.contains(id))
    }

    fn read_display_state_kits(&mut self, dir: &Path) -> Result<(), String> {
        self.display_state_kits = Table::read(dir, "CreatureDisplayInfo")?
            .ints(["ID", "StateSpellVisualKitID"])?
            .into_iter()
            .filter(|[_, kit]| *kit != 0)
            .map(|[display, kit]| (display as u32, kit as u32))
            .collect();
        Ok(())
    }

    fn read_spell_visuals(&mut self, dir: &Path) -> Result<(), String> {
        let table = Table::read(dir, "SpellXSpellVisual")?;
        for [
            spell,
            visual,
            difficulty,
            priority,
            caster,
            caster_unit,
            viewer_unit,
            viewer,
        ] in spell_visual_links(&table)?
        {
            self.spells
                .entry(spell as u32)
                .or_default()
                .push(VisualChoice {
                    visual_id: visual as u32,
                    priority,
                    difficulty,
                    caster_condition: caster as u32,
                    other_condition: caster_unit != 0 || viewer_unit != 0 || viewer != 0,
                });
        }
        Ok(())
    }

    fn read_visuals(&mut self, dir: &Path) -> Result<(), String> {
        let visuals = Table::read(dir, "SpellVisual")?;
        for [id, missile_set] in visuals.ints(["ID", "SpellVisualMissileSetID"])? {
            self.visuals.entry(id as u32).or_default().missile_set = missile_set as u32;
        }
        let events = Table::read(dir, "SpellVisualEvent")?;
        for [visual, start, end, target, kit] in events.ints([
            "SpellVisualID",
            "StartEvent",
            "EndEvent",
            "TargetType",
            "SpellVisualKitID",
        ])? {
            self.visuals
                .entry(visual as u32)
                .or_default()
                .events
                .push(EventRow {
                    start: VisualEvent::from_db2(start as u32),
                    end: VisualEvent::from_db2(end as u32),
                    target: KitTarget::from_db2(target as u32),
                    kit_id: kit as u32,
                });
        }
        Ok(())
    }

    fn read_missiles(&mut self, dir: &Path) -> Result<(), String> {
        let missiles = Table::read(dir, "SpellVisualMissile")?;
        let mut rows = missiles.ints([
            "SpellVisualMissileSetID",
            "ID",
            "SpellVisualEffectNameID",
            "Attachment",
            "DestinationAttachment",
            "SoundEntriesID",
        ])?;
        rows.sort_by_key(|&[set, id, ..]| (set, id));
        for [set, _, effect_name, attachment, destination, sound_kit] in rows {
            self.missiles
                .entry(set as u32)
                .or_default()
                .push(MissileRow {
                    effect_name: effect_name as u32,
                    attachment: attachment as i32,
                    destination: destination as i32,
                    sound_kit: sound_kit as u32,
                });
        }
        Ok(())
    }

    fn read_speeds(&mut self, dir: &Path) -> Result<(), String> {
        let misc = Table::read(dir, "SpellMisc")?;
        let ids = misc.ints(["SpellID", "DifficultyID"])?;
        let speeds = misc.floats(["Speed"])?;
        for ([spell, difficulty], [speed]) in ids.into_iter().zip(speeds) {
            if difficulty == 0 && speed > 0.0 && self.spells.contains_key(&(spell as u32)) {
                self.speeds.insert(spell as u32, speed);
            }
        }
        Ok(())
    }

    /// The primary spec's DB2 order, not its ID or the one-based Lua spec index.
    /// Missing/unknown IDs skip specialization comparisons, as in TrinityCore.
    pub fn specialization_order_index(&self, spec_id: u32) -> Option<u8> {
        self.spec_order_indices.get(&spec_id).copied()
    }

    /// The `SpellVisual` a caster shows for `spell_id` in open-world difficulty: the
    /// highest-priority `SpellXSpellVisual` row whose caster condition holds.
    pub fn visual_for_spell(&self, spell_id: u32, caster: &CasterContext) -> Option<u32> {
        self.spells
            .get(&spell_id)?
            .iter()
            .filter(|choice| choice.difficulty == 0 && !choice.other_condition)
            .filter(|choice| {
                choice.caster_condition == 0
                    || self
                        .conditions
                        .get(&choice.caster_condition)
                        .is_some_and(|condition| condition.holds(caster))
            })
            .max_by_key(|choice| choice.priority)
            .map(|choice| choice.visual_id)
    }

    /// Whether the row is a display-state kit. Retail's area triggers show these for the
    /// trigger's lifetime: they are the held ground look (Consecration's 59234, Death and
    /// Decay's 243682), not the cast burst.
    fn shows_while_held(row: &EventRow) -> bool {
        matches!(
            (row.start, row.end),
            (VisualEvent::DisplayStart, VisualEvent::DisplayEnd)
        )
    }

    /// The one `SpellVisual` an area trigger shows. Retail picks a single `SpellXSpellVisual`
    /// row per cast; the trigger replica carries no caster, so this is the highest-priority
    /// open-world row without a caster condition, Retail's choice for a caster that fails
    /// every variant's `PlayerCondition`. The conditional variants restyle the same ground
    /// art (Consecration's 10.2 tier-set 134795, Death and Decay's Contamination 173378), so
    /// adding them would draw a second disc.
    fn area_trigger_visual(&self, spell_id: u32) -> Option<u32> {
        self.spells
            .get(&spell_id)?
            .iter()
            .filter(|choice| {
                choice.difficulty == 0 && !choice.other_condition && choice.caster_condition == 0
            })
            .max_by_key(|choice| choice.priority)
            .map(|choice| choice.visual_id)
    }

    /// Kits an area trigger shows for a spell: first the display kits, which are held for
    /// the trigger's whole lifetime, then the one-shots that start it.
    pub fn area_trigger_kits(&self, spell_id: u32) -> Vec<VisualKit> {
        let Some(row) = self
            .area_trigger_visual(spell_id)
            .and_then(|visual| self.visuals.get(&visual))
        else {
            return Vec::new();
        };
        let mut kits: Vec<VisualKit> = Vec::new();
        for held in [true, false] {
            for event in &row.events {
                if event.target != KitTarget::AreaTrigger {
                    continue;
                }
                let shows = if held {
                    Self::shows_while_held(event)
                } else {
                    replays_kit(event.start, event.end)
                };
                if !shows || event.kit_id == 0 {
                    continue;
                }
                let kit = self.resolve_kit(event.kit_id, event.target, event.end);
                if !kits.iter().any(|known| known.kit_id == kit.kit_id) {
                    kits.push(kit);
                }
            }
        }
        kits
    }

    pub fn kits(&self, visual_id: u32, event: VisualEvent) -> Vec<VisualKit> {
        let Some(visual) = self.visuals.get(&visual_id) else {
            return Vec::new();
        };
        visual
            .events
            .iter()
            .filter(|row| row.start == event)
            .map(|row| self.resolve_kit(row.kit_id, row.target, row.end))
            .collect()
    }

    /// Resolve an authored kit on a visual for offline diagnostic playback.
    pub fn diagnostic_kit(&self, visual_id: u32, kit_id: u32) -> Option<VisualKit> {
        let event = self
            .visuals
            .get(&visual_id)?
            .events
            .iter()
            .find(|event| event.kit_id == kit_id && kit_id != 0)?;
        Some(self.resolve_kit(event.kit_id, event.target, event.end))
    }

    /// Source ID lookup without cloning kit assets during per-frame synchronization.
    pub fn display_state_kit_id(&self, display_id: u32) -> Option<u32> {
        self.display_state_kits.get(&display_id).copied()
    }

    /// A display's authored ambient kit, independent from a cast or unit aura.
    pub fn display_state_kit(&self, display_id: u32) -> Option<VisualKit> {
        let kit_id = self.display_state_kit_id(display_id)?;
        Some(self.resolve_kit(kit_id, KitTarget::Caster, VisualEvent::DisplayEnd))
    }

    /// Mount rider AnimKits are scheduled in full by MountSpecialCatalog, not the
    /// legacy first-segment spell animation resolver. Return remaining supported effects.
    pub fn mount_special_kit(&self, kit_id: u32) -> VisualKit {
        let mut kit = self.resolve_kit(kit_id, KitTarget::Caster, VisualEvent::OneShot);
        kit.animation = None;
        kit
    }

    fn resolve_kit(&self, kit_id: u32, target: KitTarget, end: VisualEvent) -> VisualKit {
        let kit = self.kits.get(&kit_id);
        VisualKit {
            kit_id,
            target,
            end,
            models: kit.map(|kit| kit.models.clone()).unwrap_or_default(),
            animation: kit
                .and_then(|kit| kit.anim)
                .and_then(|anim| self.kit_animation(anim, end))
                .or_else(|| kit.and_then(|kit| kits::consumption_animation(kit, target, end))),
            alpha: kit.and_then(|kit| kit.alpha),
            shadowy_effects: kit
                .map(|kit| kit.shadowy_effects.clone())
                .unwrap_or_default(),
            sounds: kit
                .into_iter()
                .flat_map(|kit| &kit.sound_kits)
                .filter_map(|id| self.sound_kits.get(id))
                .cloned()
                .collect(),
            unit_sounds: kit.map(|kit| kit.unit_sounds.clone()).unwrap_or_default(),
        }
    }

    /// The first missile of `visual_id`'s missile set.
    pub fn missile(&self, visual_id: u32) -> Option<VisualMissile> {
        let set = self.visuals.get(&visual_id)?.missile_set;
        let row = self.missiles.get(&set)?.first()?;
        let name = self.effect_names.get(&row.effect_name)?;
        (name.model_fdid != 0).then(|| VisualMissile {
            model_fdid: name.model_fdid,
            scale: name.scale,
            cast_attachment: attachment(i64::from(row.attachment)),
            impact_attachment: attachment(i64::from(row.destination)),
            sound: self.sound_kits.get(&row.sound_kit).cloned(),
        })
    }

    /// `SpellMisc.Speed` of `spell_id` in yards per second; `None` resolves on arrival.
    pub fn missile_speed(&self, spell_id: u32) -> Option<f32> {
        self.speeds.get(&spell_id).copied()
    }
}

fn spell_visual_links(table: &Table) -> Result<Vec<[i64; 8]>, String> {
    table.ints([
        "SpellID",
        "SpellVisualID",
        "DifficultyID",
        "Priority",
        "CasterPlayerConditionID",
        "CasterUnitConditionID",
        "ViewerUnitConditionID",
        "ViewerPlayerConditionID",
    ])
}

#[cfg(test)]
#[path = "spell_visual_replay_tests.rs"]
mod replay_tests;
