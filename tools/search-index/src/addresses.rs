//! Assigning house numbers to the streets and places they belong to.

use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU32;

use core_search::{normalize, number_key};

use crate::streets::{METRES_PER_DEGREE, find};
use crate::towns::distance_m;

/// How near a house must be to a street of its name (metres), and how near
/// houses of one `addr:place` must be to belong together.
const STREET_RANGE: f64 = 500.0;
/// How near the place of `addr:place` must be (metres).
const PLACE_RANGE: f64 = 5_000.0;

/// A house number as found in the data.
pub struct RawAddress {
    /// `addr:street`.
    pub street: Option<String>,
    /// `addr:place`.
    pub place: Option<String>,
    /// `addr:postcode`, interned.
    pub postcode: Option<NonZeroU32>,
    /// `addr:city`, interned.
    pub city: Option<NonZeroU32>,
    /// The number as written.
    pub shown: String,
    pub lat: f64,
    pub lon: f64,
}

/// Size of the cells in which dropped addresses count once (metres).
const DROPPED_CELL: f64 = 500.0;

impl RawAddress {
    /// What makes a dropped address the same house as another: the street or
    /// place name, the number and roughly the position, so that a house node
    /// and its building count once.
    pub fn dropped_key(&self) -> (String, String, i64, i64) {
        let cell = DROPPED_CELL / METRES_PER_DEGREE;
        let name = self
            .street
            .as_deref()
            .or(self.place.as_deref())
            .map(normalize)
            .unwrap_or_default();
        (
            name,
            number_key(&self.shown),
            (self.lat / cell).floor() as i64,
            (self.lon / cell).floor() as i64,
        )
    }
}

/// Where an address goes.
pub enum Owner {
    /// The id of an existing street or place entry.
    Entry(i64),
    /// Index into the groups returned with the assignment.
    Group(usize),
    Dropped,
}

/// Houses around one `addr:place` name that have no place entry.
pub struct Group {
    /// The name as written by the first house.
    pub name: String,
    /// Where the group lies: the house closest to the mean of all.
    pub lat: f64,
    pub lon: f64,
}

/// A position, `(lat, lon)`.
type Point = (f64, f64);

/// Points by grid cell, cells wide enough that the 3x3 cells around a point
/// hold everything within `range` metres.
struct Grid<T> {
    lat_cell: f64,
    lon_cell: f64,
    cells: HashMap<(i64, i64), Vec<(T, Point)>>,
}

impl<T: Copy> Grid<T> {
    fn new(range: f64, max_lat: f64) -> Self {
        let lat_cell = range / METRES_PER_DEGREE;
        // A degree of longitude is shortest at the highest latitude.
        let lon_cell = lat_cell / max_lat.abs().min(89.0).to_radians().cos();
        Self {
            lat_cell,
            lon_cell,
            cells: HashMap::new(),
        }
    }

    fn cell(&self, (lat, lon): (f64, f64)) -> (i64, i64) {
        (
            (lat / self.lat_cell).floor() as i64,
            (lon / self.lon_cell).floor() as i64,
        )
    }

    fn insert(&mut self, item: T, at: (f64, f64)) {
        let cell = self.cell(at);
        self.cells.entry(cell).or_default().push((item, at));
    }

    /// The items within `range` metres of `at` with their distance.
    fn within(&self, at: (f64, f64), range: f64) -> impl Iterator<Item = (T, f64)> + '_ {
        let (row, col) = self.cell(at);
        (row - 1..=row + 1)
            .flat_map(move |r| (col - 1..=col + 1).map(move |c| (r, c)))
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .filter_map(move |&(item, p)| {
                let d = distance_m(at.0, at.1, p.0, p.1);
                (d <= range).then_some((item, d))
            })
    }

    fn nearest(&self, at: (f64, f64), range: f64) -> Option<T> {
        self.within(at, range)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(item, _)| item)
    }
}

/// The streets and places addresses can belong to.
pub struct Owners {
    max_lat: f64,
    /// Street corners by normalised name.
    streets: HashMap<String, Grid<i64>>,
    /// Places by normalised name: id and position.
    places: HashMap<String, Vec<(i64, Point)>>,
}

impl Owners {
    /// `max_lat` is the highest absolute latitude of anything that is added.
    pub fn new(max_lat: f64) -> Self {
        Self {
            max_lat,
            streets: HashMap::new(),
            places: HashMap::new(),
        }
    }

    pub fn add_place(&mut self, id: i64, name: &str, at: (f64, f64)) {
        self.places
            .entry(normalize(name))
            .or_default()
            .push((id, at));
    }

