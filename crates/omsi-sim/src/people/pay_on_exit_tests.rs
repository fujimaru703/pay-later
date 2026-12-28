//! The fare paid when getting off: past the desk to the place on the way in, by the desk on
//! the way out (`pay_on_exit`).

use super::no_ticket_tests::{money, pack, player_bus};
use super::ticket_hook_tests::{boarding, human_type};
use super::*;

struct Ride {
    h: PeopleSim,
    bus: Vec<BusNow>,
    ix: HashMap<BusId, usize>,
    stops: HashMap<BusId, BusAtStops>,
}

/// A buyer in the doorway of the player's bus, which has a cash desk.
fn ride(tag: &str, pay_on_exit: bool) -> Ride {
    let ty = human_type(tag);
    let bus = player_bus(tag);
    let mut h = PeopleSim::new(Path::new("/nonexistent"), 200);
    h.boarding = "auto".into();
    h.money = Some(money());
    h.tickets = Some(Arc::new(pack()));
    h.pay_on_exit = pay_on_exit;
    h.people = vec![boarding(&ty, 1, Task::WalkingToBus)];
    h.pax_mut(0).unwrap().seat = Some(0);
    let mut ride = Ride {
        h,
        bus: vec![bus],
        ix: [(BusId::Player, 0)].into_iter().collect(),
        stops: HashMap::new(),
    };
    ride.task(Task::InBusToPlace);
    ride
}

impl Ride {
    fn task(&mut self, t: Task) {
        let world = crate::world_data::WorldData::default();
        self.h.set_task(0, t, &self.bus, &self.ix, &world);
    }

    fn at_stop(&mut self) {
        let here = BusAtStops {
            next: Some(80),
            ..Default::default()
        };
        self.stops.insert(BusId::Player, here);
    }

    fn step(&mut self) -> bool {
        self.h
            .pay_getting_off(0, 0.1, &self.bus, &self.ix, &self.stops, None, &mut false)
    }

    fn pax(&mut self) -> &mut Pax {
        self.h.pax_mut(0).unwrap()
    }

    fn desk(&self) -> Option<usize> {
        self.bus[0].cabin.sale.and_then(|s| s.0)
    }
}

#[test]
fn off_the_fare_is_paid_getting_in_as_before() {
    let mut r = ride("exit-off", false);
    let desk = r.desk();
    assert!(!r.pax().fare_due);
    assert_eq!(r.pax().ticket, TICKET_BUY);
    assert_eq!(r.pax().pt_target, desk, "to the cash desk");
    r.task(Task::InBusToExit);
    assert!(!r.step(), "the way out is as it was");
}

#[test]
fn the_fare_is_kept_for_the_way_out_and_paid_once_the_bus_stands() {
    let mut r = ride("exit-on", true);
    let desk = r.desk();
    assert!(desk.is_some());
    assert!(r.pax().fare_due);
    assert_eq!(
        r.pax().ticket,
        TICKET_NONE,
        "nothing to do at the desk getting in"
    );
    assert_eq!(r.h.ticket_cash, 0.0);

    r.task(Task::InBusToExit);
    assert_eq!(r.pax().pt_target, desk, "by the desk on the way out");

    // still rolling in: nobody pays yet
    r.at_stop();
    r.bus[0].speed = 5.0;
    r.pax().st = 7;
    assert!(r.step());
    assert!(r.pax().short, "short of the desk");
    assert_eq!(r.pax().st, 7);

    r.bus[0].speed = 0.0;
    assert!(r.step());
    assert_eq!(r.pax().st, 9, "at the desk");
    let mut left = 20;
    while r.pax().fare_due && left > 0 {
        assert!(r.step(), "not out before the fare is paid");
        r.pax().timer = 0.0;
        left -= 1;
    }
    assert!(!r.pax().fare_due, "paid");
    assert!((r.h.ticket_cash - 2.7).abs() < 1e-6, "{}", r.h.ticket_cash);
    assert_eq!((r.h.tickets_sold, r.h.fares_no_ticket), (0, 1));
    assert_eq!(r.h.desk_busy, None, "the desk is free for the next one");
    assert_eq!(r.pax().task, Task::InBusToExit);
    assert_eq!(r.pax().st, 5, "on to the exit");
    assert_ne!(r.pax().pt_target, desk);
    assert!(!r.step(), "nothing left to pay");
}
