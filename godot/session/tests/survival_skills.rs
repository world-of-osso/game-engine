//! The survivor's skills snapshot (game-server docs/specs/survival-mode.md section 4): kept
//! while the survivor is in its world, dropped when another character enters the world or
//! the account logs in again.
use game_engine_session::{Session, SessionOptions};
use shared::protocol::{
    LoginResponse, SurvivalAbilityId, SurvivalAbilityInfo, SurvivalSkillId, SurvivalSkillProgress,
    SurvivalSkills,
};

fn skills(first_aid: u8) -> SurvivalSkills {
    SurvivalSkills {
        skills: vec![SurvivalSkillProgress {
            skill: SurvivalSkillId::FirstAid,
            level: first_aid,
            experience: 40,
            next_level: 800,
        }],
        abilities: vec![SurvivalAbilityInfo {
            ability: SurvivalAbilityId::Bandage,
            stamina_cost: 0.0,
            cast_ms: 1900,
            cooldown_ms: 0,
            cooldown_left_ms: 0,
            active: false,
        }],
        known_recipes: vec![],
    }
}

fn login() -> LoginResponse {
    LoginResponse {
        success: true,
        token: "token".into(),
        characters: Vec::new(),
        error: None,
    }
}

#[test]
fn the_latest_snapshot_is_kept_until_another_character_enters_the_world() {
    let mut session = Session::default();
    assert_eq!(session.game_modes.skills, None);
    session.receive_survival_skills(skills(3));
    session.receive_survival_skills(skills(4));
    assert_eq!(session.game_modes.skills, Some(skills(4)));
    session.begin_enter_world();
    assert_eq!(session.game_modes.skills, None);
}

#[test]
fn logging_in_again_drops_the_snapshot() {
    let mut session = Session::default();
    session.receive_survival_skills(skills(3));
    session.receive_login(login(), SessionOptions::default());
    assert_eq!(session.game_modes.skills, None);
}