    pub fn add_street(&mut self, id: i64, name: &str, corners: &[(f64, f64)]) {
        let max_lat = self.max_lat;
        let grid = self
            .streets
            .entry(normalize(name))
            .or_insert_with(|| Grid::new(STREET_RANGE, max_lat));
        for &corner in corners {
            grid.insert(id, corner);
        }
    }

    /// Where each address goes, in the order of `addresses`, and the groups
    /// that need an entry of their own.
    pub fn assign(&self, addresses: &[RawAddress]) -> (Vec<Owner>, Vec<Group>) {
        let mut owners: Vec<Owner> = Vec::with_capacity(addresses.len());
        // Addresses that only have an `addr:place` nobody knows, by name.
        let mut unplaced: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, a) in addresses.iter().enumerate() {
            let at = (a.lat, a.lon);
            let street = a
                .street
                .as_deref()
                .and_then(|s| self.streets.get(&normalize(s)))
                .and_then(|grid| grid.nearest(at, STREET_RANGE));
            if let Some(id) = street {
                owners.push(Owner::Entry(id));
                continue;
            }
            let place = a.place.as_deref().filter(|p| !normalize(p).is_empty());
            let Some(place) = place else {
                owners.push(Owner::Dropped);
                continue;
            };
            let key = normalize(place);
            let known = self.places.get(&key).and_then(|list| {
                list.iter()
                    .map(|&(id, p)| (id, distance_m(a.lat, a.lon, p.0, p.1)))
                    .filter(|&(_, d)| d <= PLACE_RANGE)
                    .min_by(|x, y| x.1.total_cmp(&y.1))
            });
            if let Some((id, _)) = known {
                owners.push(Owner::Entry(id));
            } else {
                owners.push(Owner::Dropped);
                unplaced.entry(key).or_default().push(index);
            }
        }

        // In a fixed order, so that the same input gives the same file.
        let mut unplaced: Vec<(String, Vec<usize>)> = unplaced.into_iter().collect();
        unplaced.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        let mut groups = Vec::new();
        for (_, members) in unplaced {
            for group in self.connected(addresses, &members) {
                let (lat, lon) = on_group(addresses, &group);
                let name = addresses[group[0]].place.clone().unwrap_or_default();
                for &index in &group {
                    owners[index] = Owner::Group(groups.len());
                }
                groups.push(Group { name, lat, lon });
            }
        }
        (owners, groups)
    }

    /// `members` split into groups of houses at most [`STREET_RANGE`] apart,
    /// directly or through other houses.
    fn connected(&self, addresses: &[RawAddress], members: &[usize]) -> Vec<Vec<usize>> {
        connect(addresses, members, STREET_RANGE, self.max_lat)
    }
}

/// `members` split into groups of houses at most `range` metres apart,
/// directly or through other houses. Groups are ordered by their first member.
fn connect(
    addresses: &[RawAddress],
    members: &[usize],
    range: f64,
    max_lat: f64,
) -> Vec<Vec<usize>> {
    let mut grid: Grid<usize> = Grid::new(range, max_lat);
    let mut parent: Vec<usize> = (0..members.len()).collect();
    for (n, &index) in members.iter().enumerate() {
        let at = (addresses[index].lat, addresses[index].lon);
        for (other, _) in grid.within(at, range) {
            let (a, b) = (find(&mut parent, n), find(&mut parent, other));
            parent[a] = b;
        }
        grid.insert(n, at);
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (n, &index) in members.iter().enumerate() {
        groups.entry(find(&mut parent, n)).or_default().push(index);
    }
    let mut groups: Vec<Vec<usize>> = groups.into_values().collect();
    // Members are in input order, so the first is the smallest index.
    groups.sort_unstable_by_key(|g| g[0]);
    groups
}

/// How far apart houses of one postcode may be to count as one area (metres).
const POSTCODE_RANGE: f64 = 10_000.0;

/// The houses of one postcode in one area.
pub struct PostcodeGroup {
    /// The postcode as written.
    pub code: String,
    /// The most frequent `addr:city` of the houses, if any has one.
    pub city: Option<String>,
    /// The house closest to the mean of all.
    pub lat: f64,
    pub lon: f64,
}

/// Text shared by many addresses, stored once.
#[derive(Default)]
pub struct Interner {
    ids: HashMap<String, NonZeroU32>,
    texts: Vec<String>,
}

impl Interner {
    /// Ids start at 1.
    pub fn intern(&mut self, text: &str) -> NonZeroU32 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        self.texts.push(text.to_string());
        let id = NonZeroU32::new(self.texts.len() as u32).unwrap_or(NonZeroU32::MIN);
        self.ids.insert(text.to_string(), id);
        id
    }

    fn get(&self, id: NonZeroU32) -> &str {
        &self.texts[id.get() as usize - 1]
    }
}

