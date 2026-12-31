//! The text of a chapter that nobody wrote: short, and true of every one.

use super::figures::{climb, period, time, way};
use super::naming::season;
use super::nouns::{FLIGHT_SHORT, listed, number, spent};
use super::telling::{Share, Telling, TellingDay, in_the_air};
use crate::texts::day_and_month;

/// "Eine Skitour am 8. Februar, 8 km und 1.050 Höhenmeter." Empty if there is nothing to
/// tell.
pub(super) fn plain_text(telling: &Telling) -> String {
    let Some((first, last)) = telling.period() else {
        return String::new();
    };
    let (tours, flights) = (telling.tours(), telling.flights());
    let one_day = telling.days.len() == 1;
    let mut text = if one_day {
        let done = telling.done().into_iter().map(|(noun, n)| noun.spoken(n));
        let done = match listed(&done.collect::<Vec<_>>()) {
            nothing if nothing.is_empty() => "ein Tag".to_owned(),
            done => done,
        };
        match first == last {
            true => format!("{done} am {}", day_and_month(first)),
            false => format!("{done} vom {}", period(first, last)),
        }
    } else {
        let way = spent(telling.days.iter().map(TellingDay::what));
        let parts = [
            &number(telling.dates().len()),
            "Tage",
            way,
            &season(first, last),
        ];
        let parts = parts.into_iter().filter(|part| !part.is_empty());
        parts.collect::<Vec<_>>().join(" ")
    };

    if let Some((sums, share)) = telling.sums() {
        let up = climb(sums.ascent_m).map(|up| format!("{up} Höhenmeter"));
        let values: Vec<String> = way(sums.distance_m).into_iter().chain(up).collect();
        if !values.is_empty() {
            text.push_str(match share {
                Share::All => ", ",
                Share::Tours => ". Touren: ",
                Share::Part => ". Davon aufgezeichnet: ",
            });
            text.push_str(&listed(&values));
        }
    }
    let air = in_the_air(&flights).0.and_then(time);
    if tours.is_empty() && !flights.is_empty() {
        let count = (!one_day).then(|| FLIGHT_SHORT.spoken(flights.len()));
        let air = air.map(|air| format!("{air} in der Luft"));
        let parts: Vec<String> = count.into_iter().chain(air).collect();
        if !parts.is_empty() {
            text.push_str(&format!(", {}", listed(&parts)));
        }
    } else if let Some(air) = air {
        text.push_str(&format!(". In der Luft: {air}"));
    }
    if let Some(highest) = telling.highest() {
        text.push_str(&format!(". {}", highest.told()));
    }
    text.push('.');

    let mut letters = text.chars();
    let start = letters.next().into_iter().flat_map(char::to_uppercase);
    start.chain(letters).collect()
}

#[cfg(test)]
mod tests;
