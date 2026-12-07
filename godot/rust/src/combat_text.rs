//! Retail 12.1.5.70688 world-text events and animation. See the floating combat-text audit
//! for the native call sites and for differences from the screen-anchored self frame.

#[path = "combat_text/incoming.rs"]
pub(crate) mod incoming;

#[cfg(test)]
#[path = "combat_text/parity_tests.rs"]
mod parity_tests;

use game_engine_core::{
    combat_text_options::CombatTextOptions, status_text_data::break_up_large_numbers,
};
use shared::protocol::{CombatLogEvent, CombatLogKind, MissKind};

pub(crate) const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const HEAL_GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const PET_MELEE_ORANGE: [f32; 3] = [1.0, 132.0 / 255.0, 0.0];
const PET_SPELL_YELLOW: [f32; 3] = [1.0, 222.0 / 255.0, 0.0];

/// Display styles from the 40-byte records at 0x144868b78. The motion scale at +0x1c
/// is not a font multiplier. Heights below are the settled heights at +0x10.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    MeleeCrit,
    SpellDamage,
    MeleeDamage,
    Absorb,
    AbsorbCrit,
    Block,
    SpellCrit,
    Avoidance,
    Heal,
    HealCrit,
}

struct StyleRecord {
    fade_in_ms: u16,
    fade_out_ms: u16,
    lifetime_ms: u16,
    height: f32,
}

impl Style {
    fn record(self) -> StyleRecord {
        use Style::*;
        let (fade_in_ms, fade_out_ms, lifetime_ms, height) = match self {
            MeleeCrit => (100, 1000, 1250, 0.013_588_667),
            SpellDamage => (100, 600, 1000, 0.018_333_333),
            MeleeDamage => (100, 600, 1000, 0.012_833_333),
            Absorb | Block => (100, 1000, 1200, 0.018_333_333),
            AbsorbCrit | SpellCrit => (150, 1300, 1500, 0.024_933_333),
            Avoidance => (150, 750, 1500, 0.012_833_333),
            Heal => (150, 760, 1500, 0.018_333_333),
            HealCrit => (150, 1000, 1500, 0.024_933_333),
        };
        StyleRecord {
            fade_in_ms,
            fade_out_ms,
            lifetime_ms,
            height,
        }
    }

    pub(crate) fn screen_offset(self, options: &CombatTextOptions) -> f32 {
        if self.pops() {
            options.crit_screen_y
        } else {
            options.screen_y
        }
    }

    fn pops(self) -> bool {
        matches!(
            self,
            Self::MeleeCrit | Self::AbsorbCrit | Self::SpellCrit | Self::HealCrit
        )
    }
}

// The non-directional constructor writes 0.75 to +0x44 (0x141e688db–0x141e688e6).
// The update multiplies each of the three timing columns by that value.
const WORLD_SECONDS_PER_STYLE_MS: f32 = 0.00075;
const DDC_HEIGHT_SCALE: f32 = 0.6;
const HEIGHT_FLOOR_PX: f32 = 7.0;
pub(crate) const TEXT_FONT_SIZE: i32 = 64;
pub(crate) const SHADOW_OFFSET_DDC: f32 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WorldFrame {
    pub em_fraction: f32,
    pub alpha: f32,
    pub travel_progress: f32,
    pub drop: f32,
}

/// World text on the non-directional path. Both size and travel use the same camera-depth
/// admission as the Retail update (0x141e67ac1–0x141e67c64). A crit pops in place.
pub(crate) fn world_frame(
    style: Style,
    age: f32,
    depth: f32,
    viewport_height: f32,
    options: &CombatTextOptions,
) -> Option<WorldFrame> {
    let record = style.record();
    let lifetime = f32::from(record.lifetime_ms) * WORLD_SECONDS_PER_STYLE_MS;
    if age >= lifetime {
        return None;
    }
    let fade_in = f32::from(record.fade_in_ms) * WORLD_SECONDS_PER_STYLE_MS;
    let fade_out = f32::from(record.fade_out_ms) * WORLD_SECONDS_PER_STYLE_MS;
    let progress = age / lifetime;
    let (size_scale, travel_scale) = depth_scales(depth);
    let pops = style.pops();
    let pop = if pops { pop_scale(progress) } else { 1.0 };
    let height = record.height * pop * options.world_scale * size_scale;
    let floor = HEIGHT_FLOOR_PX / viewport_height;
    let travel_progress = if pops { 0.0 } else { progress * travel_scale };
    Some(WorldFrame {
        em_fraction: height.max(floor) / DDC_HEIGHT_SCALE,
        alpha: fade_alpha(age, fade_in, fade_out, lifetime),
        travel_progress,
        drop: options.gravity * age * travel_progress,
    })
}

