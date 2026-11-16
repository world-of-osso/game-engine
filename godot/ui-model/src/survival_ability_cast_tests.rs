use shared::protocol::SurvivalAbilityRefusal;

use super::*;

fn result(ability: SurvivalAbilityId, outcome: SurvivalAbilityOutcome) -> SurvivalAbilityResult {
    SurvivalAbilityResult { ability, outcome }
}

fn started(ability: SurvivalAbilityId, cast_ms: u32) -> SurvivalAbilityResult {
    result(ability, SurvivalAbilityOutcome::Started { cast_ms })
}

#[test]
fn an_aim_is_a_cast_named_for_its_ability_until_it_is_done() {
    let mut cast = AbilityCast::default();
    cast.receive(&started(SurvivalAbilityId::AimedShot, 1_500));
    let shown = cast.cast().expect("a cast");
    assert_eq!(shown.spell_name, "Aimed Shot");
    assert_eq!(
        AbilityCast::ability_of(shown.spell_id),
        Some(SurvivalAbilityId::AimedShot)
    );
    assert_eq!(AbilityCast::ability_of(19_434), None, "a Retail spell ID");
    assert_eq!((shown.duration, shown.elapsed), (1.5, 0.0));

    cast.advance(1.0);
    assert_eq!(cast.cast().unwrap().elapsed, 1.0);
    cast.advance(5.0);
    assert_eq!(cast.cast().unwrap().elapsed, 1.5, "held at its end");
    let id = cast.cast().unwrap().spell_id;
    cast.receive(&result(
        SurvivalAbilityId::AimedShot,
        SurvivalAbilityOutcome::Done,
    ));
    assert_eq!(cast.cast(), None);
    assert_eq!(cast.take_ended(), vec![(id, false)]);
    assert!(cast.take_ended().is_empty(), "shown once");
}

#[test]
fn a_cancelled_aim_and_an_aim_refused_at_its_end_are_interrupted() {
    let mut cast = AbilityCast::default();
    cast.receive(&started(SurvivalAbilityId::SteadyAim, 750));
    let id = cast.cast().unwrap().spell_id;
    cast.receive(&result(
        SurvivalAbilityId::SteadyAim,
        SurvivalAbilityOutcome::Cancelled,
    ));
    assert_eq!(cast.take_ended(), vec![(id, true)]);

    cast.receive(&started(SurvivalAbilityId::SteadyAim, 750));
    cast.advance(0.7);
    cast.receive(&result(
        SurvivalAbilityId::SteadyAim,
        SurvivalAbilityOutcome::Refused(SurvivalAbilityRefusal::OutOfRange),
    ));
    assert_eq!(cast.cast(), None);
    assert_eq!(cast.take_ended(), vec![(id, true)]);
}

#[test]
fn another_press_during_an_aim_and_instant_abilities_leave_the_bar_alone() {
    let mut cast = AbilityCast::default();
    cast.receive(&started(SurvivalAbilityId::Bandage, 2_500));
    cast.advance(0.5);
    // The server answers a second press `Busy` long before the channel ends.
    cast.receive(&result(
        SurvivalAbilityId::Bandage,
        SurvivalAbilityOutcome::Refused(SurvivalAbilityRefusal::Busy),
    ));
    cast.receive(&result(
        SurvivalAbilityId::Shove,
        SurvivalAbilityOutcome::Refused(SurvivalAbilityRefusal::Busy),
    ));
    // An instant ability done meanwhile is not the channel's end.
    cast.receive(&result(
        SurvivalAbilityId::Dodge,
        SurvivalAbilityOutcome::Done,
    ));
    assert_eq!(
        cast.cast().map(|shown| shown.spell_name.as_str()),
        Some("Bandage")
    );
    assert!(cast.take_ended().is_empty());
}
