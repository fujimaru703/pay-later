//! The fare is paid when getting off, as on most Japanese buses: whoever would buy a ticket
//! walks straight to their place, and on the way out goes by the cash desk once the bus
//! stands at the stop, pays there and leaves. Off by default (`PeopleSim::pay_on_exit`): in
//! OMSI the fare is paid on the way in.
//!
//! The price is the ticket's of the boarding (or what a plugin made of it, `ticket_hook`:
//! a fare by the distance), kept with the passenger until they pay.

use super::*;

impl PeopleSim {
    /// The path point of the player's cash desk, for somebody at path point `from` of the
    /// bus: none in a section of its own without a desk.
    fn fare_point(&self, bn: &BusNow, from: Option<usize>) -> Option<usize> {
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
    /// nothing is left to do at the desk now.
    pub(super) fn keep_fare_for_the_exit(&mut self, i: usize, bn: &BusNow) {
        let from = self.pax(i).and_then(|p| p.pt);
        let due = self.pays_getting_off(i, bn) && self.fare_point(bn, from).is_some();
        let Some(p) = self.pax_mut(i) else { return };
        p.fare_due = due;
        if due {
            p.ticket = TICKET_NONE;
        }
    }

    /// Getting off with the fare still to pay: to the desk first, not to the exit (`door`
    /// stays the exit they asked for).
    pub(super) fn aim_at_the_desk(&mut self, i: usize, bn: &BusNow) {
        let Some(p) = self.pax(i).filter(|p| p.fare_due) else {
            return;
        };
        let desk = self.fare_point(bn, p.pt);
        let p = self.pax_mut(i).unwrap();
        if desk.is_some() {
            p.pt_target = desk;
            p.short = true;
        } else {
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
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
        at_stops: &HashMap<BusId, BusAtStops>,
        player_bus: Option<&PlayerBusView>,
        taken_ticket: &mut bool,
    ) -> bool {
        let Some(p) = self.pax(i).filter(|p| p.fare_due) else {
            return false;
        };
        let (st, door, upset) = (p.st, p.door, p.complaint == 3);
        let Some(bn) = p.inside.and_then(|b| bus_ix.get(&b)).map(|k| &buses[*k]) else {
            return false;
        };
        if st == 9 {
            self.desk_sale(i, dt, bn, player_bus, taken_ticket);
            if self.pax(i).is_some_and(|p| !p.fare_due) {
                // paid: from the desk to the nearest exit
                self.set_task_to_exit(i, buses, bus_ix);
            }
            return true;
        }
        self.aim_at_the_desk(i, bn);
        if self.pax(i).is_none_or(|p| !p.fare_due) {
            self.set_task_to_exit(i, buses, bus_ix);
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
        let p = self.pax_mut(i).unwrap();
        p.short = !stands;
        if p.st == 7 && stands {
            p.st = 9;
            p.smooth = true;
            p.ticket = TICKET_BUY;
            p.sub = 3;
            p.timer = 0.0;
            if let Some(m) = money_point {
                p.target = m.as_dvec3();
                p.target_bus = true;
                p.reach_at = m;
            }
        }
        true
    }
}