/// Cam-forward depth, not Euclidean distance (0x141e67aef–0x141e67b1a).
fn depth_scales(depth: f32) -> (f32, f32) {
    if depth < 10.0 {
        let t = ((depth - 2.0) / 8.0).clamp(0.0, 1.0);
        return (2.0 - t, 0.2 + 0.8 * t);
    }
    let t = ((depth - 15.0) / 15.0).clamp(0.0, 1.0);
    (1.0 - 0.4 * t, 1.0 + 0.5 * t)
}

fn pop_scale(progress: f32) -> f32 {
    // The three linear segments at 0x144191030, evaluated before the pixel floor.
    if progress < 0.1 {
        0.1 + (2.0 - 0.1) * (progress / 0.1)
    } else if progress < 0.2 {
        2.0 - (progress - 0.1) / 0.1
    } else {
        1.0
    }
}

fn fade_alpha(age: f32, fade_in: f32, fade_out: f32, lifetime: f32) -> f32 {
    if age < fade_in {
        return age / fade_in;
    }
    if age <= fade_out {
        return 1.0;
    }
    (lifetime - age) / (lifetime - fade_out)
}

/// Only style 8 replaces itself. Otherwise choose the first free slot or scan high to low
/// for a strictly smaller compare amount (0x141e64ac0–0x141e64bef).
pub(crate) const SLOTS_PER_UNIT: usize = 4;

#[derive(Clone, Copy)]
pub(crate) struct Slot {
    pub style: Style,
    pub amount: u32,
}

