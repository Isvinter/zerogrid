//! The highest point of a chapter.

use core_stats::RecordKind;
use core_track::Activity;

use super::super::along::highest;
use super::super::german::height;
use super::super::home::metres;
use super::super::{Place, PlaceKind};
use super::{Telling, TellingDay, statistics};
use crate::write::{one_line, without_marks};

/// How near the highest point of a recording has to be to what it is called by.
const HIGHEST_M: f64 = 150.0;
/// And how far its height may be off.
const HEIGHT_OFF_M: f64 = 60.0;
/// Lower ones are nothing to tell.
const HIGH_M: i32 = 1_000;
pub(in crate::review) struct Highest<'a> {
    pub name: Option<&'a str>,
    pub ele: i32,
    /// Whether nobody can have been higher.
    pub sure: bool,
}

impl Highest<'_> {
    /// "Höchster Punkt: Beispielspitze, 2.104 m"
    pub fn told(&self) -> String {
        let known = if self.sure { "" } else { "bekannter " };
        let name = self.name.map(|name| one_line(&without_marks(name)) + ", ");
        let ele = height(self.ele.into()).unwrap_or_default();
        format!("Höchster {known}Punkt: {}{ele}", name.unwrap_or_default())
    }
}

impl<'a> Telling<'a> {
    /// The highest point, if a recording has one. Not beside a flight: that was higher.
    pub fn highest(&self) -> Option<Highest<'a>> {
        let tours = self.tours();
        let flown = !self.flights().is_empty() || !self.has_values;
        if flown || tours.iter().any(|t| t.activity == Activity::Flight) {
            return None;
        }
        let mut records = statistics(&tours).records.into_iter();
        let record = records.find(|r| r.kind == RecordKind::HighestPoint)?;
        let places = self.days.iter().flat_map(|day| day.places.iter().copied());
        let places = places.filter(|p| matches!(p.kind, PlaceKind::Peak | PlaceKind::Pass));
        let places: Vec<(&Place, i32)> = places.filter_map(|p| Some((p, p.ele?))).collect();

        let tour = tours.iter().find(|tour| tour.id == record.tour)?;
        let top = highest(&tour.line).map(|point| point.at);
        let away = |place: &Place| top.map_or(f64::INFINITY, |top| metres(top, place.at));
        let off = |ele: i32| (f64::from(ele) - record.value).abs();
        let there = places.iter();
        let there = there.filter(|(p, ele)| away(p) <= HIGHEST_M && off(*ele) <= HEIGHT_OFF_M);
        let there = there.min_by(|a, b| away(a.0).total_cmp(&away(b.0)));
        let recorded = there.map_or((None, record.value.round() as i32), |(place, ele)| {
            (Some(&*place.name), *ele)
        });
        // On another day somebody may have stood higher.
        let known = places.iter().map(|(place, ele)| (Some(&*place.name), *ele));
        let (name, ele) = known.fold(recorded, |most, one| match one.1 > most.1 {
            true => one,
            false => most,
        });
        let sure = self.days.iter().all(TellingDay::is_known);
        (ele >= HIGH_M).then_some(Highest { name, ele, sure })
    }
}
