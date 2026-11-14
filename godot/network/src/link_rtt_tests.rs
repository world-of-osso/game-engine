use super::*;

#[test]
fn link_rtt_is_unavailable_until_lightyear_reports_a_nonzero_measurement() {
    let mut world = World::new();
    let entity = world.spawn(network::Link::default()).id();

    assert_eq!(read_link_rtt(&mut world), None);

    world.get_mut::<network::Link>(entity).unwrap().stats.rtt = Duration::from_millis(23);
    assert_eq!(read_link_rtt(&mut world), Some(Duration::from_millis(23)));
}
