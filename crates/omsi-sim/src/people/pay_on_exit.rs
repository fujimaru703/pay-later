//! The fare is paid when getting off, as on most Japanese buses: whoever would buy a ticket
//! walks straight to their place, and on the way out goes by the cash desk once the bus
//! stands at the stop, pays there and leaves. Off by default (`PeopleSim::pay_on_exit`): in
//! OMSI the fare is paid on the way in.
//!
//! The price is the ticket's of the boarding (or what a plugin made of it, `ticket_hook`:
//! a fare by the distance), kept with the passenger until they pay.
//!
//! With `change_machine` the desk is a fare box: it takes the exact fare and gives no change,
//! so whoever lacks the coins changes a note at it first, which takes them a moment. Half
//! of them do it on the way, while the bus stands in the traffic (`money_trip`).

use super::*;

/// How many of the passengers have to change money first, how many of those do it on the
/// way, and how long it takes them (s).
const LACKS_COINS: f64 = 0.4;
const CHANGES_EARLY: f64 = 0.5;
pub(super) const CHANGING: f32 = 4.0;
/// Steps at the desk before those of `desk_sale` (`Pax::sub`, from 3): to the change
/// machine once it is free, and at it.
const TO_CHANGE: u8 = 1;
const AT_CHANGE: u8 = 2;

impl PeopleSim {
    /// The path point of the player's cash desk, for somebody at path point `from` of the
    /// bus: none in a section of its own without a desk.
    pub(super) fn fare_point(&self, bn: &BusNow, from: Option<usize>) -> Option<usize> {
        let desk = bn.cabin.sale.and_then(|s| s.0);
        bn.cabin
            .in_group(vec![desk], bn.cabin.group_at(from))
            .first()
            .copied()
            .flatten()
    }

    /// Whether passenger `i`, boarding `bn`, pays when getting off instead of now. A
    /// wheelchair user and a pram leave by the ramp's door, not by the desk: they pay
    /// getting in, as before.
    pub(super) fn pays_getting_off(&self, i: usize, bn: &BusNow) -> bool {
        self.pay_on_exit
            && bn.id == BusId::Player
            && !matches!(self.people[i].carry, Carry::Wheelchair | Carry::Pram)
            && self.pax(i).is_some_and(|p| p.ticket == TICKET_BUY)
            && bn.cabin.sale.is_some_and(|s| s.0.is_some())
    }

    /// Passenger `i` has stepped into the bus: the fare they pay getting off is kept, and
    /// nothing is left to do at the desk now. The ticket to see to on the way in.
    pub(super) fn keep_fare_for_the_exit(&mut self, i: usize, bn: &BusNow) -> u8 {
        let from = self.pax(i).and_then(|p| p.pt);
        let due = self.pays_getting_off(i, bn) && self.fare_point(bn, from).is_some();
        let lacks = due && self.change_machine && self.rand_f() < LACKS_COINS;
        let early = lacks && self.rand_f() < CHANGES_EARLY;
        let Some(p) = self.pax_mut(i) else {
            return TICKET_NONE;
        };
        p.fare_due = due;
        (p.lacks_coins, p.changes_early) = (lacks, early);
        (p.taps_out, p.last_tap) = (false, false);
        if due {
            p.ticket = TICKET_NONE;
        }
        p.ticket
    }

    /// Getting off with the fare still to pay: to the desk first, not to the exit (`door`
    /// stays the exit they asked for).
    pub(super) fn aim_at_the_desk(&mut self, i: usize, bn: &BusNow) {
        self.plan_to_tap_out(i, bn);
        let Some(p) = self.pax(i).filter(|p| p.fare_due) else {
            return;
        };
        let desk = self.fare_point(bn, p.pt);
        let p = self.pax_mut(i).unwrap();
        if desk.is_some() {
            p.pt_target = desk;
            p.short = true;
        } else if p.taps_out && p.pt_target.is_some() {
            // (a card is touched by the door then)
            p.short = true;
        } else {
            p.taps_out = false;
            // (no way to a desk from here: out without it, as somebody boarding there
            // goes to their place without it)
            p.fare_due = false;
        }
    }

