//! The conditions row from real `SurvivalHealth` snapshots (5 real seconds per game
//! minute, spec "Conventions").

use shared::protocol::{
    SurvivalAntidoteRest, SurvivalHealth, SurvivalHealthState, SurvivalIllness,
    SurvivalIllnessCause, SurvivalInjury, SurvivalInjuryKind, SurvivalWoundInfection,
    SurvivalZombieInfection,
};

use super::*;

fn health(state: SurvivalHealthState) -> SurvivalHealth {
    SurvivalHealth {
        state,
        game_minute_secs: 5.0,
        ..SurvivalHealth::default()
    }
}

fn wound(kind: SurvivalInjuryKind, stacks: u8, treated: bool) -> SurvivalInjury {
    SurvivalInjury {
        kind,
        stacks,
        treated,
        dirty: false,
        infection_risk: false,
        heals_in_game_minutes: None,
    }
}

fn bitten(stage: u8, minutes: u32) -> SurvivalZombieInfection {
    let ends = match stage {
        1 => 24 * 60,
        2 => 60 * 60,
        _ => 72 * 60,
    };
    SurvivalZombieInfection {
        stage,
        game_minutes: minutes,
        stage_ends_in_game_minutes: ends - minutes,
        death_in_game_minutes: 72 * 60 - minutes,
        antidote_rest: None,
    }
}

/// A fresh bite shows at once as "Bitten" with the time to stage 2 (24 game hours = 2 real
/// hours) and the time to death in its tooltip.
#[test]
fn a_bite_shows_bitten_with_the_time_to_the_next_stage() {
    let shown = SurvivalConditions::from_health(&health(SurvivalHealthState {
        zombie_infection: Some(bitten(1, 0)),
        ..Default::default()
    }));
    let bite = &shown.icons[0];
    assert_eq!(bite.tooltip_title, "Bitten");
    assert_eq!(bite.icon.icon_fdid, BITTEN_ICON);
    assert_eq!(bite.icon.timer_text, "2 h");
    assert_eq!(bite.icon.stacks, 1, "stage 1: no count shown");
    assert_eq!(bite.icon.dispel, Some(DebuffType::Disease));
    assert_eq!(
        bite.tooltip_text,
        "Stage 1 of 3\nA zombie bit you. The infection spreads unless you cure it.\n\
         An antidote cures it now.\nStage 2 in 2 h\nDeath in 6 h"
    );
}

/// Stage 3 shows its count, the time to death as the duration and the purified cure; an
/// antidote course in stage 2 shows the bed rest left.
#[test]
fn later_stages_show_their_count_time_and_cure() {
    let late = SurvivalConditions::from_health(&health(SurvivalHealthState {
        zombie_infection: Some(bitten(3, 71 * 60 + 30)),
        ..Default::default()
    }));
    let infection = &late.icons[0];
    assert_eq!(infection.tooltip_title, "Zombie Infection");
    assert_eq!(infection.icon.icon_fdid, ZOMBIE_INFECTION_ICON);
    assert_eq!(infection.icon.stacks, 3);
    // 30 game minutes = 150 real seconds.
    assert_eq!(infection.icon.timer_text, "3 m");
    assert!(infection.tooltip_text.contains("Only a purified antidote"));
    assert!(infection.tooltip_text.ends_with("Death in 3 m"));
    assert!(!infection.tooltip_text.contains("Stage 4"));

    let mut resting = bitten(2, 30 * 60);
    resting.antidote_rest = Some(SurvivalAntidoteRest {
        rested_game_minutes: 120,
        needed_game_minutes: 480,
    });
    let course = SurvivalConditions::from_health(&health(SurvivalHealthState {
        zombie_infection: Some(resting),
        ..Default::default()
    }));
    assert!(
        course.icons[0]
            .tooltip_text
            .contains("Antidote taken. Rest in bed: 30 m"),
        "{}",
        course.icons[0].tooltip_text
    );
}

