//! Survival conditions (game-server `docs/specs/survival-mode.md` section 7, 19): what the
//! survivor's `SurvivalHealth` shows on the HUD — each injury, the wound infection, an
//! ordinary illness and the zombie infection as an aura-style button (the Retail
//! `AuraButtonTemplate` of the DebuffFrame: icon, debuff border, stack count, duration),
//! with the stage as the count and the time left as the duration, in real time. The frame
//! is `game-engine-ui-survival`.

use shared::protocol::{
    SurvivalHealth, SurvivalIllnessCause, SurvivalInjury, SurvivalInjuryKind, SurvivalTriage,
    SurvivalZombieInfection,
};

use crate::aura_display_data::{DebuffType, seconds_to_time_abbrev};
use crate::buff_frame_component::{BUFF_DURATION_WARNING_TIME, BuffIconState};

/// Icons of Retail spells with the same meaning (SpellMisc `SpellIconFileDataID`, listfile
/// names): Rend `ability_gouge`, Sprained Ankle `inv_misc_bone_01`, Broken Bone
/// `inv_misc_bone_10`, Deep Wounds `ability_backstab`, Burn `spell_fire_incinerate`,
/// Infected Wound `spell_nature_nullifydisease`, Food Poisoning
/// `ability_creature_disease_01`, Bitten `inv_misc_monsterfang_02`, You're a Zombie!
/// `spell_shadow_nightofthedead`.
pub const BLEEDING_ICON: u32 = 132_155;
pub const SPRAIN_ICON: u32 = 133_718;
pub const FRACTURE_ICON: u32 = 133_727;
pub const DEEP_WOUND_ICON: u32 = 132_090;
pub const BURN_ICON: u32 = 135_818;
pub const WOUND_INFECTION_ICON: u32 = 136_066;
pub const ILLNESS_ICON: u32 = 132_098;
pub const BITTEN_ICON: u32 = 237_395;
pub const ZOMBIE_INFECTION_ICON: u32 = 136_179;

/// At most: two bleeding entries (open, dressed), four other injuries, the wound
/// infection, an illness and the zombie infection.
pub const MAX_CONDITIONS: usize = 9;

/// One condition as the HUD shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct SurvivalConditionIcon {
    pub icon: BuffIconState,
    pub tooltip_title: String,
    pub tooltip_text: String,
}

/// The survivor's conditions, most urgent first: zombie infection, wound infection,
/// injuries, illness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurvivalConditions {
    pub icons: Vec<SurvivalConditionIcon>,
}

/// Game minutes as real seconds.
fn real_secs(game_minutes: u32, game_minute_secs: f32) -> f32 {
    game_minutes as f32 * game_minute_secs
}

/// Infections and the illness are `Disease` debuffs, injuries untyped (`None`). DebuffFrame
/// shows dispel types by default (edit-mode `ShowDispelType` 1,
/// Mainline/EditModePresetLayouts.lua:441; BuffFrame.lua:1075), so a Disease button wears
/// `ui-debuff-border-disease-icon` (AuraUtil.lua:7, 20-23): the border with the orange
/// skull badge at its top right; an untyped one `ui-debuff-border-default-noicon`.
fn icon(
    fdid: u32,
    dispel: DebuffType,
    stacks: u32,
    left_secs: Option<f32>,
    title: String,
    lines: Vec<String>,
) -> SurvivalConditionIcon {
    SurvivalConditionIcon {
        icon: BuffIconState {
            icon_fdid: fdid,
            timer_text: left_secs.map_or_else(String::new, seconds_to_time_abbrev),
            timer_warning: left_secs.is_some_and(|secs| secs < BUFF_DURATION_WARNING_TIME),
            stacks,
            dispel: Some(dispel),
            symbol: "",
        },
        tooltip_title: title,
        tooltip_text: lines.join("\n"),
    }
}

fn time_line(label: &str, secs: f32) -> String {
    format!("{label} {}", seconds_to_time_abbrev(secs))
}

