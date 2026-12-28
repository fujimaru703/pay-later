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
        let world = crate::world_data::WorldData::default();
        self.h.pay_getting_off(
            0,
            0.1,
            &world,
            &self.bus,
            &self.ix,
            &self.stops,
            None,
            &mut false,
        )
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

#[test]
fn money_is_changed_first_and_the_fare_box_takes_the_exact_fare() {
    let mut r = ride("exit-change", true);
    // (no driver's part in it, whoever sells the tickets)
    r.h.boarding = "pay".into();
    r.h.exact_fare = false;
    r.h.change_machine = true;
    r.task(Task::InBusToExit);
    r.at_stop();
    r.pax().st = 7;
    assert!(r.step());
    assert_eq!(r.pax().st, 9);
    // one of those without the coins
    (r.pax().sub, r.pax().timer) = (1, 0.0);
    r.h.desk_busy = Some(99);
    assert!(r.step());
    assert_eq!(r.pax().sub, 1, "somebody else is at it");
    r.h.desk_busy = None;
    assert!(r.step());
    assert_eq!(r.h.desk_busy, Some(1), "theirs until they have paid");
    assert!(r.step());
    assert_eq!((r.pax().sub, r.pax().reach), (2, true), "still changing");
    assert_eq!(r.h.ticket_cash, 0.0);
    let mut left = 20;
    while r.pax().fare_due && left > 0 {
        r.pax().timer = 0.0;
        assert!(r.step(), "not out before the fare is paid");
        left -= 1;
    }
    assert!(!r.pax().fare_due, "paid, and nobody waited for change");
    assert!((r.h.ticket_cash - 2.7).abs() < 1e-6, "{}", r.h.ticket_cash);
    assert_eq!(r.h.desk_busy, None);
    assert_eq!((r.pax().task, r.pax().st), (Task::InBusToExit, 5));
}

#[test]
fn a_card_is_touched_stepping_in_and_again_at_the_fare_box() {
    use super::fare_gesture::Reach;
    let mut r = ride("exit-card", true);
    // a pass, as a plugin makes a card holder one before they step in
    r.pax().task = Task::WalkingToBus;
    r.pax().inside = None;
    r.pax().fare_due = false;
    let card = TicketChange {
        kind: Some(TICKET_NONE),
        reach: Some(Reach {
            boarding: true,
            getting_off: true,
        }),
        ..Default::default()
    };
    // (`ride` boarded them with their ticket kept for the exit)
    r.pax().ticket = TICKET_BUY;
    assert_eq!(r.h.set_ticket(1, &card, "ic"), Ok(()));
    r.task(Task::InBusToPlace);
    let world = crate::world_data::WorldData::default();
    let gesture = |r: &mut Ride, dt: f32| r.h.fare_gesture(0, dt, &world, &r.bus, &r.ix);
    // (stepped in: not while they are still on the pavement)
    let on_it = r.bus[0].cabin.graph.points[0].as_dvec3();
    r.pax().pt = Some(0);
    r.pax().pos = on_it - DVec3::X;
    assert!(!gesture(&mut r, 0.1), "outside");
    r.pax().pos = on_it;
    assert!(gesture(&mut r, 0.1));
    assert_eq!((r.pax().st, r.pax().reach), (9, true), "at the reader");
    assert!(gesture(&mut r, 5.0), "done");
    assert_eq!((r.pax().st, r.pax().reach), (5, false), "on to their place");
    assert!(!gesture(&mut r, 0.1), "once");

    let desk = r.desk();
    r.task(Task::InBusToExit);
    assert_eq!(r.pax().pt_target, desk, "by the fare box");
    r.at_stop();
    r.pax().st = 7;
    assert!(r.step());
    assert_eq!((r.pax().st, r.pax().reach), (9, true));
    assert!(gesture(&mut r, 5.0));
    assert!(!r.pax().fare_due && !r.pax().reach);
    assert_eq!((r.pax().task, r.pax().st), (Task::InBusToExit, 5));
    assert_ne!(r.pax().pt_target, desk, "to the exit");
    assert!(!r.step());
    assert_eq!(r.h.ticket_cash, 0.0, "no money moved");
}

#[test]
fn a_plugin_has_them_wait_at_the_fare_box_for_the_driver() {
    let mut r = ride("exit-wait", true);
    r.h.ticket_hook = true;
    r.h.money = None;
    let ask = |r: &mut Ride, c: TicketChange| r.h.set_ticket(1, &c, "box");
    let wait = |on: bool| TicketChange {
        wait: Some(on),
        ..Default::default()
    };
    let now = TicketChange {
        reach_now: true,
        ..Default::default()
    };
    assert_eq!(ask(&mut r, wait(true)), Ok(()));
    assert!(ask(&mut r, now.clone()).is_err(), "not there yet");
    r.task(Task::InBusToExit);
    r.at_stop();
    r.pax().st = 7;
    for _ in 0..3 {
        assert!(r.step());
    }
    assert!(r.h.waits_at_the_box(0));
    assert_eq!(r.pax().st, 7);
    assert_eq!(ask(&mut r, now), Ok(()));
    assert_eq!((r.pax().st, r.pax().reach), (9, true));
    let world = crate::world_data::WorldData::default();
    assert!(r.h.fare_gesture(0, 5.0, &world, &r.bus, &r.ix));
    assert!(r.h.waits_at_the_box(0), "still there");
    let p = r.pax();
    assert_eq!(p.target, p.pos, "on the floor, not up on the box");
    let fare = TicketChange {
        price: Some(1.9),
        wait: Some(false),
        ..Default::default()
    };
    assert_eq!(ask(&mut r, fare), Ok(()), "the fare the driver entered");
    let mut left = 20;
    while r.pax().fare_due && left > 0 {
        assert!(r.step());
        r.pax().timer = 0.0;
        left -= 1;
    }
    assert!((r.h.ticket_cash - 1.9).abs() < 1e-6, "{}", r.h.ticket_cash);
}
