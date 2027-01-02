//! What was recorded, as a line below photos tells it.

use std::fmt;
use std::iter::Sum;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Recorded;
use crate::review::ReviewInput;
use crate::review::german::{ascent, count, distance, duration, line};

/// The sums of some tours and flights, as the statistics count them. Added up they are
/// those of all of them, so that they can be told without the recordings.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Amounts {
    distance_m: f64,
    ascent_m: f64,
    flights: u32,
    seconds: u64,
    /// Whether it took longer: of a flight nobody knows its time.
    at_least: bool,
}

impl Amounts {
    /// Of one tour or flight; nothing if it does not count.
    pub(in crate::review) fn of_one(input: &ReviewInput, id: Uuid) -> Amounts {
        Amounts::of(&Recorded::some(input, &[id], &[id]))
    }

    pub(super) fn of(recorded: &Recorded) -> Amounts {
        let (tours, flights) = (recorded.of_tours().sums, recorded.of_flights().sums);
        Amounts {
            distance_m: tours.distance_m,
            ascent_m: tours.ascent_m,
            flights: flights.flights,
            seconds: flights.seconds,
            at_least: flights.at_least,
        }
    }

    /// As "42 km · 1.230 Hm · 1 Flug, 0:48 h"; empty without a value.
    pub(in crate::review) fn line(&self) -> String {
        let flights = count(self.flights as usize, "Flug", "Flüge").map(|counted| {
            // Together, as the time is not that of the tours.
            match flown(self.seconds, self.at_least) {
                Some(time) => format!("{counted}, {time}"),
                None => counted,
            }
        });
        line([distance(self.distance_m), ascent(self.ascent_m), flights])
    }
}

impl Sum for Amounts {
    fn sum<I: Iterator<Item = Amounts>>(all: I) -> Amounts {
        all.fold(Amounts::default(), |sum, one| Amounts {
            distance_m: sum.distance_m + one.distance_m,
            ascent_m: sum.ascent_m + one.ascent_m,
            flights: sum.flights + one.flights,
            seconds: sum.seconds + one.seconds,
            at_least: sum.at_least || one.at_least,
        })
    }
}

/// The time in the air; of some flights it may not be known.
pub(super) fn flown(seconds: u64, at_least: bool) -> Option<String> {
    let time = duration(seconds)?;
    Some(match at_least {
        true => format!("über {time}"),
        false => time,
    })
}

/// Without the numbers, which are private.
impl fmt::Debug for Amounts {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Amounts").finish_non_exhaustive()
    }
}
