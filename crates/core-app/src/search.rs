//! Offline search over all enabled regions.

use std::cmp::Ordering;

use core_maps::SearchSource;
use core_routing::LatLon;
use core_search::{
    Category, Hit, Kind, POSTCODE_SUBTYPE, SearchError, SearchIndex, category_for_word, normalize,
    split_house_number, without_postcodes,
};
use serde::Serialize;

use crate::AppError;
use crate::app::App;
use crate::search_routes::{Chosen, RouteFrom};

/// Shorter queries would match nearly everything.
const MIN_QUERY_CHARS: usize = 2;
const MAX_LIMIT: usize = 100;
/// The same thing from two overlapping regions lies at most this far apart.
const SAME_PLACE_M: f64 = 30.0;
const MIN_RADIUS_M: f64 = 2_000.0;
const MAX_RADIUS_M: f64 = 50_000.0;
/// One in this many result slots is kept for places outside the radius.
const FAR_PLACE_SHARE: usize = 3;
/// How many streets or places per region are looked at for a house number.
const ADDRESS_OWNERS: usize = 20;

/// One thing found, as the apps show it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    /// `place`, `postcode`, `street`, `poi` or `address`.
    pub kind: String,
    /// As `Category::as_str`, for POIs.
    pub category: Option<String>,
    /// Empty for a POI without a name.
    pub name: String,
    pub town: Option<String>,
    pub lat: f64,
    pub lon: f64,
    /// From the own position if one was used, else from the search point.
    pub distance_m: f64,
    /// As the crow flies from the point the search was made around.
    pub centre_distance_m: f64,
    /// Length of the way from the own position, if one was found.
    pub route_m: Option<f64>,
    /// Travel time of that way.
    pub route_s: Option<f64>,
    /// Routing ran, but found no way within its reach.
    pub no_route: bool,
    /// A place outside the radius; these come last, after everything inside.
    pub outside: bool,
    /// For an address: the number asked for, when only a nearby one exists.
    pub asked_number: Option<String>,
}

/// What a search found.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    /// Names of the enabled regions that could not be searched.
    pub unsearchable: Vec<String>,
    /// The radius the search used, after its limits.
    pub radius_m: f64,
    /// Times come from a router that ignores the ascent (hiking).
    pub ascent_ignored: bool,
}

impl App {
    /// Finds streets and POIs by name within `radius_m` of `near` only, and
    /// places anywhere; places outside the radius come last, marked `outside`.
    /// A query that is one word for a kind of place also finds the nearest of
    /// that category.
    #[must_use]
    pub fn search(&self, text: &str, near: LatLon, radius_m: f64, limit: usize) -> SearchResults {
        self.search_from(text, near, radius_m, limit, None)
    }

    /// Like [`App::search`]; with a position in `from`, hits are measured
    /// from it and put in order by the way there.
    #[must_use]
    pub fn search_from(
        &self,
        text: &str,
        near: LatLon,
        radius_m: f64,
        limit: usize,
        from: Option<&RouteFrom>,
    ) -> SearchResults {
        let found = self.search_text(text, near, radius_m, limit, from);
        // Older files have no postcode entries: the rest of the input may
        // still find the town. With a house number the postcodes are gone
        // already.
        if found.hits.is_empty() && split_house_number(text).is_none() {
            let without = without_postcodes(text);
            if without != text {
                return self.search_text(&without, near, radius_m, limit, from);
            }
        }
        found
    }

