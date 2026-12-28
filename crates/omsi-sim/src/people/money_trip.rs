//! Changing money on the way: a rider who lacks the coins for the fare box gets up while
//! the bus stands in the traffic, changes a note at it and goes back to their seat, so
//! that they pay at once when getting off. Whoever does not do so changes it on the way out
//! (`pay_on_exit`). Only with `PeopleSim::change_machine`.

use super::*;

/// The bus has stood this long (s), at no stop and with its doors shut.
const STOOD: f64 = 3.0;
/// Slower than this it stands; faster, it is under way again (m/s).
const STANDS: f64 = 0.1;
const UNDER_WAY: f64 = 1.0;
/// With the bus under way, only somebody this near (m) still goes on to the box.
const NEARLY_THERE: f64 = 1.5;

/// How far a rider is with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MoneyTrip {
    #[default]
    No,
    /// On the way to the fare box, or waiting for it.
    Going,
    /// Their note is in the machine.
    Changing,
}

impl PeopleSim {
    /// Rider `i` on their way to change money, or setting out now: true while nothing else
    /// is to be done with them.
    pub(super) fn money_trip(
        &mut self,
        i: usize,
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
        at_stops: &HashMap<BusId, BusAtStops>,
        world: &dyn World,
    ) -> bool {
        if !self.change_machine {
            return false;
        }
        if self.pax(i).is_none_or(|p| p.inside != Some(BusId::Player)) {
            return false;
        }
        let Some(bn) = bus_ix.get(&BusId::Player).map(|k| &buses[*k]) else {
            return false;
        };
        let speed = bn.speed.abs();
        if speed > STANDS {
            self.moved_at = self.time;
        }
        let p = self.pax(i).unwrap();
        let (Some(seat), Some(to)) = (p.seat, bn.cabin.change_point.or(bn.cabin.money_point))
        else {
            return false;
        };
        let id = self.people[i].id;
        match p.money_trip {
            MoneyTrip::No => {
                let sets_out = p.changes_early
                    && p.lacks_coins
                    && p.fare_due
                    && p.task == Task::SittingInBus
                    && p.st == 0
                    && !p.access_hold
                    && p.asked_for.is_none()
                    && self.time - self.moved_at > STOOD
                    && at_stops.get(&bn.id).is_none_or(|r| r.next.is_none())
                    && !bn.entry_open.iter().chain(&bn.exit_open).any(|open| *open);
                sets_out && self.set_out_for_change(i, seat, bn)
            }
            MoneyTrip::Going => {
                let arrived = p.st == 7;
                let far = (p.pos.truncate() - to.as_dvec3().truncate()).length() > NEARLY_THERE;
                if speed > UNDER_WAY && far {
                    // (not walking up the bus as it drives: another time)
                    self.back_to_the_seat(i, seat, bn);
                } else if arrived && self.desk_busy.is_none_or(|d| d == id) {
                    self.desk_busy = Some(id);
                    self.hold_out(i, to);
                    let p = self.pax_mut(i).unwrap();
                    p.held_out = super::pay_on_exit::CHANGING;
                    p.money_trip = MoneyTrip::Changing;
                }
                true
            }
            // (`fare_gesture` has counted the time down)
            MoneyTrip::Changing => {
                self.desk_busy = None;
                let p = self.pax_mut(i).unwrap();
                p.lacks_coins = false;
                let stop = at_stops.get(&bn.id).filter(|_| speed < UNDER_WAY);
                let next = (bn.next_stop.as_ref())
                    .or(stop.and_then(|r| r.request_next.as_ref()))
                    .filter(|s| stop.is_some_and(|r| r.next == Some(s.id)));
                if next.is_some_and(|s| p.dest.as_ref().is_some_and(|d| s.is_named(d))) {
                    // the bus has come to their stop meanwhile
                    p.money_trip = MoneyTrip::No;
                    self.go_on_to_the_exit(i, buses, bus_ix, world);
                } else {
                    self.back_to_the_seat(i, seat, bn);
                }
                true
            }
        }
    }

    /// Up from `seat`, which stays theirs, and to the fare box; one of them at a time.
    fn set_out_for_change(&mut self, i: usize, seat: usize, bn: &BusNow) -> bool {
        let walks = |x: &Person| match &x.state {
            State::Pax(x) => x.inside == Some(bn.id) && x.task == Task::InBusToPlace,
            _ => false,
        };
        if self.desk_busy.is_some() || self.people.iter().any(walks) {
            return false;
        }
        self.move_to_place(i, seat, bn);
        let desk = self.fare_point(bn, self.pax(i).and_then(|p| p.pt));
        let p = self.pax_mut(i).unwrap();
        if desk.is_none() {
            // (none in their part of the bus: `move_to_place` has them sit down again)
            p.changes_early = false;
            return true;
        }
        p.pt_target = desk;
        p.short = false;
        p.money_trip = MoneyTrip::Going;
        true
    }

    fn back_to_the_seat(&mut self, i: usize, seat: usize, bn: &BusNow) {
        self.pax_mut(i).unwrap().money_trip = MoneyTrip::No;
        self.move_to_place(i, seat, bn);
    }
}