/// Injuries show as red-bordered debuffs: bleeding with its stacks and no duration, a
/// splinted fracture with the time it still needs, an infection risk in the tooltip.
#[test]
fn injuries_show_stacks_healing_time_and_risk() {
    let mut fracture = wound(SurvivalInjuryKind::Fracture, 1, true);
    fracture.heals_in_game_minutes = Some(95 * 60);
    let mut bleeding = wound(SurvivalInjuryKind::Bleeding, 2, false);
    bleeding.infection_risk = true;
    let shown = SurvivalConditions::from_health(&health(SurvivalHealthState {
        injuries: vec![bleeding, fracture],
        ..Default::default()
    }));
    let names: Vec<&str> = shown
        .icons
        .iter()
        .map(|icon| icon.tooltip_title.as_str())
        .collect();
    assert_eq!(names, ["Bleeding", "Splinted Fracture"]);
    let bleed = &shown.icons[0].icon;
    assert_eq!(
        (bleed.icon_fdid, bleed.stacks, bleed.timer_text.as_str()),
        (BLEEDING_ICON, 2, "")
    );
    assert_eq!(bleed.dispel, Some(DebuffType::None));
    assert!(shown.icons[0].tooltip_text.contains("can become infected"));
    // 95 game hours = 7.9 real hours.
    assert_eq!(shown.icons[1].icon.timer_text, "8 h");
    assert_eq!(shown.icons[1].icon.stacks, 0);
}

/// The wound infection and illness come with their stage, cure and recovery; the order is
/// zombie infection, wound infection, injuries, illness; the textures are the icons'.
#[test]
fn infections_and_illness_in_urgency_order() {
    let shown = SurvivalConditions::from_health(&health(SurvivalHealthState {
        injuries: vec![wound(SurvivalInjuryKind::DeepWound, 1, false)],
        wound_infection: Some(SurvivalWoundInfection {
            stage: 1,
            next_stage_in_game_minutes: Some(600),
        }),
        illness: Some(SurvivalIllness {
            cause: SurvivalIllnessCause::UnboiledWater,
            remaining_game_minutes: 1_440,
            resting: true,
            warm: false,
            medicated: true,
        }),
        zombie_infection: Some(bitten(2, 25 * 60)),
        fever_c: 1.5,
        health_per_game_hour: -181.0,
    }));
    let names: Vec<&str> = shown
        .icons
        .iter()
        .map(|icon| icon.tooltip_title.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Zombie Infection",
            "Wound Infection",
            "Deep Wound",
            "Illness"
        ]
    );
    let infection = &shown.icons[1];
    assert_eq!(infection.icon.timer_text, "50 m");
    assert!(
        infection
            .tooltip_text
            .contains("Disinfectant or antibiotics")
    );
    let illness = &shown.icons[3];
    assert_eq!(illness.icon.timer_text, "2 h");
    assert!(
        illness
            .tooltip_text
            .contains("Recovering faster: rest, medicine.")
    );
    assert_eq!(
        shown.texture_fdids(),
        vec![
            ZOMBIE_INFECTION_ICON,
            7_553_349,
            WOUND_INFECTION_ICON,
            7_553_349,
            DEEP_WOUND_ICON,
            7_553_349,
            ILLNESS_ICON,
            7_553_349,
        ]
    );
    assert!(
        SurvivalConditions::from_health(&SurvivalHealth::default())
            .icons
            .is_empty()
    );
}

/// A Medic's triage reads as one system line, most urgent first.
#[test]
fn triage_reads_as_one_line() {
    let triage = shared::protocol::SurvivalTriage {
        target: 7,
        name: "Moss".into(),
        state: SurvivalHealthState {
            injuries: vec![wound(SurvivalInjuryKind::Bleeding, 2, false)],
            zombie_infection: Some(bitten(2, 30 * 60)),
            ..Default::default()
        },
    };
    assert_eq!(
        triage_line(&triage, 5.0),
        "Triage: Moss: Zombie Infection (2), 3 h; Bleeding (2)."
    );
    let healthy = shared::protocol::SurvivalTriage {
        state: SurvivalHealthState::default(),
        ..triage
    };
    assert_eq!(triage_line(&healthy, 5.0), "Triage: Moss has no injuries.");
}