fn zombie_infection(
    infection: &SurvivalZombieInfection,
    minute_secs: f32,
) -> SurvivalConditionIcon {
    let stage_left = real_secs(infection.stage_ends_in_game_minutes, minute_secs);
    let death = real_secs(infection.death_in_game_minutes, minute_secs);
    let (fdid, title, effect, cure) = match infection.stage {
        1 => (
            BITTEN_ICON,
            "Bitten",
            "A zombie bit you. The infection spreads unless you cure it.",
            "An antidote cures it now.",
        ),
        2 => (
            ZOMBIE_INFECTION_ICON,
            "Zombie Infection",
            "Fever. Your maximum stamina is lowered.",
            "An antidote and a long rest in bed cure it.",
        ),
        _ => (
            ZOMBIE_INFECTION_ICON,
            "Zombie Infection",
            "You are turning. Your maximum stamina is halved and you lose health.",
            "Only a purified antidote can cure it now.",
        ),
    };
    let mut lines = vec![
        format!("Stage {} of 3", infection.stage),
        effect.to_string(),
    ];
    if let Some(rest) = infection.antidote_rest {
        let left = real_secs(
            rest.needed_game_minutes
                .saturating_sub(rest.rested_game_minutes),
            minute_secs,
        );
        lines.push(time_line("Antidote taken. Rest in bed:", left));
    } else {
        lines.push(cure.to_string());
    }
    if infection.stage < 3 {
        lines.push(time_line(
            &format!("Stage {} in", infection.stage + 1),
            stage_left,
        ));
    }
    lines.push(time_line("Death in", death));
    icon(
        fdid,
        DebuffType::Disease,
        u32::from(infection.stage),
        Some(stage_left),
        title.into(),
        lines,
    )
}

fn injury(injury: &SurvivalInjury, minute_secs: f32) -> SurvivalConditionIcon {
    use SurvivalInjuryKind::*;
    let heals = injury
        .heals_in_game_minutes
        .map(|minutes| real_secs(minutes, minute_secs));
    let (fdid, title, effect, treatment) = match (injury.kind, injury.treated) {
        (Bleeding, false) => (
            BLEEDING_ICON,
            "Bleeding",
            "You lose health until the wound is bandaged.",
            "A bandage stops it.",
        ),
        (Bleeding, true) => (
            BLEEDING_ICON,
            "Dirty Dressing",
            "The bleeding stopped, but the dirty bandage can infect the wound.",
            "Disinfect it.",
        ),
        (Sprain, false) => (
            SPRAIN_ICON,
            "Sprain",
            "You move slower.",
            "A splint and rest end it sooner.",
        ),
        (Sprain, true) => (
            SPRAIN_ICON,
            "Splinted Sprain",
            "You move slower.",
            "Rest to end it.",
        ),
        (Fracture, false) => (
            FRACTURE_ICON,
            "Fracture",
            "You move much slower and cannot sprint or use two-handed weapons.",
            "It heals only once splinted.",
        ),
        (Fracture, true) => (
            FRACTURE_ICON,
            "Splinted Fracture",
            "You move much slower and cannot sprint or use two-handed weapons.",
            "It is healing.",
        ),
        (DeepWound, _) => (
            DEEP_WOUND_ICON,
            "Deep Wound",
            "You lose health until the wound is stitched.",
            "A suture kit closes it.",
        ),
        (Burn, false) => (
            BURN_ICON,
            "Burn",
            "Your maximum stamina is lowered.",
            "It heals only once salved.",
        ),
        (Burn, true) => (
            BURN_ICON,
            "Salved Burn",
            "Your maximum stamina is lowered.",
            "It is healing.",
        ),
    };
    let mut lines = vec![effect.to_string(), treatment.to_string()];
    if injury.infection_risk && !injury.dirty {
        lines.push("Left untreated, it can become infected.".into());
    }
    if let Some(secs) = heals {
        lines.push(time_line("Heals in", secs));
    }
    let stacks = if injury.kind == Bleeding {
        u32::from(injury.stacks)
    } else {
        0
    };
    icon(fdid, DebuffType::None, stacks, heals, title.into(), lines)
}

