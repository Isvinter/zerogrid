//! Made-up chapters.

use core_track::SectionValues;
use time::Date;

use super::{Telling, Things};
use crate::review::testing::at_home;
use crate::review::{
    Chapter, ChapterKind, DayKind, OutlineDay, Place, PlaceKind, ReviewFlight, ReviewInput,
    ReviewKind, ReviewPhoto, ReviewTour,
};

pub fn peak(name: &str, at: [f64; 2], ele: Option<i32>) -> Place {
    place(PlaceKind::Peak, name, at, ele)
}

pub fn pass(name: &str, at: [f64; 2], ele: Option<i32>) -> Place {
    place(PlaceKind::Pass, name, at, ele)
}

pub fn hut(name: &str, at: [f64; 2]) -> Place {
    place(PlaceKind::Hut, name, at, Some(1234))
}

pub fn town(name: &str, at: [f64; 2]) -> Place {
    place(PlaceKind::Town, name, at, Some(1234))
}

fn place(kind: PlaceKind, name: &str, at: [f64; 2], ele: Option<i32>) -> Place {
    Place {
        name: name.into(),
        kind,
        at,
        ele,
    }
}

/// One chapter and what it is made of. What is added goes to its last day.
pub struct Made {
    pub chapter: Chapter,
    pub input: ReviewInput,
    pub kind: ReviewKind,
    pub places: Vec<(Date, Vec<Place>)>,
}

impl Made {
    pub fn new(kind: ChapterKind) -> Self {
        Made {
            chapter: Chapter {
                id: uuid::Uuid::from_u128(1),
                kind,
                title: "Geheimtitel".into(),
                keywords: String::new(),
                ticked: true,
                own_title: false,
                days: Vec::new(),
            },
            input: at_home(),
            kind: ReviewKind::Outdoor,
            places: Vec::new(),
        }
    }

    /// One section, so long and so much up.
    pub fn with_values(mut tour: ReviewTour, distance_m: f64, ascent_m: f64) -> ReviewTour {
        tour.values.sections = vec![SectionValues {
            activity: tour.activity,
            rest: false,
            start_ms: Some(tour.start.0),
            distance_m,
            ascent_m,
            descent_m: 0.0,
            dem_ascent_m: None,
            dem_descent_m: None,
            total_time_s: 3_600.0,
            moving_time_s: 3_000.0,
            max_speed_mps: 3.0,
            max_ele_m: None,
            energy: None,
            dem_energy: None,
        }];
        tour
    }

    pub fn day(&mut self, date: Date, what: DayKind) -> &mut Self {
        self.chapter.days.push(OutlineDay {
            date,
            what,
            tours: Vec::new(),
            flights: Vec::new(),
            photos: Vec::new(),
            ticked: true,
        });
        self.places.push((date, Vec::new()));
        self
    }

    pub fn tour(&mut self, tour: ReviewTour) -> &mut Self {
        self.last().tours.push(tour.id);
        self.input.tours.push(tour);
        self
    }

    pub fn flight(&mut self, flight: ReviewFlight) -> &mut Self {
        self.last().flights.push(flight.values.id);
        self.input.flights.push(flight);
        self
    }

    pub fn photos(&mut self, photos: Vec<ReviewPhoto>) -> &mut Self {
        let ids = photos.iter().map(|photo| photo.offer.id);
        self.last().photos.extend(ids);
        self.input.photos.extend(photos);
        self
    }

    pub fn places(&mut self, places: Vec<Place>) -> &mut Self {
        self.places.last_mut().unwrap().1 = places;
        self
    }

    pub fn told(&self, told: impl Fn(&Telling) -> String) -> String {
        let things = Things::of(&self.input, self.kind);
        told(&Telling::of(&self.chapter, &self.places, &things))
    }

    fn last(&mut self) -> &mut OutlineDay {
        self.chapter.days.last_mut().unwrap()
    }
}