    /// The way out of somebody who has not paid yet: true while it is not done, and
    /// `task_to_exit` waits.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pay_getting_off(
        &mut self,
        i: usize,
        dt: f32,
        world: &dyn World,
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
        at_stops: &HashMap<BusId, BusAtStops>,
        player_bus: Option<&PlayerBusView>,
        taken_ticket: &mut bool,
    ) -> bool {
        let Some(p) = (self.pax(i)).filter(|p| p.fare_due && p.task == Task::InBusToExit) else {
            return false;
        };
        let (st, door, upset) = (p.st, p.door, p.complaint == 3);
        let Some(bn) = p.inside.and_then(|b| bus_ix.get(&b)).map(|k| &buses[*k]) else {
            return false;
        };
        if st == 9 {
            if self.change_money(i) {
                return true;
            }
            self.desk_sale(i, dt, bn, player_bus, taken_ticket);
            if self.pax(i).is_some_and(|p| !p.fare_due) {
                // paid: from the desk to the nearest exit
                self.go_on_to_the_exit(i, buses, bus_ix, world);
            }
            return true;
        }
        self.aim_at_the_desk(i, bn);
        if self.pax(i).is_none_or(|p| !p.fare_due) {
            self.go_on_to_the_exit(i, buses, bus_ix, world);
            return true;
        }
        // Up to the desk while the bus still rolls in, but the money only once it stands at
        // the stop: before that they wait a step short of it.
        let stands = bn.speed.abs() < 1.0
            && (upset || at_stops.get(&bn.id).is_some_and(|r| r.next.is_some()));
        if bn.id == BusId::Player {
            self.stop_request = true;
        }
        if let (Some(d), Some((_, exits))) = (door, self.pax_req.get_mut(&bn.id)) {
            if let Some(r) = exits.get_mut(d) {
                *r = true;
            }
        }
        let money_point = bn.cabin.money_point;
        let pays_now = st == 7 && stands;
        let changes = pays_now && self.change_machine && self.pax(i).unwrap().lacks_coins;
        let waits = self.waits_at_the_box(i);
        if pays_now && !changes && (waits || self.pax(i).is_some_and(|p| p.taps_out)) {
            let at_desk = self
                .fare_point(bn, self.pax(i).and_then(|p| p.pt))
                .is_some();
            let at = (money_point.filter(|_| at_desk)).unwrap_or(self.device_or_hand(i, bn));
            if waits {
                let p = self.pax_mut(i).unwrap();
                (p.reach_at, p.short) = (at, false);
                return true;
            }
            self.hold_out(i, at);
            self.pax_mut(i).unwrap().last_tap = true;
            return true;
        }
        let p = self.pax_mut(i).unwrap();
        p.short = !stands;
        if pays_now {
            p.st = 9;
            p.smooth = true;
            p.ticket = TICKET_BUY;
            p.sub = if changes { TO_CHANGE } else { 3 };
            p.timer = 0.0;
            if let Some(m) = money_point {
                p.target = m.as_dvec3();
                p.target_bus = true;
                p.reach_at = m;
            }
        }
        true
    }

    /// Changing money before paying: true while passenger `i` is at it. The desk is theirs
    /// from then until they have paid.
    fn change_money(&mut self, i: usize) -> bool {
        let id = self.people[i].id;
        let Some((sub, timer)) = self.pax(i).map(|p| (p.sub, p.timer)) else {
            return false;
        };
        match sub {
            TO_CHANGE => {
                if self.desk_busy.is_some_and(|d| d != id) {
                    return true;
                }
                self.desk_busy = Some(id);
                let p = self.pax_mut(i).unwrap();
                (p.sub, p.timer, p.reach) = (AT_CHANGE, CHANGING, true);
                true
            }
            AT_CHANGE if timer > 0.0 => true,
            AT_CHANGE => {
                let hook = self.ticket_hook;
                let p = self.pax_mut(i).unwrap();
                (p.sub, p.timer, p.reach) = (3, 0.0, false);
                p.lacks_coins = false;
                if hook && p.plugin().wait {
                    // the money is right now: on to the box, where the driver is waited for
                    (p.sub, p.st, p.smooth) = (0, 7, false);
                    self.desk_busy = None;
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Nothing left to pay: from where they are to the nearest exit, as if they had only
    /// now got up.
    pub(super) fn go_on_to_the_exit(
        &mut self,
        i: usize,
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
        world: &dyn World,
    ) {
        // (`set_task` does nothing for the task they are on already)
        self.pax_mut(i).unwrap().task = Task::SittingInBus;
        self.set_task(i, Task::InBusToExit, buses, bus_ix, world);
    }
}