    /// [`App::search_from`] for `text` as it is, apart from postcodes beside
    /// a house number.
    fn search_text(
        &self,
        text: &str,
        near: LatLon,
        radius_m: f64,
        limit: usize,
        from: Option<&RouteFrom>,
    ) -> SearchResults {
        // A postcode in a pasted address would match no street.
        let without;
        let text = if split_house_number(text).is_some() {
            without = without_postcodes(text);
            without.as_str()
        } else {
            text
        };
        if normalize(text).chars().count() < MIN_QUERY_CHARS {
            return SearchResults::default();
        }
        let limit = limit.clamp(1, MAX_LIMIT);
        let radius_m = usable_radius(radius_m);
        let category = category_for_word(text);
        // "B 13" or "A 8" are names, not a street "B" with a number.
        let number = split_house_number(text)
            .filter(|n| normalize(&n.rest).chars().count() >= MIN_QUERY_CHARS);
        let (mut hits, unsearchable) = self.search_regions(near, |index, at| {
            let mut hits = index.search_around(text, at, limit)?;
            if let Some(category) = category {
                hits.extend(index.by_category(category, at, limit)?);
            }
            if let Some(number) = &number {
                let addresses = index.addresses(number, at, ADDRESS_OWNERS)?;
                hits.retain(|h| h.kind != Kind::Street || !addresses.iter().any(|a| a.id == h.id));
                hits.extend(addresses);
            }
            Ok(hits)
        });
        let inside = |hit: &Hit| hit.distance_m.is_some_and(|d| d <= radius_m);
        // Only addresses that will be shown decide about the others.
        hits.retain(|h| h.kind != Kind::Address || inside(h) || h.town_named);
        let mut fallback = Vec::new();
        if let Some(number) = &number {
            // A name with the number in it ("Calle 5") is as good as an exact
            // address: no nearby numbers instead, and no streets without it.
            let named = hits.iter().any(|h| {
                h.kind != Kind::Address
                    && (inside(h) || h.kind == Kind::Place)
                    && name_has_number(&h.name, &number.shown)
            });
            if named || hits.iter().any(|h| address_rank(h) == 0) {
                hits.retain(|h| address_rank(h) != 1);
            } else if !hits.iter().any(|h| h.kind == Kind::Address) {
                // A street without numbers is still found by its name alone,
                // after everything the whole input found.
                let (streets, _) = self.search_regions(near, |index, at| {
                    let mut found = index.search_around(&number.rest, at, limit)?;
                    found.retain(|h| matches!(h.kind, Kind::Street | Kind::Place));
                    Ok(found)
                });
                fallback = streets
                    .into_iter()
                    .filter(|s| !hits.iter().any(|h| same_thing(h, s)))
                    .collect();
            }
        }
        let in_main = |hit: &Hit| inside(hit) || (hit.kind == Kind::Address && hit.town_named);
        let (main, far_places): (Vec<Found>, Vec<Found>) = hits
            .into_iter()
            .map(|hit| (hit, false))
            .chain(fallback.into_iter().map(|hit| (hit, true)))
            .filter(|(hit, _)| hit.kind == Kind::Place || in_main(hit))
            .partition(|(hit, _)| in_main(hit));
        let (hits, ascent_ignored) = self.measure_hits(share_limit(main, far_places, limit), from);
        SearchResults {
            hits,
            unsearchable,
            radius_m,
            ascent_ignored,
        }
    }

    /// The nearest entries of a category within `radius_m`, by its
    /// `Category::as_str` name.
    pub fn search_category(
        &self,
        category: &str,
        near: LatLon,
        radius_m: f64,
        limit: usize,
    ) -> Result<SearchResults, AppError> {
        self.search_category_from(category, near, radius_m, limit, None)
    }

    /// Like [`App::search_category`], measured and ordered from the position
    /// in `from` if there is one.
    pub fn search_category_from(
        &self,
        category: &str,
        near: LatLon,
        radius_m: f64,
        limit: usize,
        from: Option<&RouteFrom>,
    ) -> Result<SearchResults, AppError> {
        let parsed =
            Category::parse(category).ok_or_else(|| AppError::SearchCategory(category.into()))?;
        let limit = limit.clamp(1, MAX_LIMIT);
        let radius_m = usable_radius(radius_m);
        let (hits, unsearchable) = self.search_regions(near, |index, at| {
            index.by_category_within(parsed, at, radius_m, limit)
        });
        let chosen = hits
            .into_iter()
            .take(limit)
            .map(|hit| Chosen {
                hit,
                far: false,
                fallback: false,
            })
            .collect();
        let (hits, ascent_ignored) = self.measure_hits(chosen, from);
        Ok(SearchResults {
            hits,
            unsearchable,
            radius_m,
            ascent_ignored,
        })
    }

