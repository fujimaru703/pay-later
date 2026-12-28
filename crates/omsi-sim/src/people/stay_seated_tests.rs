//! Riders who ask for the stop from their seats and get up once the bus stands
//! (`stay_seated`).

use super::ticket_hook_tests::{boarding, human_type, player_bus};
use super::*;

#[test]
fn the_stop_is_asked_for_from_the_seat_and_they_get_up_once_the_bus_stands() {
    let mut h = PeopleSim::new(Path::new("/nonexistent"), 200);
    h.people = vec![boarding(&human_type("seated"), 1, Task::SittingInBus)];
    let p = h.pax_mut(0).unwrap();
    p.inside = Some(BusId::Player);
    p.stop_request_random = 1.0;
    let mut bus = player_bus("seated");
    bus.speed = 12.0;
    bus.next_stop = Some(RequestStop {
        id: 5,
        name: "Nový Bor".into(),
        alias: String::new(),
        pos: bus.pos + DVec3::Y * 300.0,
    });
    let ix: HashMap<BusId, usize> = [(BusId::Player, 0)].into_iter().collect();
    let mut stops: HashMap<BusId, BusAtStops> = HashMap::new();
    let sits = |h: &mut PeopleSim, bus: &BusNow, stops: &HashMap<BusId, BusAtStops>| {
        h.sits_until_it_stands(0, std::slice::from_ref(bus), &ix, stops)
    };
    assert!(!sits(&mut h, &bus, &stops), "off: as before");
    assert!(!h.stop_request);

    h.stay_seated = true;
    assert!(sits(&mut h, &bus, &stops));
    assert!(std::mem::take(&mut h.stop_request), "the button pressed");
    assert!(sits(&mut h, &bus, &stops));
    assert!(!h.stop_request, "once");
    // at a red light before the stop
    bus.speed = 0.0;
    assert!(sits(&mut h, &bus, &stops), "not their stop yet");
    // rolling in, then standing at it
    let here = BusAtStops {
        next: Some(5),
        ..Default::default()
    };
    stops.insert(BusId::Player, here);
    bus.speed = 2.0;
    assert!(sits(&mut h, &bus, &stops));
    bus.speed = 0.0;
    assert!(!sits(&mut h, &bus, &stops), "up they get");
    assert_eq!(h.pax(0).unwrap().task, Task::SittingInBus);
}