/// The postcodes of a raw `addr:postcode` value: it is split at `;` and `,`,
/// and a part counts when, after removing a country prefix such as "D-" and
/// any town name after a leading 4 or 5 digit code, it has 3 to 10
/// characters, at least 3 digits and no range dash.
pub fn postcode_parts(raw: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    for part in raw.split([';', ',']) {
        let mut part = part.trim();
        for prefix in ["D-", "A-", "I-", "CH-"] {
            if part.len() > prefix.len()
                && part
                    .get(..prefix.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
            {
                part = part[prefix.len()..].trim_start();
                break;
            }
        }
        let digits = part.bytes().take_while(u8::is_ascii_digit).count();
        let rest = &part[digits..];
        if (4..=5).contains(&digits)
            && rest.starts_with(char::is_whitespace)
            && rest.chars().all(|c| c.is_alphabetic() || c.is_whitespace())
        {
            part = &part[..digits];
        }
        let wanted = part.len() <= 10
            && !part.contains('-')
            && part.bytes().filter(u8::is_ascii_digit).count() >= 3;
        if wanted && !parts.iter().any(|p| p == part) {
            parts.push(part.to_string());
        }
    }
    parts
}

/// Houses this close count as one point when postcode areas are found
/// (metres), which keeps dense postcodes cheap.
const POSTCODE_THIN: f64 = 1_000.0;

/// The areas of each postcode, in order of postcode and then of first house.
/// Every address counts, whatever became of it otherwise. Areas are found
/// from one house per [`POSTCODE_THIN`] cell, so the range is exact to
/// about that much.
pub fn postcode_groups(
    addresses: &[RawAddress],
    texts: &Interner,
    max_lat: f64,
) -> Vec<PostcodeGroup> {
    let mut by_code: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    // Many addresses share a raw value; parse each once.
    let mut parsed: HashMap<NonZeroU32, Vec<String>> = HashMap::new();
    for (index, a) in addresses.iter().enumerate() {
        if let Some(raw) = a.postcode {
            let codes = parsed
                .entry(raw)
                .or_insert_with(|| postcode_parts(texts.get(raw)));
            for code in codes.iter() {
                by_code.entry(code.clone()).or_default().push(index);
            }
        }
    }
    let lat_cell = POSTCODE_THIN / METRES_PER_DEGREE;
    let lon_cell = lat_cell / max_lat.abs().min(89.0).to_radians().cos();
    let mut result = Vec::new();
    for (code, members) in by_code {
        // The first house of each cell stands for all houses of the cell.
        let mut cells: HashMap<(i64, i64), usize> = HashMap::new();
        let mut reps: Vec<usize> = Vec::new();
        let mut rep_of: Vec<usize> = Vec::with_capacity(members.len());
        for &i in &members {
            let key = (
                (addresses[i].lat / lat_cell).floor() as i64,
                (addresses[i].lon / lon_cell).floor() as i64,
            );
            let rep = *cells.entry(key).or_insert_with(|| {
                reps.push(i);
                reps.len() - 1
            });
            rep_of.push(rep);
        }
        let groups = connect(addresses, &reps, POSTCODE_RANGE, max_lat);
        let mut group_of = vec![0; reps.len()];
        let position: HashMap<usize, usize> =
            reps.iter().enumerate().map(|(n, &i)| (i, n)).collect();
        for (g, group) in groups.iter().enumerate() {
            for i in group {
                group_of[position[i]] = g;
            }
        }
        let mut houses: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
        for (&i, &rep) in members.iter().zip(&rep_of) {
            houses[group_of[rep]].push(i);
        }
        for group in houses {
            let mut cities: BTreeMap<&str, usize> = BTreeMap::new();
            for &i in &group {
                if let Some(city) = addresses[i].city {
                    *cities.entry(texts.get(city)).or_default() += 1;
                }
            }
            // Most frequent; the first by name if equal.
            let city = cities
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                .map(|(city, _)| (*city).to_string());
            let (lat, lon) = on_group(addresses, &group);
            result.push(PostcodeGroup {
                code: code.clone(),
                city,
                lat,
                lon,
            });
        }
    }
    result
}

/// The house closest to the mean of the group.
fn on_group(addresses: &[RawAddress], group: &[usize]) -> (f64, f64) {
    let n = group.len() as f64;
    let lat = group.iter().map(|&i| addresses[i].lat).sum::<f64>() / n;
    let lon = group.iter().map(|&i| addresses[i].lon).sum::<f64>() / n;
    group
        .iter()
        .map(|&i| (addresses[i].lat, addresses[i].lon))
        .min_by(|a, b| distance_m(lat, lon, a.0, a.1).total_cmp(&distance_m(lat, lon, b.0, b.1)))
        .unwrap_or((lat, lon))
}
