//! A hand held out for the fare without a sale: an IC card touched on its reader or a
//! numbered ticket taken from its machine in the doorway, and the card touched again at the
//! fare box on the way out. A plugin asks for it with the ticket (`TicketChange::reach`);
//! nobody does it on their own.

use super::*;

/// How long the hand is held out (s).
const HELD_OUT: f32 = 0.9;
/// A validator this near (m) is what the hand goes to; else it goes to where a reader
/// would be: this far to the right, ahead and up of the passenger (m).
const DEVICE_NEAR: f32 = 1.2;
const HAND: (f64, f64, f64) = (0.4, 0.35, 1.1);

/// When a passenger holds out their hand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Reach {
    /// Stepping in.
    pub boarding: bool,
    /// Getting off, at the fare box, or at the door of a bus without one.
    pub getting_off: bool,
}

impl PeopleSim {
    /// Passenger `i`'s hand held out, or about to be on the way in: true while they stand
    /// for it and do nothing else.
    pub(super) fn fare_gesture(
        &mut self,
        i: usize,
        dt: f32,
        world: &dyn World,
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
    ) -> bool {
        let Some(p) = self.pax(i) else { return false };
        let left = p.held_out;
        let steps_in = p.task == Task::InBusToPlace && p.st == 5 && p.plugin().reach.boarding;
        if left <= 0.0 && !steps_in {
            return false;
        }
        let Some(bn) = p.inside.and_then(|b| bus_ix.get(&b)).map(|k| &buses[*k]) else {
            return false;
        };
        if left <= 0.0 {
            // (up to the machine first: held out from the first step it did not reach it)
            if bn.id == BusId::Player && self.walks_up_to_the_device(i, bn) {
                return false;
            }
            self.forget_reach(i, true);
            // (nobody with a wheelchair, a pram or a rollator: they keep their hands on it)
            if bn.id != BusId::Player || self.people[i].carry.stands() {
                return false;
            }
            let at = self.device_or_hand(i, bn);
            self.hold_out(i, at);
            return true;
        }
        let p = self.pax_mut(i).unwrap();
        p.held_out -= dt;
        if p.held_out > 0.0 {
            return true;
        }
        (p.held_out, p.reach, p.smooth) = (0.0, false, false);
        p.short = false;
        if p.task != Task::InBusToExit {
            (p.st, p.pax_state) = (5, 1.0);
        } else if !p.last_tap {
            // (still waiting at the fare box)
            p.st = 7;
        } else {
            (p.st, p.pax_state) = (5, 1.0);
            (p.taps_out, p.fare_due, p.last_tap) = (false, false, false);
            self.go_on_to_the_exit(i, buses, bus_ix, world);
        }
        true
    }

    /// Getting up to get off `bn`: whoever is to touch their card goes by the fare box for
    /// it, as with a fare to pay.
    pub(super) fn plan_to_tap_out(&mut self, i: usize, bn: &BusNow) {
        let taps = (self.pax(i)).is_some_and(|p| p.plugin().reach.getting_off && !p.fare_due);
        if !taps {
            return;
        }
        self.forget_reach(i, false);
        if bn.id == BusId::Player && !self.people[i].carry.stands() {
            let p = self.pax_mut(i).unwrap();
            (p.taps_out, p.fare_due) = (true, true);
        }
    }

    /// The validator, card reader or ticket machine by `here` (bus frame).
    fn device_near(here: Vec3, bn: &BusNow) -> Option<Vec3> {
        (bn.cabin.nearest_stamper(here))
            .and_then(|k| bn.cabin.stampers.get(k))
            .map(|s| s.1)
            .filter(|at| (*at - here).truncate().length() < DEVICE_NEAR)
    }

    /// Whether the path point passenger `i` of `bn` walks to is nearer to the machine by the
    /// door than they are.
    fn walks_up_to_the_device(&self, i: usize, bn: &BusNow) -> bool {
        let p = self.pax(i).unwrap();
        let here = p.pos.as_vec3();
        let next = p.pt.and_then(|k| bn.cabin.graph.points.get(k));
        match (Self::device_near(here, bn), next) {
            (Some(at), Some(next)) => {
                (at - *next).truncate().length() + 0.05 < (at - here).truncate().length()
            }
            _ => false,
        }
    }

    /// Where passenger `i` of `bn` holds their hand out to (bus frame).
    pub(super) fn device_or_hand(&self, i: usize, bn: &BusNow) -> Vec3 {
        let p = self.pax(i).unwrap();
        let near = Self::device_near(p.pos.as_vec3(), bn);
        near.unwrap_or_else(|| {
            let (s, c) = p.yaw.sin_cos();
            let (right, ahead, up) = HAND;
            let at = DVec3::new(right * c + ahead * s, ahead * c - right * s, up);
            (p.pos + at).as_vec3()
        })
    }

    /// Passenger `i` stands and holds their hand out to `at` (bus frame).
    pub(super) fn hold_out(&mut self, i: usize, at: Vec3) {
        let p = self.pax_mut(i).unwrap();
        (p.held_out, p.reach, p.reach_at) = (HELD_OUT, true, at);
        (p.target, p.target_bus) = (at.as_dvec3(), true);
        (p.st, p.smooth) = (9, true);
        (p.pax_state, p.speed) = (0.0, 0.0);
    }

    /// Whether passenger `i` stands at the fare box on the way out and is to wait there for
    /// the driver (`TicketChange::wait`).
    pub fn waits_at_the_box(&self, i: usize) -> bool {
        self.ticket_hook
            && (self.pax(i)).is_some_and(|p| {
                p.fare_due && p.task == Task::InBusToExit && p.st == 7 && p.plugin().wait
            })
    }

    /// Somebody waiting at the fare box holds out their hand once more, and goes on waiting:
    /// a note into the changer, the card onto the reader. False when they are not there.
    pub(super) fn reach_at_the_box(&mut self, i: usize) -> bool {
        if !self.waits_at_the_box(i) {
            return false;
        }
        let p = self.pax_mut(i).unwrap();
        // (where they looked for it: `pay_getting_off` turns them to the box)
        let at = p.reach_at;
        self.hold_out(i, at);
        true
    }
}
