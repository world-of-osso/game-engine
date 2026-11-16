use shared::protocol::{SurvivalAmmoKind, SurvivalNoiseSource};

use super::*;

fn info(
    ability: SurvivalAbilityId,
    stamina: f32,
    cooldown_ms: u32,
    left_ms: u32,
) -> SurvivalAbilityInfo {
    SurvivalAbilityInfo {
        ability,
        stamina_cost: stamina,
        cast_ms: 0,
        cooldown_ms,
        cooldown_left_ms: left_ms,
        active: false,
    }
}

fn skills(abilities: Vec<SurvivalAbilityInfo>) -> SurvivalSkills {
    SurvivalSkills {
        skills: Vec::new(),
        abilities,
        known_recipes: Vec::new(),
    }
}

fn ready(stamina: f32) -> SurvivorReadiness {
    SurvivorReadiness {
        stamina: Some(stamina),
        stamina_locked: false,
        load: Some(SurvivalLoadState::Light),
    }
}

#[test]
fn the_bar_holds_the_servers_slots_and_local_changes() {
    use SurvivalAbilityId::*;
    let mut state = SurvivalCombatState::default();
    state.receive_bar(SurvivalActionBar {
        slots: vec![(0, Shove), (1, AimedShot), (5, Dodge)],
    });
    assert_eq!(state.slot(0), Some(Shove));
    assert_eq!(state.slot(2), None);
    assert_eq!(
        state.set(11, Some(Sprint)),
        SetSurvivalAction {
            slot: 11,
            ability: Some(Sprint),
        }
    );
    assert_eq!(state.slot(11), Some(Sprint));
    state.set(0, None);
    assert_eq!(state.slot(0), None);
    state.clear();
    assert_eq!(state.slot(1), None);
}

#[test]
fn shots_show_the_ammunition_count_and_grey_out_without_it() {
    use SurvivalAbilityId::*;
    let mut state = SurvivalCombatState::default();
    let aimed = info(AimedShot, 15.0, 0, 0);
    // No ranged weapon: no count, not usable.
    let button = state.button(AimedShot, Some(&aimed), ready(100.0));
    assert_eq!(
        (button.count.as_str(), button.usability),
        ("", Usability::Unusable)
    );
    state.receive_ammo(SurvivalAmmo {
        kind: Some(SurvivalAmmoKind::Arrow),
        count: 20,
    });
    let button = state.button(AimedShot, Some(&aimed), ready(100.0));
    assert_eq!(
        (button.count.as_str(), button.usability),
        ("20", Usability::Usable)
    );
    assert_eq!(button.icon_fdid, 135_130);
    assert_eq!(
        state.button(SteadyAim, Some(&aimed), ready(100.0)).count,
        "20"
    );
    // Other abilities show no count.
    assert_eq!(state.button(Shove, None, ready(100.0)).count, "");
    // An empty quiver: 0, greyed.
    state.receive_ammo(SurvivalAmmo {
        kind: Some(SurvivalAmmoKind::Arrow),
        count: 0,
    });
    let button = state.button(AimedShot, Some(&aimed), ready(100.0));
    assert_eq!(
        (button.count.as_str(), button.usability),
        ("0", Usability::Unusable)
    );
    state.receive_ammo(SurvivalAmmo {
        kind: Some(SurvivalAmmoKind::Bullet),
        count: 12_000,
    });
    assert_eq!(
        state.button(AimedShot, Some(&aimed), ready(100.0)).count,
        "*"
    );
}

