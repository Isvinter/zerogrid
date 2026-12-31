//! The text of a chapter that nobody wrote: short, and true of every one.

use super::german::{climb, distance, duration, period};
use super::naming::season;
use super::nouns::{FLIGHT_SHORT, listed, number, of_tour, spent};
use super::telling::{Share, Telling, is_long, last_day};
use crate::texts::day_and_month;

/// Less ascent says nothing.
const LEAST_ASCENT_M: f64 = 10.0;

/// "Eine Skitour am 8. Februar, 8 km und 1.050 Höhenmeter." Empty if there is nothing to
/// tell.
pub(super) fn plain_text(telling: &Telling) -> String {
    let Some((first, last)) = telling.period() else {
        return String::new();
    };
    let (tours, flights) = (telling.tours(), telling.flights());
    let one_day = telling.days.len() == 1;
    let mut text = if one_day {
        one_day_of(telling)
    } else {
        let way = spent(telling.days.iter().map(|day| day.what));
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
        let up = climb(sums.ascent_m)
            .filter(|_| sums.ascent_m >= LEAST_ASCENT_M)
            .map(|up| format!("{up} Höhenmeter"));
        let values: Vec<String> = distance(sums.distance_m).into_iter().chain(up).collect();
        if !values.is_empty() {
            text.push_str(match share {
                Share::All => ", ",
                Share::Tours => ". Touren: ",
                Share::Part => ". Davon aufgezeichnet: ",
            });
            text.push_str(&listed(&values));
        }
    }
    let air = telling.in_the_air().and_then(duration);
    if tours.is_empty() && !flights.is_empty() && telling.has_values {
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

/// "eine Skitour und zwei Radtouren am 8. Februar"
fn one_day_of(telling: &Telling) -> String {
    let done = telling.done();
    let tours = telling.tours();
    let things: usize = done.iter().map(|(_, n)| n).sum();
    let when = match &tours[..] {
        [tour] if things == 1 && is_long(tour) => {
            format!("vom {}", period(tour.start.date(), last_day(tour)))
        }
        _ => {
            let day = telling.days.iter().map(|day| day_and_month(day.date));
            format!("am {}", day.collect::<String>())
        }
    };
    let told = done.into_iter().map(|(noun, n)| {
        let mut of_it = tours.iter().filter(|tour| of_tour(tour.activity) == noun);
        let long = of_it.find(|tour| is_long(tour)).filter(|_| things > 1);
        // Of several of a kind it would not say which.
        let until = long.filter(|_| n == 1).map(|tour| last_day(tour));
        let until = until.map(|day| format!(" bis {}", day_and_month(day)));
        noun.spoken(n) + &until.unwrap_or_default()
    });
    match listed(&told.collect::<Vec<_>>()) {
        nothing if nothing.is_empty() => format!("ein Tag {when}"),
        told => format!("{told} {when}"),
    }
}

#[cfg(test)]
mod tests;
