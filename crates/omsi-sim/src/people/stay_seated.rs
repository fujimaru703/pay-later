//! Riders who keep their seats until the bus stands at their stop, as passengers in Japan
//! are asked to: they press the stop button under way, but only get up once it has stopped.
//! Off by default (`PeopleSim::stay_seated`): in OMSI they walk to the door as soon as they
//! have asked for the stop.

use super::*;

/// Slower than this the bus stands (m/s).
const STANDS: f64 = 0.1;

impl PeopleSim {
    /// Whether rider `i` of the player's bus is to get off and still sits for it: the stop
    /// is asked for, and `pax_task`, which would have them get up, waits.
    pub(super) fn sits_until_it_stands(
        &mut self,
        i: usize,
        buses: &[BusNow],
        bus_ix: &HashMap<BusId, usize>,
        at_stops: &HashMap<BusId, BusAtStops>,
    ) -> bool {
        if !self.stay_seated || self.wheelchair(i) {
            return false;
        }
        let Some(p) = self.pax(i).filter(|p| {
            p.task == Task::SittingInBus && p.inside == Some(BusId::Player) && !p.access_hold
        }) else {
            return false;
        };
        let Some(bn) = bus_ix.get(&BusId::Player).map(|k| &buses[*k]) else {
            return false;
        };
        let here = at_stops.get(&BusId::Player);
        let km = self.odometer.get(&BusId::Player).copied().unwrap_or(0.0);
        if p.just_boarded(km) {
            return false;
        }
        let ride_over = (p.alt_seen || p.dest.is_none()) && p.km_start + (p.ride_km as f64) < km;
        let all_out = here.is_some_and(|r| r.all_exit);
        let next = (bn.next_stop.as_ref())
            .or(here.and_then(|r| r.request_next.as_ref()))
            .filter(|s| p.dest.as_ref().is_some_and(|dest| s.is_named(dest)));
        // the stop asked for (0: whichever comes next), and whether the bus is at it
        let (stop, at_it) = if let Some(stop) = next {
            let waits = self.player_passes_first
                && (bn.pos - stop.pos).length() > super::pax::LATEST_REQUEST;
            let seen = if self.stand_near_stop {
                super::near_stop::seen_from(bn.pos, stop.pos)
            } else {
                bn.pos
            };
            let departing = bn.speed.abs() > STANDS && !waits;
            let p = self.pax_mut(i).unwrap();
            if !p.wants_stop_at(stop, seen, departing) && !all_out {
                return false;
            }
            (stop.id, here.is_some_and(|r| r.next == Some(stop.id)))
        } else if all_out || ride_over {
            (0, here.is_some_and(|r| r.next.is_some()))
        } else {
            return false;
        };
        if self.stays_for_way_back(i, BusId::Player, km) || (at_it && bn.speed.abs() < STANDS) {
            return false;
        }
        let p = self.pax_mut(i).unwrap();
        if p.asked_for != Some(stop) {
            p.asked_for = Some(stop);
            self.stop_request = true;
        }
        true
    }
}