#[test]
fn stamina_load_and_toggles_set_the_buttons_state() {
    use SurvivalAbilityId::*;
    let state = SurvivalCombatState::default();
    let shove = info(Shove, 12.0, 4000, 0);
    assert_eq!(
        state.button(Shove, Some(&shove), ready(12.0)).usability,
        Usability::Usable
    );
    assert_eq!(
        state.button(Shove, Some(&shove), ready(11.0)).usability,
        Usability::NotEnoughPower
    );
    let locked = SurvivorReadiness {
        stamina_locked: true,
        ..ready(50.0)
    };
    assert_eq!(
        state.button(Shove, Some(&shove), locked).usability,
        Usability::NotEnoughPower
    );
    let overloaded = SurvivorReadiness {
        load: Some(SurvivalLoadState::Overloaded),
        ..ready(100.0)
    };
    let dodge = info(Dodge, 15.0, 2000, 0);
    assert_eq!(
        state.button(Dodge, Some(&dodge), overloaded).usability,
        Usability::Unusable
    );
    assert_eq!(
        state.button(Shove, Some(&shove), overloaded).usability,
        Usability::Usable
    );
    let mut sprint = info(Sprint, 8.0, 0, 0);
    sprint.active = true;
    let button = state.button(Sprint, Some(&sprint), ready(5.0));
    assert!(button.checked);
    assert_eq!(
        button.usability,
        Usability::Usable,
        "a running sprint stays usable to stop"
    );
    assert_eq!(Usability::Unusable.vertex_color(), "0.4,0.4,0.4,1.0");
    assert_eq!(Usability::NotEnoughPower.vertex_color(), "0.5,0.5,1.0,1.0");
}

#[test]
fn cooldowns_run_from_the_snapshot() {
    use SurvivalAbilityId::*;
    let mut state = SurvivalCombatState::default();
    state.receive_skills(&skills(vec![
        info(Shove, 12.0, 4000, 3000),
        info(Dodge, 15.0, 2000, 0),
    ]));
    let shove = state.button(Shove, None, ready(100.0));
    assert_eq!(
        (shove.cooldown_remaining, shove.cooldown_duration),
        (3.0, 4.0)
    );
    assert_eq!(
        state.button(Dodge, None, ready(100.0)).cooldown_remaining,
        0.0
    );
    state.tick(1.25);
    assert_eq!(
        state.button(Shove, None, ready(100.0)).cooldown_remaining,
        1.75
    );
    state.tick(2.0);
    assert_eq!(
        state.button(Shove, None, ready(100.0)).cooldown_duration,
        0.0
    );
}

#[test]
fn ability_tooltips_name_cost_cooldown_effect_and_ammunition() {
    use SurvivalAbilityId::*;
    let mut state = SurvivalCombatState::default();
    state.receive_ammo(SurvivalAmmo {
        kind: Some(SurvivalAmmoKind::Arrow),
        count: 17,
    });
    let mut aimed = info(AimedShot, 15.0, 0, 0);
    aimed.cast_ms = 1500;
    let tooltip = state.ability_tooltip(AimedShot, Some(&aimed));
    assert_eq!(tooltip.content.title, "Aimed Shot");
    let lines: Vec<&str> = tooltip
        .content
        .lines
        .iter()
        .map(|line| line.left_text.as_str())
        .collect();
    assert_eq!(
        lines,
        [
            "15 Stamina, 1.5 sec cast",
            ability_description(AimedShot),
            "Arrows: 17"
        ]
    );
    state.receive_skills(&skills(vec![info(Shove, 12.0, 4000, 2500)]));
    let tooltip = state.ability_tooltip(Shove, None);
    assert_eq!(
        tooltip.content.lines[0].left_text,
        "Cooldown remaining: 3 sec"
    );
}

#[test]
fn refusals_read_as_the_ui_errors() {
    assert_eq!(
        combat_error_text(SurvivalCombatRefusal::OutOfAmmo),
        "Out of ammo"
    );
    assert_eq!(
        ability_refusal_text(
            SurvivalAbilityId::AimedShot,
            &SurvivalAbilityRefusal::MissingItems
        ),
        "Out of ammo"
    );
    assert_eq!(
        ability_refusal_text(
            SurvivalAbilityId::Barricade,
            &SurvivalAbilityRefusal::MissingItems
        ),
        "Missing items"
    );
    let mut state = SurvivalCombatState::default();
    assert_eq!(state.noise(), None);
    let noise = SurvivalNoise {
        radius: 60.0,
        source: SurvivalNoiseSource::Shot,
    };
    state.receive_noise(noise);
    assert_eq!(state.noise(), Some(noise));
}
