//! Reading the index, read-only.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashSet};
use std::path::Path;

use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};

use crate::housenumber::nearest_number;
use crate::write::ADDRESS_SCALE;
use crate::{
    ADDR_PLACE_SUBTYPE, Category, Hit, Kind, NumberQuery, POSTCODE_SUBTYPE, SEARCH_FORMAT,
    SearchError, index_terms, normalize, query_words,
};

/// How many full-text candidates are ranked by distance.
const CANDIDATES: i64 = 2000;
/// Metres per degree of latitude, rounded down so bands stay on the safe side.
const METRES_PER_LAT_DEGREE: f64 = 110_000.0;
const EARTH_RADIUS_M: f64 = 6_371_000.0;
/// [`Hit::match_rank`] of everything but a place matching in whole words.
const OTHER_RANK: u8 = 5;

pub struct SearchIndex {
    conn: Connection,
    has_addresses: bool,
}

impl SearchIndex {
    pub fn open(path: &Path) -> Result<Self, SearchError> {
        let conn = Connection::open_with_flags(
            uri(path),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?;
        let found: String =
            conn.query_row("SELECT value FROM meta WHERE key = 'format'", [], |row| {
                row.get(0)
            })?;
        if found != SEARCH_FORMAT.to_string() {
            return Err(SearchError::Format { found });
        }
        let has_addresses = conn
            .query_row("SELECT 1 FROM meta WHERE key = 'addresses'", [], |_| Ok(()))
            .optional()?
            .is_some();
        Ok(Self {
            conn,
            has_addresses,
        })
    }

    /// Whether the file carries house numbers.
    #[must_use]
    pub fn has_addresses(&self) -> bool {
        self.has_addresses
    }

    /// House numbers matching `query`: for the `owners` nearest streets or
    /// places whose name and town match the words of `query.rest`, the number
    /// asked for or, lacking it, the closest one. Nearest owner first.
    ///
    /// Words before the number must match whole words, so that "Bar 21" does
    /// not look in "Barbarastraße"; words after it, the town while it is being
    /// typed, may be the start of a word.
    pub fn addresses(
        &self,
        query: &NumberQuery,
        near: (f64, f64),
        owners: usize,
    ) -> Result<Vec<Hit>, SearchError> {
        let words = query_words(&query.rest);
        let terms: Vec<String> = query_words(&query.before)
            .iter()
            .map(|w| whole_terms(w))
            .chain(query_words(&query.after).iter().map(|w| prefix_terms(w)))
            .collect();
        let text = name_or_town_query(&terms);
        if !self.has_addresses || text.is_empty() || owners == 0 {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.kind, e.category, e.subtype, e.name, e.town, e.lat, e.lon, e.id
             FROM name_terms f JOIN entry e ON e.id = f.rowid
             WHERE name_terms MATCH ?1 AND e.kind IN (0, 1)
               AND EXISTS (SELECT 1 FROM address WHERE owner = e.id)",
        )?;
        let mut rows = stmt.query(params![text])?;
        let mut nearest: BinaryHeap<ByDistance> = BinaryHeap::with_capacity(owners + 1);
        while let Some(row) = rows.next()? {
            nearest.push(ByDistance(hit(row, Some(near))?));
            if nearest.len() > owners {
                nearest.pop();
            }
        }
        let mut found = Vec::new();
        for owner in nearest.into_sorted_vec() {
            let owner = owner.0;
            if let Some(h) = self.address_of(&owner, query, &words, near)? {
                found.push(h);
            }
        }
        Ok(found)
    }

    /// The hit for the number of `query` (or the closest) at `owner`.
    fn address_of(
        &self,
        owner: &RawHit,
        query: &NumberQuery,
        words: &[Vec<String>],
        near: (f64, f64),
    ) -> Result<Option<Hit>, SearchError> {
        let exact = self
            .conn
            .prepare_cached(
                "SELECT COALESCE(shown, number), lat, lon FROM address
                 WHERE owner = ?1 AND number = ?2",
            )?
            .query_row(params![owner.id, query.key], |r| {
                Ok((r.get::<_, String>(0)?, degrees(r, 1)?, degrees(r, 2)?))
            })
            .optional()?;
        let (found, asked_number) = if exact.is_some() {
            (exact, None)
        } else {
            let mut stmt = self.conn.prepare_cached(
                "SELECT number, COALESCE(shown, number), lat, lon FROM address
                     WHERE owner = ?1",
            )?;
            let all = stmt
                .query_map(params![owner.id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        degrees(r, 2)?,
                        degrees(r, 3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let key = nearest_number(&query.key, all.iter().map(|a| a.0.as_str()));
            let best = all
                .iter()
                .find(|a| Some(a.0.as_str()) == key)
                .map(|a| (a.1.clone(), a.2, a.3));
            (best, Some(query.shown.clone()))
        };
        let Some((shown, lat, lon)) = found else {
            return Ok(None);
        };
        // A place, or a street standing in for one, is a town of its own.
        let town_named = owner.kind == Kind::Place.code()
            || owner.subtype.as_deref() == Some(ADDR_PLACE_SUBTYPE)
            || !words_in_name(words, &owner.name);
        Ok(Some(Hit {
            kind: Kind::Address,
            category: None,
            subtype: None,
            name: format!("{} {shown}", owner.name),
            town: owner.town.clone(),
            lat,
            lon,
            distance_m: Some(haversine_m(near, (lat, lon))),
            match_rank: OTHER_RANK,
            id: owner.id,
            asked_number,
            town_named,
        }))
    }

    /// Finds entries whose name starts each word of `text`. Nearest first when
    /// `near` (`(lat, lon)`) is given, best match first otherwise.
    pub fn search(
        &self,
        text: &str,
        near: Option<(f64, f64)>,
        limit: usize,
    ) -> Result<Vec<Hit>, SearchError> {
        if let Some(near) = near {
            let mut hits = self.search_around(text, near, limit)?;
            hits.sort_by(|a, b| {
                a.match_rank.cmp(&b.match_rank).then(
                    a.distance_m
                        .unwrap_or(0.0)
                        .total_cmp(&b.distance_m.unwrap_or(0.0)),
                )
            });
            hits.truncate(limit);
            return Ok(hits);
        }
        let words = query_words(text);
        let query = match_query(&words);
        if query.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let whole_word_places = self.whole_word_places(&words)?;
        // Places first: their many names in other languages would otherwise
        // rank them below anything that merely has the word in its name.
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.kind, e.category, e.subtype, e.name, e.town, e.lat, e.lon, e.id
             FROM (SELECT rowid, rank AS score FROM name_terms WHERE name_terms MATCH ?1
                   ORDER BY rank LIMIT ?2) f
             JOIN entry e ON e.id = f.rowid
             ORDER BY e.kind = 0 DESC, f.score, e.id",
        )?;
        let rows = stmt.query_map(params![query, CANDIDATES], |row| {
            let mut raw = hit(row, None)?;
            raw.match_rank = match_rank(&raw, &whole_word_places, &words);
            Ok(raw)
        })?;
        let mut hits = rows.collect::<Result<Vec<_>, _>>()?;
        hits.retain(|h| postcode_wanted(h, &words));
        hits.sort_by_key(|h| h.match_rank);
        hits.truncate(limit);
        hits.into_iter().map(finish_hit).collect()
    }

    /// The best `limit` places and, apart from them, the nearest `limit` other
    /// entries matching `text`, so that neither can push the other out before
    /// the caller decides what lies close enough. In no particular order.
    pub fn search_around(
        &self,
        text: &str,
        near: (f64, f64),
        limit: usize,
    ) -> Result<Vec<Hit>, SearchError> {
        let words = query_words(text);
        let query = match_query(&words);
        if query.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let whole_word_places = self.whole_word_places(&words)?;
        // Every match is a candidate: no rank ordering and no cap, only the
        // best are kept while the rows stream by.
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.kind, e.category, e.subtype, e.name, e.town, e.lat, e.lon, e.id
             FROM name_terms f JOIN entry e ON e.id = f.rowid
             WHERE name_terms MATCH ?1",
        )?;
        let mut rows = stmt.query(params![query])?;
        let mut places: BinaryHeap<ByDistance> = BinaryHeap::with_capacity(limit + 1);
        let mut others: BinaryHeap<ByDistance> = BinaryHeap::with_capacity(limit + 1);
        while let Some(row) = rows.next()? {
            let mut raw = hit(row, Some(near))?;
            if !postcode_wanted(&raw, &words) {
                continue;
            }
            raw.match_rank = match_rank(&raw, &whole_word_places, &words);
            let heap = if raw.kind == Kind::Place.code() {
                &mut places
            } else {
                &mut others
            };
            heap.push(ByDistance(raw));
            if heap.len() > limit {
                heap.pop();
            }
        }
        places
            .into_iter()
            .chain(others)
            .map(|h| finish_hit(h.0))
            .collect()
    }

    /// The places that have every query word as a whole word.
    fn whole_word_places(&self, words: &[Vec<String>]) -> Result<HashSet<i64>, SearchError> {
        if words.is_empty() {
            return Ok(HashSet::new());
        }
        let query = words
            .iter()
            .map(|w| {
                let any = w
                    .iter()
                    .map(|v| format!("\"{v}\""))
                    .collect::<Vec<_>>()
                    .join(" OR ");
                format!("name : ({any})")
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.id FROM name_terms f JOIN entry e ON e.id = f.rowid
             WHERE name_terms MATCH ?1 AND e.kind = 0",
        )?;
        let rows = stmt.query_map(params![query], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The `limit` nearest entries of a category, named or not.
    pub fn by_category(
        &self,
        category: Category,
        near: (f64, f64),
        limit: usize,
    ) -> Result<Vec<Hit>, SearchError> {
        self.nearest_in_category(category, near, None, limit)
    }

    /// The `limit` nearest entries of a category no more than `max_m` away.
    pub fn by_category_within(
        &self,
        category: Category,
        near: (f64, f64),
        max_m: f64,
        limit: usize,
    ) -> Result<Vec<Hit>, SearchError> {
        self.nearest_in_category(category, near, Some(max_m), limit)
    }

    /// All entries of a kind and category, `None` being those without one, between west,
    /// south, east and north in degrees. In no particular order.
    pub fn in_box(
        &self,
        kind: Kind,
        category: Option<Category>,
        [west, south, east, north]: [f64; 4],
    ) -> Result<Vec<Hit>, SearchError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT kind, category, subtype, name, town, lat, lon, id
             FROM entry WHERE category IS ?1 AND lat BETWEEN ?2 AND ?3
               AND lon BETWEEN ?4 AND ?5 AND kind = ?6",
        )?;
        let category = category.map(Category::code);
        let rows = stmt.query_map(
            params![category, south, north, west, east, kind.code()],
            |row| hit(row, None),
        )?;
        rows.map(|raw| finish_hit(raw?)).collect()
    }

    fn nearest_in_category(
        &self,
        category: Category,
        near: (f64, f64),
        max_m: Option<f64>,
        limit: usize,
    ) -> Result<Vec<Hit>, SearchError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT kind, category, subtype, name, town, lat, lon, id
             FROM entry WHERE category = ?1 AND lat BETWEEN ?2 AND ?3",
        )?;
        let widest_band = max_m.map_or(180.0, |m| m / METRES_PER_LAT_DEGREE);
        let mut band = 0.05_f64.min(widest_band);
        loop {
            let rows = stmt.query_map(
                params![category.code(), near.0 - band, near.0 + band],
                |row| hit(row, Some(near)),
            )?;
            let mut hits = rows.collect::<Result<Vec<_>, _>>()?;
            if let Some(max_m) = max_m {
                hits.retain(|h| h.distance_m <= max_m);
            }
            hits.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m));
            hits.truncate(limit);
            // Everything within band * 110 km lies inside the latitude band, so
            // the nearest `limit` hits are final once the last of them is that close.
            let complete = hits.len() == limit
                && hits
                    .last()
                    .is_some_and(|h| h.distance_m <= band * METRES_PER_LAT_DEGREE);
            if complete || band >= widest_band {
                return hits.into_iter().map(finish_hit).collect();
            }
            band = (band * 2.0).min(widest_band);
        }
    }
}