pub(crate) fn select_slot(slots: &[Option<Slot>; SLOTS_PER_UNIT], incoming: Slot) -> Option<usize> {
    if incoming.style == Style::SpellCrit {
        let previous = slots
            .iter()
            .position(|slot| slot.is_some_and(|slot| slot.style == Style::SpellCrit));
        if previous.is_some() {
            return previous;
        }
    }
    slots.iter().position(Option::is_none).or_else(|| {
        slots
            .iter()
            .rposition(|slot| slot.is_some_and(|slot| slot.amount < incoming.amount))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attacker {
    Player,
    PetMelee,
    PetSpell,
}

impl Attacker {
    pub(crate) fn from_event(
        event: &CombatLogEvent,
        player: u64,
        owner_of: impl Fn(u64) -> Option<u64>,
    ) -> Option<Self> {
        let source = event.source?;
        if source == player {
            return Some(Self::Player);
        }
        let owner = owner_of(source)?;
        if owner != player && owner_of(owner) != Some(player) {
            return None;
        }
        Some(if event.spell_id.is_some() {
            Self::PetSpell
        } else {
            Self::PetMelee
        })
    }

    fn world_damage_enabled(self, options: &CombatTextOptions) -> bool {
        let enabled = match self {
            Self::Player => true,
            Self::PetMelee => options.pet_melee,
            Self::PetSpell => options.pet_spell,
        };
        options.world_damage && enabled
    }

    fn color(self) -> [f32; 3] {
        match self {
            Self::Player => WHITE,
            Self::PetMelee => PET_MELEE_ORANGE,
            Self::PetSpell => PET_SPELL_YELLOW,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FloatText {
    pub text: String,
    pub color: [f32; 3],
    pub style: Style,
    pub slot_amount: u32,
}

pub(crate) fn text_for_with_options(
    event: &CombatLogEvent,
    attacker: Attacker,
    options: &CombatTextOptions,
) -> Option<FloatText> {
    if event.periodic && !options.periodic {
        return None;
    }
    match event.kind {
        CombatLogKind::Damage if attacker.world_damage_enabled(options) => {
            damage_text(event, attacker, options.group_amounts)
        }
        CombatLogKind::Miss(kind) if attacker.world_damage_enabled(options) => {
            Some(miss_text(kind, attacker))
        }
        CombatLogKind::Heal if options.world_healing && attacker == Attacker::Player => {
            heal_text(event, options.group_amounts)
        }
        _ => None,
    }
}

/// World publishers call 0x142252c10; Lua's BreakUpLargeNumbers shares its CVar.
fn format_amount(amount: i64, group_amounts: bool) -> String {
    if group_amounts {
        break_up_large_numbers(amount)
    } else {
        amount.to_string()
    }
}

fn damage_text(
    event: &CombatLogEvent,
    attacker: Attacker,
    group_amounts: bool,
) -> Option<FloatText> {
    let (text, style) = world_damage_outcome(event, group_amounts)?;
    Some(FloatText {
        text,
        color: attacker.color(),
        style,
        slot_amount: event.amount.max(0) as u32,
    })
}

/// World publisher 0x142143ec3–0x142143f73: the amount includes any shield absorb;
/// zero landed damage with a shield absorb uses COMBAT_TEXT_ABSORB_AMOUNT instead.
fn world_damage_outcome(event: &CombatLogEvent, group_amounts: bool) -> Option<(String, Style)> {
    let amount = i64::from(event.amount) + i64::from(event.absorbed);
    if event.amount <= 0 {
        if event.absorbed > 0 {
            let style = if event.crit {
                Style::AbsorbCrit
            } else {
                Style::Absorb
            };
            let amount = format_amount(amount, group_amounts);
            return Some((format!("Absorb ({amount})"), style));
        }
        let (kind, _) = single_reduction(event)?;
        return Some((miss_word(kind).into(), Style::Avoidance));
    }
    let amount = format_amount(amount, group_amounts);
    if event.blocked > 0 {
        return Some((format!("{amount} (Block)"), Style::Block));
    }
    let style = match (event.crit, event.spell_id.is_some()) {
        (true, true) => Style::SpellCrit,
        (true, false) => Style::MeleeCrit,
        (false, true) => Style::SpellDamage,
        (false, false) => Style::MeleeDamage,
    };
    Some((amount, style))
}

fn heal_text(event: &CombatLogEvent, group_amounts: bool) -> Option<FloatText> {
    let amount = u32::try_from(event.amount)
        .ok()
        .filter(|&amount| amount > 0)?;
    Some(FloatText {
        // Native heals pass the formatted amount straight to WorldText_Add (0x142144165).
        text: format_amount(i64::from(amount), group_amounts),
        color: HEAL_GREEN,
        style: if event.crit {
            Style::HealCrit
        } else {
            Style::Heal
        },
        slot_amount: amount,
    })
}

fn miss_text(kind: MissKind, attacker: Attacker) -> FloatText {
    FloatText {
        text: miss_word(kind).into(),
        color: attacker.color(),
        style: if kind == MissKind::Absorb {
            Style::Absorb
        } else {
            Style::Avoidance
        },
        slot_amount: 0,
    }
}

/// A Retail self notification has one mitigation amount and one kind. The order for
/// a wire event with simultaneous reductions is not known.
fn single_reduction(event: &CombatLogEvent) -> Option<(MissKind, i32)> {
    match (event.blocked, event.resisted, event.absorbed) {
        (amount, 0, 0) if amount > 0 => Some((MissKind::Block, amount)),
        (0, amount, 0) if amount > 0 => Some((MissKind::Resist, amount)),
        (0, 0, amount) if amount > 0 => Some((MissKind::Absorb, amount)),
        _ => None,
    }
}

fn miss_word(kind: MissKind) -> &'static str {
    match kind {
        MissKind::Miss => "Miss",
        MissKind::Dodge => "Dodge",
        MissKind::Parry => "Parry",
        MissKind::Block => "Block",
        MissKind::Resist => "Resist",
        MissKind::Immune => "Immune",
        MissKind::Evade => "Evade",
        MissKind::Absorb => "Absorb",
        MissKind::Deflect => "Deflect",
        MissKind::Reflect => "Reflect",
    }
}