fn illness_cause(cause: SurvivalIllnessCause) -> &'static str {
    match cause {
        SurvivalIllnessCause::SpoiledFood => "Spoiled food made you ill.",
        SurvivalIllnessCause::UncleanFood => "Unclean food made you ill.",
        SurvivalIllnessCause::UnboiledWater => "Unboiled water made you ill.",
        SurvivalIllnessCause::Hypothermia => "The cold made you ill.",
    }
}

impl SurvivalConditions {
    pub fn from_health(health: &SurvivalHealth) -> Self {
        let state = &health.state;
        let minute_secs = health.game_minute_secs;
        let mut icons = Vec::new();
        if let Some(infection) = &state.zombie_infection {
            icons.push(zombie_infection(infection, minute_secs));
        }
        if let Some(infection) = &state.wound_infection {
            let next = infection
                .next_stage_in_game_minutes
                .map(|minutes| real_secs(minutes, minute_secs));
            let mut lines = vec![
                format!("Stage {} of 2", infection.stage),
                "Fever. You lose health.".to_string(),
                if infection.stage == 1 {
                    "Disinfectant or antibiotics cure it.".to_string()
                } else {
                    "Only antibiotics cure it now.".to_string()
                },
            ];
            if let Some(secs) = next {
                lines.push(time_line("Stage 2 in", secs));
            }
            icons.push(icon(
                WOUND_INFECTION_ICON,
                DebuffType::Disease,
                u32::from(infection.stage),
                next,
                "Wound Infection".into(),
                lines,
            ));
        }
        icons.extend(state.injuries.iter().map(|it| injury(it, minute_secs)));
        if let Some(illness) = &state.illness {
            let left = real_secs(illness.remaining_game_minutes, minute_secs);
            let mut lines = vec![
                illness_cause(illness.cause).to_string(),
                "Nausea: food fills you half as much. Your stamina recovers slower.".to_string(),
            ];
            let helping: Vec<&str> = [
                (illness.resting, "rest"),
                (illness.warm, "warmth"),
                (illness.medicated, "medicine"),
            ]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect();
            if helping.is_empty() {
                lines.push("Rest, warmth and medicine each speed recovery.".into());
            } else {
                lines.push(format!("Recovering faster: {}.", helping.join(", ")));
            }
            lines.push(time_line("Passes in", left));
            icons.push(icon(
                ILLNESS_ICON,
                DebuffType::Disease,
                0,
                Some(left),
                "Illness".into(),
                lines,
            ));
        }
        icons.truncate(MAX_CONDITIONS);
        Self { icons }
    }

    /// The icons' textures to copy from local CASC before drawing.
    pub fn texture_fdids(&self) -> Vec<u32> {
        crate::buff_frame_component::buff_frame_texture_fdids(
            &crate::buff_frame_component::BuffFrameState {
                buffs: Vec::new(),
                debuffs: self.icons.iter().map(|it| it.icon.clone()).collect(),
            },
        )
    }
}

/// A Medic's triage (spec 4 "Triage") as a system chat line: each condition with its count
/// and time left, most urgent first.
pub fn triage_line(triage: &SurvivalTriage, game_minute_secs: f32) -> String {
    let conditions = SurvivalConditions::from_health(&SurvivalHealth {
        state: triage.state.clone(),
        game_minute_secs,
        ..SurvivalHealth::default()
    });
    if conditions.icons.is_empty() {
        return format!("Triage: {} has no injuries.", triage.name);
    }
    let parts: Vec<String> = conditions
        .icons
        .iter()
        .map(|condition| {
            let mut part = condition.tooltip_title.clone();
            if condition.icon.stacks > 1 {
                part.push_str(&format!(" ({})", condition.icon.stacks));
            }
            if !condition.icon.timer_text.is_empty() {
                part.push_str(&format!(", {}", condition.icon.timer_text));
            }
            part
        })
        .collect();
    format!("Triage: {}: {}.", triage.name, parts.join("; "))
}

#[cfg(test)]
#[path = "survival_conditions_tests.rs"]
mod tests;