impl Hit {
    /// A place that has every query word as a whole word.
    #[must_use]
    pub fn is_whole_word_place(&self) -> bool {
        self.match_rank < OTHER_RANK
    }
}

/// A hit before its codes are checked; `distance_m` is NaN-free but optional.
struct RawHit {
    kind: i64,
    category: Option<i64>,
    subtype: Option<String>,
    name: String,
    town: Option<String>,
    lat: f64,
    lon: f64,
    distance_m: f64,
    has_distance: bool,
    match_rank: u8,
    id: i64,
}

/// Orders hits by rank, then distance, so a heap can drop the last one.
struct ByDistance(RawHit);

impl PartialEq for ByDistance {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for ByDistance {}
impl PartialOrd for ByDistance {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for ByDistance {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0
            .match_rank
            .cmp(&other.0.match_rank)
            .then(self.0.distance_m.total_cmp(&other.0.distance_m))
    }
}

/// Every word must match the name or the town, and at least one the name, so
/// a town alone does not list all its streets. Empty without words.
fn match_query(words: &[Vec<String>]) -> String {
    let terms: Vec<String> = words.iter().map(|w| prefix_terms(w)).collect();
    name_or_town_query(&terms)
}

/// Every term group must match the name or the town, and at least one the
/// name. Empty without terms.
fn name_or_town_query(terms: &[String]) -> String {
    if terms.is_empty() {
        return String::new();
    }
    let each = terms
        .iter()
        .map(|t| format!("{{name town}} : ({t})"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let in_name = terms
        .iter()
        .map(|t| format!("name : ({t})"))
        .collect::<Vec<_>>()
        .join(" OR ");
    format!("({each}) AND ({in_name})")
}

/// All spellings of a word as whole words. A word ending in `str` also
/// stands for `…strasse`, as the index does for names.
fn whole_terms(variants: &[String]) -> String {
    let mut terms: Vec<String> = Vec::new();
    for v in variants {
        let mut add = |t: String| {
            if !terms.contains(&t) {
                terms.push(t);
            }
        };
        add(v.clone());
        if let Some(stem) = v.strip_suffix("str").filter(|s| !s.is_empty()) {
            add(format!("{stem}strasse"));
        }
    }
    terms
        .iter()
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// All spellings of a word as a prefix. The short form `str` of `strasse` must
/// match exactly, or it would also find every word starting with "str".
fn prefix_terms(variants: &[String]) -> String {
    variants
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if i > 0 && v == "str" {
                format!("\"{v}\"")
            } else {
                format!("\"{v}\"*")
            }
        })
        .collect::<Vec<_>>()
        .join(" OR ")
}

/// Whether every query word matches a term of `name`, whole or as a prefix.
fn words_in_name(words: &[Vec<String>], name: &str) -> bool {
    let terms = index_terms(name);
    words.iter().all(|w| {
        w.iter()
            .any(|v| terms.iter().any(|t| t.starts_with(v.as_str())))
    })
}

/// A stored address coordinate in degrees.
fn degrees(row: &Row, column: usize) -> rusqlite::Result<f64> {
    Ok(row.get::<_, i64>(column)? as f64 / ADDRESS_SCALE)
}

/// Whether a found entry stays in the results: a postcode only when the user
/// typed at least three digits of it, so that "A 8" does not list every
/// postcode starting with 8 in a town starting with A.
fn postcode_wanted(raw: &RawHit, words: &[Vec<String>]) -> bool {
    if raw.kind != Kind::Place.code() || raw.subtype.as_deref() != Some(POSTCODE_SUBTYPE) {
        return true;
    }
    let name = normalize(&raw.name);
    words.iter().flatten().any(|v| {
        v.len() >= 3 && v.bytes().all(|b| b.is_ascii_digit()) && name.starts_with(v.as_str())
    })
}

/// The [`Hit::match_rank`] of a found entry: a postcode typed as a whole
/// word goes first, then places with every query word as a whole word.
fn match_rank(raw: &RawHit, whole_word_places: &HashSet<i64>, words: &[Vec<String>]) -> u8 {
    if raw.kind == Kind::Place.code()
        && raw.subtype.as_deref() == Some(POSTCODE_SUBTYPE)
        && is_typed_whole(&raw.name, words)
    {
        0
    } else if whole_word_places.contains(&raw.id) {
        place_rank(raw.subtype.as_deref())
    } else {
        OTHER_RANK
    }
}

/// Whether the words of `name` stand one after another among the query words.
fn is_typed_whole(name: &str, words: &[Vec<String>]) -> bool {
    let name = normalize(name);
    let name: Vec<&str> = name.split_whitespace().collect();
    !name.is_empty()
        && words.windows(name.len()).any(|w| {
            w.iter()
                .zip(&name)
                .all(|(variants, part)| variants.iter().any(|v| v == part))
        })
}

fn place_rank(subtype: Option<&str>) -> u8 {
    match subtype {
        Some("city") => 0,
        Some("town") => 1,
        Some("village") => 2,
        Some("part") => 3,
        _ => 4,
    }
}

fn hit(row: &Row, near: Option<(f64, f64)>) -> rusqlite::Result<RawHit> {
    let lat: f64 = row.get(5)?;
    let lon: f64 = row.get(6)?;
    Ok(RawHit {
        kind: row.get(0)?,
        category: row.get(1)?,
        subtype: row.get(2)?,
        name: row.get(3)?,
        town: row.get(4)?,
        lat,
        lon,
        distance_m: near.map_or(0.0, |n| haversine_m(n, (lat, lon))),
        has_distance: near.is_some(),
        match_rank: OTHER_RANK,
        id: row.get(7)?,
    })
}

fn finish_hit(raw: RawHit) -> Result<Hit, SearchError> {
    let kind = Kind::from_code(raw.kind)
        .ok_or_else(|| SearchError::Corrupt(format!("unknown kind {}", raw.kind)))?;
    let category = match raw.category {
        None => None,
        Some(code) => Some(
            Category::from_code(code)
                .ok_or_else(|| SearchError::Corrupt(format!("unknown category {code}")))?,
        ),
    };
    Ok(Hit {
        kind,
        category,
        subtype: raw.subtype,
        name: raw.name,
        town: raw.town,
        lat: raw.lat,
        lon: raw.lon,
        distance_m: raw.has_distance.then_some(raw.distance_m),
        match_rank: raw.match_rank,
        id: raw.id,
        asked_number: None,
        town_named: false,
    })
}

/// Metres between two `(lat, lon)` points on the earth.
#[must_use]
pub fn haversine_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (lat1, lat2) = (a.0.to_radians(), b.0.to_radians());
    let dlat = lat2 - lat1;
    let dlon = (b.1 - a.1).to_radians();
    let h = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_M * h.sqrt().min(1.0).asin()
}

/// `file:` URI with the characters that are special in a URI escaped.
fn uri(path: &Path) -> String {
    let mut out = String::from("file:");
    for c in path.to_string_lossy().chars() {
        match c {
            '%' => out.push_str("%25"),
            '?' => out.push_str("%3F"),
            '#' => out.push_str("%23"),
            _ => out.push(c),
        }
    }
    out.push_str("?immutable=1");
    out
}
