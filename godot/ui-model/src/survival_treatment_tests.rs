use super::*;

const LINEN_BANDAGE: u32 = 1251;

fn treating(total_ms: u32, remaining_ms: u32) -> SurvivalTreating {
    SurvivalTreating {
        item_id: LINEN_BANDAGE,
        target: 7,
        total_ms,
        remaining_ms,
    }
}

fn name(item: u32) -> String {
    assert_eq!(item, LINEN_BANDAGE);
    "Linen Bandage".into()
}

#[test]
fn a_treatment_is_a_cast_named_for_its_item() {
    let mut cast = TreatmentCast::default();
    cast.receive(Some(&treating(1_900, 1_400)), name);
    let shown = cast.cast().expect("a cast");
    assert_eq!(shown.spell_name, "Linen Bandage");
    assert_eq!(TreatmentCast::item_of(shown.spell_id), Some(LINEN_BANDAGE));
    assert_eq!(
        TreatmentCast::item_of(LINEN_BANDAGE),
        None,
        "a Retail spell ID"
    );
    assert_eq!(shown.target, 7);
    assert_eq!((shown.duration, shown.elapsed), (1.9, 0.5));

    cast.advance(0.25);
    assert_eq!(cast.cast().unwrap().elapsed, 0.75);
    // A later update of the same treatment keeps the bar and takes the server's time.
    cast.receive(Some(&treating(1_900, 900)), |_| unreachable!("same cast"));
    assert_eq!(cast.cast().unwrap().elapsed, 1.0);
    cast.advance(5.0);
    assert_eq!(cast.cast().unwrap().elapsed, 1.9, "held at its end");
}

#[test]
fn an_ended_treatment_finishes_and_a_stopped_one_is_interrupted() {
    let mut cast = TreatmentCast::default();
    cast.receive(Some(&treating(1_900, 1_900)), name);
    let id = cast.cast().unwrap().spell_id;
    cast.advance(1.8);
    cast.receive(None, name);
    assert_eq!(cast.take_ended(), vec![(id, false)]);
    assert_eq!(cast.cast(), None);

    cast.receive(Some(&treating(4_600, 4_600)), name);
    cast.advance(1.0);
    cast.receive(None, name);
    assert_eq!(cast.take_ended(), vec![(id, true)]);
    assert_eq!(cast.take_ended(), vec![]);
    cast.receive(None, name);
    assert_eq!(cast.take_ended(), vec![], "nothing ran");
}
