//! What the things people did in a year are called.

use core_track::Activity;

use super::DayKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Noun {
    one: &'static str,
    many: &'static str,
    /// Whether it is "eine" or "ein".
    feminine: bool,
}

impl Noun {
    /// "eine Skitour", "zwei Skitouren".
    pub fn spoken(self, n: usize) -> String {
        match n {
            1 if self.feminine => format!("eine {}", self.one),
            1 => format!("ein {}", self.one),
            n => format!("{} {}", number(n), self.many),
        }
    }
}

const fn tour(one: &'static str, many: &'static str) -> Noun {
    Noun {
        one,
        many,
        feminine: true,
    }
}

const fn day(one: &'static str, many: &'static str) -> Noun {
    Noun {
        one,
        many,
        feminine: false,
    }
}

pub(super) const FLIGHT_SHORT: Noun = day("Flug", "Flüge");

pub(super) fn of_tour(activity: Activity) -> Noun {
    match activity {
        Activity::Bike => tour("Radtour", "Radtouren"),
        Activity::Longboard => tour("Longboardtour", "Longboardtouren"),
        Activity::Mtb => tour("Mountainbiketour", "Mountainbiketouren"),
        Activity::Hike => tour("Wanderung", "Wanderungen"),
        Activity::SkiTour => tour("Skitour", "Skitouren"),
        Activity::Other => tour("Tour", "Touren"),
        Activity::Flight => day("Gleitschirmflug", "Gleitschirmflüge"),
    }
}

/// A day that photos tell of, or whose recording is not there. That it was at home is not
/// said.
pub(super) fn of_day(what: DayKind) -> Option<Noun> {
    Some(match what {
        DayKind::Ski => day("Skitag", "Skitage"),
        DayKind::Mountains => day("Tag in den Bergen", "Tage in den Bergen"),
        DayKind::Climbing => day(
            "Tag beim Klettern oder auf Hochtour",
            "Tage beim Klettern oder auf Hochtour",
        ),
        DayKind::Bike => day("Tag mit dem Rad", "Tage mit dem Rad"),
        DayKind::Outdoors => day("Tag draußen", "Tage draußen"),
        DayKind::Flight => day("Tag mit dem Gleitschirm", "Tage mit dem Gleitschirm"),
        DayKind::Away | DayKind::Tour(_) => day("Tag unterwegs", "Tage unterwegs"),
        DayKind::Home => return None,
    })
}

/// What was done, in the facts of a chapter. That it was at home is not said.
pub(super) fn doing(what: DayKind) -> Option<&'static str> {
    Some(match what {
        DayKind::Tour(Activity::Bike) | DayKind::Bike => "mit dem Rad",
        DayKind::Tour(Activity::Longboard) => "mit dem Longboard",
        DayKind::Tour(Activity::Mtb) => "mit dem Mountainbike",
        DayKind::Tour(Activity::Hike) => "Wanderung",
        DayKind::Tour(Activity::SkiTour) => "Skitour",
        DayKind::Tour(Activity::Flight) | DayKind::Flight => "mit dem Gleitschirm",
        DayKind::Tour(Activity::Other) | DayKind::Outdoors => "draußen",
        DayKind::Ski => "auf Ski",
        DayKind::Mountains => "in den Bergen",
        DayKind::Climbing => "beim Klettern oder auf Hochtour",
        DayKind::Away => "unterwegs",
        DayKind::Home => return None,
    })
}

/// How days of all these kinds were spent, to go behind "Tage"; empty if there is nothing
/// to say.
pub(super) fn spent(kinds: impl IntoIterator<Item = DayKind>) -> &'static str {
    let mut ways = kinds.into_iter().map(|what| match what {
        DayKind::Ski | DayKind::Tour(Activity::SkiTour) => "auf Ski",
        DayKind::Bike | DayKind::Tour(Activity::Bike | Activity::Mtb) => "mit dem Rad",
        DayKind::Tour(Activity::Longboard) => "mit dem Longboard",
        DayKind::Tour(Activity::Hike) => "zu Fuß",
        DayKind::Flight | DayKind::Tour(Activity::Flight) => "mit dem Gleitschirm",
        DayKind::Mountains => "in den Bergen",
        DayKind::Climbing => "beim Klettern oder auf Hochtour",
        DayKind::Outdoors => "draußen",
        DayKind::Away | DayKind::Tour(Activity::Other) => "unterwegs",
        DayKind::Home => "",
    });
    let first = ways.next().unwrap_or_default();
    match ways.all(|way| way == first) {
        true => first,
        false => "unterwegs",
    }
}

/// In words up to twelve.
pub(super) fn number(n: usize) -> String {
    const WORDS: [&str; 13] = [
        "null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn",
        "elf", "zwölf",
    ];
    WORDS
        .get(n)
        .map_or_else(|| n.to_string(), |word| (*word).to_owned())
}

/// "a", "a und b", "a, b und c".
pub(super) fn listed(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} und {last}", first.join(", ")),
    }
}