    /// Runs `query` on every enabled region and merges the answers, best first
    /// and without duplicates. An index is opened for one search only, so none
    /// stays open on a replaced file.
    fn search_regions(
        &self,
        near: LatLon,
        query: impl Fn(&SearchIndex, (f64, f64)) -> Result<Vec<Hit>, SearchError>,
    ) -> (Vec<Hit>, Vec<String>) {
        let mut hits = Vec::new();
        let mut unsearchable = Vec::new();
        for SearchSource { name, path, .. } in self.shared.maps.store().search_sources() {
            let found = path.and_then(|path| {
                SearchIndex::open(&path)
                    .and_then(|index| query(&index, (near.lat, near.lon)))
                    .ok()
            });
            match found {
                Some(found) => hits.extend(found),
                None => unsearchable.push(name),
            }
        }
        (merged(hits), unsearchable)
    }
}

/// `hits` best first and without duplicates.
fn merged(mut hits: Vec<Hit>) -> Vec<Hit> {
    hits.sort_by(best_first);
    let mut kept: Vec<Hit> = Vec::new();
    for hit in hits {
        if !kept.iter().any(|other| same_thing(other, &hit)) {
            kept.push(hit);
        }
    }
    kept
}

/// The radius within its limits. Anything that is not a number searches widest.
fn usable_radius(radius_m: f64) -> f64 {
    if radius_m.is_finite() {
        radius_m.clamp(MIN_RADIUS_M, MAX_RADIUS_M)
    } else {
        MAX_RADIUS_M
    }
}

/// 0 for an address with the number asked for, 1 for one with a nearby
/// number instead, 2 for everything else; lower comes first.
pub(crate) fn address_rank(hit: &Hit) -> u8 {
    match (hit.kind, &hit.asked_number) {
        (Kind::Address, None) => 0,
        (Kind::Address, Some(_)) => 1,
        _ => 2,
    }
}

pub(crate) fn best_first(a: &Hit, b: &Hit) -> Ordering {
    address_rank(a)
        .cmp(&address_rank(b))
        .then(a.match_rank.cmp(&b.match_rank))
        .then(
            a.distance_m
                .unwrap_or(0.0)
                .total_cmp(&b.distance_m.unwrap_or(0.0)),
        )
}

/// A hit, and whether only the input without its number found it.
type Found = (Hit, bool);

/// Fills `limit` so that neither group can push the other out: far places get
/// up to a third, and whatever one group leaves free goes to the other. The
/// order is the one given, main hits first; the caller sorts.
fn share_limit(mut main: Vec<Found>, mut far_places: Vec<Found>, limit: usize) -> Vec<Chosen> {
    let reserved = far_places.len().min(limit / FAR_PLACE_SHARE);
    main.truncate(limit - reserved);
    far_places.truncate(limit - main.len());
    let far_start = main.len();
    main.append(&mut far_places);
    main.into_iter()
        .enumerate()
        .map(|(i, (hit, fallback))| Chosen {
            hit,
            far: i >= far_start,
            fallback,
        })
        .collect()
}

/// Whether the words of `name` hold the number as written, as whole words.
fn name_has_number(name: &str, number: &str) -> bool {
    let number: Vec<String> = normalize(number)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let name = normalize(name);
    let words: Vec<&str> = name.split_whitespace().collect();
    !number.is_empty() && words.windows(number.len()).any(|w| w == number.as_slice())
}

fn same_thing(a: &Hit, b: &Hit) -> bool {
    a.kind == b.kind
        && a.category == b.category
        && core_search::haversine_m((a.lat, a.lon), (b.lat, b.lon)) <= SAME_PLACE_M
        && normalize(&a.name) == normalize(&b.name)
        && a.asked_number == b.asked_number
}

/// A hit as found: measured from the search point only.
pub(crate) fn shown(hit: Hit) -> SearchHit {
    let distance_m = hit.distance_m.unwrap_or(0.0);
    let kind = if hit.kind == Kind::Place && hit.subtype.as_deref() == Some(POSTCODE_SUBTYPE) {
        "postcode"
    } else {
        hit.kind.as_str()
    };
    SearchHit {
        kind: kind.to_string(),
        category: hit.category.map(|c| c.as_str().to_string()),
        name: hit.name,
        town: hit.town,
        lat: hit.lat,
        lon: hit.lon,
        distance_m,
        centre_distance_m: distance_m,
        route_m: None,
        route_s: None,
        no_route: false,
        outside: false,
        asked_number: hit.asked_number,
    }
}
