use super::*;

fn walk(time: f64) -> FootfallClock {
    FootfallClock {
        model: InstanceId::from_i64(1),
        sequence: 1,
        time,
        enabled: true,
        contacts: Arc::from([233, 733]), // HumanMale HD Walk 4, FDID 1011653
    }
}

#[test]
fn footfalls_follow_human_walk_markers_once_and_wrap() {
    assert_eq!(walk(232.0).steps_since(Some(&walk(0.0))), 0);
    assert_eq!(walk(233.0).steps_since(Some(&walk(232.0))), 1);
    assert_eq!(walk(233.0).steps_since(Some(&walk(233.0))), 0);
    assert_eq!(walk(766.0).steps_since(Some(&walk(732.0))), 1);
    assert_eq!(walk(233.0).steps_since(Some(&walk(900.0))), 1);
    assert_eq!(walk(5.0).steps_since(Some(&walk(700.0))), 1);
}

#[test]
fn footfalls_do_not_backfill_a_replacement_model_or_an_idle_clip() {
    let mut replaced = walk(734.0);
    replaced.model = InstanceId::from_i64(2);
    assert_eq!(replaced.steps_since(Some(&walk(100.0))), 0);
    replaced.enabled = false;
    assert_eq!(replaced.steps_since(Some(&walk(100.0))), 0);
    let idle = FootfallClock {
        enabled: false,
        ..walk(500.0)
    };
    assert_eq!(walk(266.0).steps_since(Some(&idle)), 1);
}
