//! HEIC/HEIF pictures made of tiles, as iPhones write them. ffmpeg decodes the
//! tiles but does not put them together; taken alone, a tile would pass for the
//! whole picture.
//!
//! ffprobe tells where the tiles go. It does not tell how the whole picture is
//! turned or mirrored (only for pictures without tiles), so that and the kind
//! of the main picture are read from the file itself (ISO/IEC 23008-12).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::{Failed, Format, Tools, read_from, run_while};

/// The description of the pictures is a few kilobytes; more is not believed.
const MAX_META_BYTES: u64 = 16 * 1024 * 1024;

type Kind = [u8; 4];

/// A change to be made to the decoded picture.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Transform {
    /// Turned by this many quarters counter-clockwise.
    Turn(u8),
    /// Top and bottom exchanged.
    FlipVertical,
    /// Left and right exchanged.
    FlipHorizontal,
}

impl Transform {
    fn filters(self) -> &'static [&'static str] {
        match self {
            Transform::Turn(1) => &["transpose=cclock"],
            Transform::Turn(2) => &["hflip", "vflip"],
            Transform::Turn(3) => &["transpose=clock"],
            Transform::Turn(_) => &[],
            Transform::FlipVertical => &["vflip"],
            Transform::FlipHorizontal => &["hflip"],
        }
    }
}

/// Reads big-endian numbers and boxes; `None` past the end.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (head, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(head)
    }

    /// A number of `count` (at most 8) bytes.
    fn number(&mut self, count: usize) -> Option<u64> {
        let bytes = self.take(count)?;
        Some(bytes.iter().fold(0, |n, b| (n << 8) | u64::from(*b)))
    }

    fn id(&mut self, long: bool) -> Option<u32> {
        u32::try_from(self.number(if long { 4 } else { 2 })?).ok()
    }

    /// Version and flags at the start of many boxes.
    fn version(&mut self) -> Option<(u64, u64)> {
        Some((self.number(1)?, self.number(3)?))
    }

    /// The boxes up to the end; `None` if one of them is cut off.
    fn boxes(mut self) -> Option<Vec<(Kind, &'a [u8])>> {
        let mut found = Vec::new();
        while !self.0.is_empty() {
            let size = self.number(4)?;
            let kind = Kind::try_from(self.take(4)?).ok()?;
            let body = match size {
                0 => self.0.len(),
                1 => usize::try_from(self.number(8)?.checked_sub(16)?).ok()?,
                _ => usize::try_from(size.checked_sub(8)?).ok()?,
            };
            found.push((kind, self.take(body)?));
        }
        Some(found)
    }
}

/// From the body of an `iref` box, the first of the items each derived one is
/// made of; `None` if it is damaged.
fn first_sources(mut body: Bytes<'_>) -> Option<HashMap<u32, u32>> {
    let (version, _) = body.version()?;
    let mut first_sources = HashMap::new();
    for (kind, body) in body.boxes()? {
        if &kind != b"dimg" {
            continue;
        }
        let mut body = Bytes(body);
        let from = body.id(version > 0)?;
        if body.number(2)? > 0 {
            first_sources.insert(from, body.id(version > 0)?);
        }
    }
    Some(first_sources)
}

/// What a file says about its pictures ("items").
#[derive(Default)]
struct Items {
    primary: u32,
    kinds: HashMap<u32, Kind>,
    properties: Vec<(Kind, Vec<u8>)>,
    /// The properties of each item in their order: whether a reader must know
    /// it, and its place in `properties`, from 1.
    own: HashMap<u32, Vec<(bool, usize)>>,
    /// The first of the items each derived one is made of.
    first_source: HashMap<u32, u32>,
}

impl Items {
    /// `meta` is the body of the box of that name.
    fn parse(meta: &[u8]) -> Option<Self> {
        let mut items = Items::default();
        let mut meta = Bytes(meta);
        meta.version()?;
        for (kind, body) in meta.boxes()? {
            let mut body = Bytes(body);
            match &kind {
                b"pitm" => {
                    let (version, _) = body.version()?;
                    items.primary = body.id(version > 0)?;
                }
                b"iinf" => {
                    let (version, _) = body.version()?;
                    body.take(if version == 0 { 2 } else { 4 })?;
                    for (kind, entry) in body.boxes()? {
                        let mut entry = Bytes(entry);
                        let (version, _) = entry.version()?;
                        if &kind != b"infe" || version < 2 {
                            continue;
                        }
                        let id = entry.id(version > 2)?;
                        entry.take(2)?;
                        items.kinds.insert(id, Kind::try_from(entry.take(4)?).ok()?);
                    }
                }
                b"iprp" => {
                    for (kind, body) in body.boxes()? {
                        match &kind {
                            b"ipco" => {
                                let all = Bytes(body).boxes()?.into_iter();
                                items
                                    .properties
                                    .extend(all.map(|(kind, body)| (kind, body.to_vec())));
                            }
                            b"ipma" => items.parse_associations(Bytes(body))?,
                            _ => {}
                        }
                    }
                }
                // Only for the profile: damaged ones are as none.
                b"iref" => items.first_source = first_sources(body).unwrap_or_default(),
                _ => {}
            }
        }
        Some(items)
    }

    /// The colour profile of the main picture, or of its first tile.
    fn profile(&self) -> Option<Vec<u8>> {
        let of = |item: &u32| {
            self.own.get(item)?.iter().find_map(|&(_, place)| {
                let (kind, body) = self.properties.get(place.checked_sub(1)?)?;
                // The other kind of `colr` has numbers, no profile.
                let profile = body
                    .strip_prefix(b"prof")
                    .or_else(|| body.strip_prefix(b"rICC"));
                profile.filter(|_| kind == b"colr").map(<[u8]>::to_vec)
            })
        };
        of(&self.primary).or_else(|| of(self.first_source.get(&self.primary)?))
    }

    fn parse_associations(&mut self, mut body: Bytes<'_>) -> Option<()> {
        let (version, flags) = body.version()?;
        let wide = flags & 1 == 1;
        for _ in 0..body.number(4)? {
            let item = body.id(version > 0)?;
            for _ in 0..body.number(1)? {
                let value = body.number(if wide { 2 } else { 1 })?;
                let essential = if wide { 0x8000 } else { 0x80 };
                let place = usize::try_from(value & (essential - 1)).ok()?;
                let list = self.own.entry(item).or_default();
                list.push((value & essential != 0, place));
            }
        }
        Some(())
    }

    /// How an item is turned and mirrored, in this order. An error if it has a
    /// property that changes the picture in another way or that must be known
    /// to show it and is not.
    fn transforms(&self, item: u32) -> Result<Vec<Transform>, String> {
        let mut transforms = Vec::new();
        for &(essential, place) in self.own.get(&item).map_or(&[][..], Vec::as_slice) {
            if place == 0 {
                continue;
            }
            let (kind, body) = self
                .properties
                .get(place - 1)
                .ok_or("a property of the picture is missing")?;
            let value = body.first().copied();
            match (kind, value) {
                (b"irot", Some(value)) => transforms.push(Transform::Turn(value & 3)),
                (b"imir", Some(value)) if value & 1 == 0 => {
                    transforms.push(Transform::FlipVertical);
                }
                (b"imir", Some(_)) => transforms.push(Transform::FlipHorizontal),
                (b"ispe" | b"pixi" | b"colr" | b"pasp" | b"hvcC" | b"av1C" | b"avcC", _) => {}
                (b"irot" | b"imir" | b"clap", _) => {
                    return Err(format!("`{}` is not supported", name(kind)));
                }
                _ if essential => return Err(format!("`{}` is not supported", name(kind))),
                _ => {}
            }
        }
        Ok(transforms)
    }
}

fn name(kind: &Kind) -> String {
    String::from_utf8_lossy(kind).into_owned()
}

/// The body of the `meta` box of a HEIF file; `None` if the file is of another
/// kind or has none, so that there is no picture made of others in it.
fn read_meta(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let text = |e: std::io::Error| format!("{}: {e}", path.display());
    let mut file = File::open(path).map_err(text)?;
    let length = file.metadata().map_err(text)?.len();
    let mut at = 0;
    while at + 8 <= length {
        file.seek(SeekFrom::Start(at)).map_err(text)?;
        let mut head = [0; 16];
        file.read_exact(&mut head[..8]).map_err(text)?;
        let mut size = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        if at == 0 && &head[4..8] != b"ftyp" {
            return Ok(None);
        }
        let mut start = 8;
        if size == 0 {
            size = length - at;
        } else if size == 1 {
            file.read_exact(&mut head[8..]).map_err(text)?;
            size = Bytes(&head[8..]).number(8).unwrap_or_default();
            start = 16;
        }
        let end = at.checked_add(size).filter(|end| *end <= length);
        let Some(end) = end.filter(|_| size >= start) else {
            return Err("the file is damaged".to_owned());
        };
        if &head[4..8] == b"meta" {
            if size > MAX_META_BYTES {
                return Err("the description of the picture is too large".to_owned());
            }
            let mut body = Vec::new();
            file.take(size - start)
                .read_to_end(&mut body)
                .map_err(text)?;
            return Ok(Some(body));
        }
        at = end;
    }
    Ok(None)
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    stream_groups: Vec<Group>,
}

/// A group of streams as ffprobe shows it; only tile grids have components
/// with tiles.
#[derive(Deserialize)]
struct Group {
    #[serde(default)]
    id: String,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    components: Vec<serde_json::Value>,
    #[serde(default)]
    streams: Vec<Stream>,
}

#[derive(Deserialize)]
struct Grid {
    coded_width: u64,
    coded_height: u64,
    horizontal_offset: u64,
    vertical_offset: u64,
    width: u64,
    height: u64,
    subcomponents: Vec<Tile>,
}

#[derive(Deserialize)]
struct Tile {
    /// The place of its stream in `Group::streams`, not `Stream::index`.
    stream_index: usize,
    tile_horizontal_offset: u64,
    tile_vertical_offset: u64,
}

#[derive(Deserialize)]
struct Stream {
    /// Its number in the file, as ffmpeg's `[0:…]` takes it.
    index: u32,
    #[serde(default)]
    id: String,
    #[serde(default)]
    width: u64,
    #[serde(default)]
    height: u64,
}

/// ffprobe writes IDs, here those of the items, as `0x7`.
fn item_id(id: &str) -> Option<u32> {
    u32::from_str_radix(id.strip_prefix("0x")?, 16).ok()
}

/// The ffmpeg filters that put the picture `items.primary` together, cut it to
/// its size and turn it upright, from the streams of input 0.
fn stitch(items: &Items, probe: &str) -> Result<String, String> {
    let probe: Probe = serde_json::from_str(probe).map_err(|e| format!("ffprobe: {e}"))?;
    let group = probe
        .stream_groups
        .into_iter()
        .find(|g| g.kind == "Tile Grid" && item_id(&g.id) == Some(items.primary))
        .ok_or("ffprobe does not show the tiles of the picture")?;
    let [grid] = <[serde_json::Value; 1]>::try_from(group.components)
        .map_err(|_| "the picture has several tile grids")?;
    let grid: Grid = serde_json::from_value(grid).map_err(|e| format!("ffprobe: {e}"))?;

    // Each tile as left, top, right and bottom edge.
    let mut tiles: Vec<[u64; 4]> = Vec::new();
    // The number in the file of each tile's stream.
    let mut streams: Vec<u32> = Vec::new();
    for tile in &grid.subcomponents {
        let stream = group.streams.get(tile.stream_index);
        let stream = stream.ok_or("a tile of the picture is missing")?;
        if streams.contains(&stream.index) {
            return Err("a tile of the picture is used twice".to_owned());
        }
        streams.push(stream.index);
        let item = item_id(&stream.id).ok_or("a tile of the picture has no ID")?;
        if !items.transforms(item)?.is_empty() {
            return Err("a tile of the picture is turned".to_owned());
        }
        let (x, y) = (tile.tile_horizontal_offset, tile.tile_vertical_offset);
        let right = x.checked_add(stream.width);
        let bottom = y.checked_add(stream.height);
        let (right, bottom) = right.zip(bottom).ok_or("a tile is too large")?;
        tiles.push([x, y, right, bottom]);
    }
    check_cover(&grid, &tiles)?;

    let inputs: String = streams.iter().map(|i| format!("[0:{i}]")).collect();
    let mut filters = Vec::new();
    if tiles.len() > 1 {
        let layout: Vec<String> = tiles.iter().map(|[x, y, ..]| format!("{x}_{y}")).collect();
        filters.push(format!(
            "xstack=inputs={}:layout={}",
            tiles.len(),
            layout.join("|")
        ));
    }
    filters.push(format!(
        "crop=w={}:h={}:x={}:y={}:exact=1",
        grid.width, grid.height, grid.horizontal_offset, grid.vertical_offset
    ));
    for transform in items.transforms(items.primary)? {
        filters.extend(transform.filters().iter().map(|f| (*f).to_owned()));
    }
    Ok(format!("{inputs}{}", filters.join(",")))
}

/// Checks that the tiles fill the coded area without a gap or an overlap, and
/// that the part to be shown lies within it.
fn check_cover(grid: &Grid, tiles: &[[u64; 4]]) -> Result<(), String> {
    let (width, height) = (grid.coded_width, grid.coded_height);
    let inside = |offset: u64, size: u64, whole: u64| {
        size > 0 && offset.checked_add(size).is_some_and(|end| end <= whole)
    };
    if !inside(grid.horizontal_offset, grid.width, width)
        || !inside(grid.vertical_offset, grid.height, height)
    {
        return Err("the tiles do not cover the whole picture".to_owned());
    }
    let mut area = 0_u128;
    for (i, [left, top, right, bottom]) in tiles.iter().enumerate() {
        let outside = *right > width || *bottom > height;
        let overlap = tiles[..i]
            .iter()
            .any(|[l, t, r, b]| left < r && l < right && top < b && t < bottom);
        if left == right || top == bottom || outside || overlap {
            return Err("the tiles do not fit together".to_owned());
        }
        area += u128::from(right - left) * u128::from(bottom - top);
    }
    if area != u128::from(width) * u128::from(height) {
        return Err("the tiles do not fill the whole picture".to_owned());
    }
    Ok(())
}

/// The ICC profile of the HEIF file at `path`, as the file says it; `None` if
/// it has none or cannot be read. ffmpeg loses it where it puts tiles together.
pub fn color_profile(path: &Path) -> Option<Vec<u8>> {
    Items::parse(&read_meta(path).ok()??)?.profile()
}

/// The ffmpeg filters that make the whole, upright picture out of the tiles of
/// the HEIC file at `path`; `None` for a picture that is not made of others,
/// of any format, which ffmpeg converts and turns by itself. An error for a
/// picture made of others in a way that is not understood.
pub fn tile_filters(
    path: &Path,
    tools: Tools<'_>,
    go_on: &dyn Fn() -> bool,
) -> Result<Option<String>, Failed> {
    let Some(meta) = read_meta(path)? else {
        return Ok(None);
    };
    let items = Items::parse(&meta).ok_or("the description of the picture is damaged")?;
    match items.kinds.get(&items.primary) {
        Some(b"grid") => {}
        Some(kind @ (b"iovl" | b"iden" | b"tmap")) => {
            return Err(format!("pictures of kind `{}` are not supported", name(kind)).into());
        }
        Some(_) => return Ok(None),
        None => return Err("the main picture is missing".into()),
    }
    let mut command = Command::new(tools.ffprobe);
    command.args(["-v", "error", "-show_stream_groups", "-of", "json"]);
    read_from(&mut command, path, Format::Heif);
    let output = run_while(&mut command, tools.limit, go_on)?;
    Ok(Some(stitch(&items, &String::from_utf8_lossy(&output))?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TOOLS;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/heic")
            .join(name)
    }

    fn items(name: &str) -> Items {
        Items::parse(&read_meta(&fixture(name)).unwrap().unwrap()).unwrap()
    }

    /// The `meta` box of a fixture with one part of it replaced.
    fn items_with(name: &str, old: &[u8], new: &[u8]) -> Items {
        assert_eq!(old.len(), new.len());
        let mut meta = read_meta(&fixture(name)).unwrap().unwrap();
        let at = meta.windows(old.len()).position(|w| w == old).unwrap();
        meta[at..at + old.len()].copy_from_slice(new);
        Items::parse(&meta).unwrap()
    }

    /// Like ffprobe's answer for a grid with the ID 7 whose tiles are at `tiles`
    /// (left, top, width, height). They are the items 1, 2, … and, the other way
    /// round, the streams …, 11, 10: their place in the group (`stream_index`)
    /// is not their number in the file (`index`).
    fn probe(shown: [u64; 4], coded: [u64; 2], tiles: &[[u64; 4]]) -> String {
        let place = |(i, t): (usize, &[u64; 4])| {
            serde_json::json!({
                "stream_index": i,
                "tile_horizontal_offset": t[0],
                "tile_vertical_offset": t[1],
            })
        };
        let stream = |(i, t): (usize, &[u64; 4])| {
            let id = format!("0x{:x}", i + 1);
            serde_json::json!({"index": 9 + tiles.len() - i, "id": id, "width": t[2], "height": t[3]})
        };
        serde_json::json!({"stream_groups": [
            {"id": "0x9", "type": "Tile Grid", "components": [], "streams": []},
            {
                "id": "0x7",
                "type": "Tile Grid",
                "components": [{
                    "coded_width": coded[0], "coded_height": coded[1],
                    "horizontal_offset": shown[0], "vertical_offset": shown[1],
                    "width": shown[2], "height": shown[3],
                    "subcomponents": tiles.iter().enumerate().map(place).collect::<Vec<_>>(),
                }],
                "streams": tiles.iter().enumerate().map(stream).collect::<Vec<_>>(),
            },
        ]})
        .to_string()
    }

    #[test]
    fn transforms_keep_their_order() {
        use Transform::{FlipHorizontal, FlipVertical, Turn};
        let of = |name: &str| {
            let items = items(name);
            assert_eq!(items.kinds[&items.primary], *b"grid");
            items.transforms(items.primary).unwrap()
        };
        assert_eq!(of("tiled.heic"), []);
        assert_eq!(of("tiled-rotated.heic"), [Turn(3)]);
        assert_eq!(of("tiled-odd-size.heic"), [FlipVertical]);
        assert_eq!(of("tiled-rotated-mirrored.heic"), [Turn(1), FlipHorizontal]);
        assert_eq!(of("tiled-mirrored-rotated.heic"), [FlipHorizontal, Turn(1)]);
    }

    #[test]
    fn unknown_changes_to_the_picture_are_refused() {
        // `clap` cuts; `what` is marked as one that must be known.
        for kind in [b"clap", b"what"] {
            let items = items_with("tiled-rotated.heic", b"irot", kind);
            assert!(items.transforms(items.primary).is_err());
        }
        // Tile 1 has the turn of the whole picture instead of its size.
        let items = items_with(
            "tiled-rotated.heic",
            &[0, 1, 2, 0x81, 2],
            &[0, 1, 2, 0x81, 6],
        );
        let all = [[0, 0, 64, 64], [64, 0, 64, 64]];
        let error = stitch(&items, &probe([0, 0, 128, 64], [128, 64], &all)).unwrap_err();
        assert!(error.contains("turned"), "{error}");
    }

    #[test]
    fn grids_are_put_together_only_without_gaps() {
        let items = items("tiled.heic");
        // Tiles of different sizes, and a part cut off on every side.
        let uneven = [
            [0, 0, 100, 60],
            [100, 0, 30, 60],
            [0, 60, 100, 8],
            [100, 60, 30, 8],
        ];
        assert_eq!(
            stitch(&items, &probe([2, 4, 120, 50], [130, 68], &uneven)).unwrap(),
            "[0:13][0:12][0:11][0:10]xstack=inputs=4:layout=0_0|100_0|0_60|100_60,\
             crop=w=120:h=50:x=2:y=4:exact=1"
        );
        // A single tile has nothing to be stacked with.
        assert_eq!(
            stitch(&items, &probe([0, 0, 60, 50], [64, 64], &[[0, 0, 64, 64]])).unwrap(),
            "[0:10]crop=w=60:h=50:x=0:y=0:exact=1"
        );
        let two = [[0, 0, 64, 64], [64, 0, 64, 64]];
        for (shown, coded, tiles) in [
            ([0, 0, 129, 64], [128, 64], &two[..]),
            ([1, 0, 128, 64], [128, 64], &two),
            ([0, 0, 0, 64], [128, 64], &two),
            ([0, 0, 128, 64], [128, 65], &two),
            ([0, 0, 64, 64], [128, 64], &two[..1]),
            ([0, 0, 64, 64], [64, 64], &two),
            ([0, 0, 64, 64], [128, 64], &[[0, 0, 64, 64], [0, 0, 64, 64]]),
            ([0, 0, 64, 64], [128, 64], &[]),
            ([u64::MAX, 0, 64, 64], [128, 64], &two),
            ([0, 0, 64, 64], [128, 64], &[[u64::MAX, 0, 64, 64]]),
        ] {
            let made = stitch(&items, &probe(shown, coded, tiles));
            assert!(made.is_err(), "{shown:?} {coded:?} {tiles:?}: {made:?}");
        }
        assert!(stitch(&items, "{}").is_err());
        assert!(stitch(&items, "").is_err());
    }

    /// What says where the tiles are must name each stream of the group once.
    #[test]
    fn each_tile_has_a_stream_of_its_own() {
        let items = items("tiled.heic");
        let all = [[0, 0, 64, 64], [64, 0, 64, 64]];
        let good = probe([0, 0, 128, 64], [128, 64], &all);
        // `key` of entry `at` in a list of the grid's group, set to `value`.
        let with = |list: &str, at: usize, key: &str, value: serde_json::Value| {
            let mut answer: serde_json::Value = serde_json::from_str(&good).unwrap();
            let group = &mut answer["stream_groups"][1];
            let list = group.pointer_mut(list).unwrap();
            list[at][key] = value;
            stitch(&items, &answer.to_string())
        };
        let (places, streams) = ("/components/0/subcomponents", "/streams");
        assert!(with(places, 1, "stream_index", 1.into()).is_ok());
        for (list, at, key, value, reason) in [
            // Outside the group, also where a stream of the file has that number.
            (places, 1, "stream_index", 2, "missing"),
            (places, 1, "stream_index", 10, "missing"),
            (places, 0, "stream_index", u32::MAX, "missing"),
            // Twice, by its place and by its number in the file.
            (places, 1, "stream_index", 0, "twice"),
            (places, 0, "stream_index", 1, "twice"),
            (streams, 1, "index", 11, "twice"),
        ] {
            let error = with(list, at, key, value.into()).unwrap_err();
            assert!(error.contains(reason), "{list} {at} {key} {value}: {error}");
        }
        assert!(with(places, 0, "stream_index", (-1).into()).is_err());
    }

    /// The references only lead to a profile; a picture must not fail for them.
    #[test]
    fn damaged_references_are_as_none() {
        let boxed = |kind: &[u8], body: &[u8]| {
            let size = u32::try_from(body.len() + 8).unwrap().to_be_bytes();
            [&size[..], kind, body].concat()
        };
        for iref in [
            // Cut off before the version, a box longer than what holds it, and
            // a reference without the items it names.
            vec![0, 0],
            vec![0, 0, 0, 0, 0, 0, 0, 99, b'd', b'i', b'm', b'g'],
            [vec![0; 4], boxed(b"dimg", &[0, 7, 0, 1])].concat(),
        ] {
            let meta = [
                vec![0; 4],
                boxed(b"pitm", &[0, 0, 0, 0, 0, 7]),
                boxed(b"iref", &iref),
            ]
            .concat();
            let items = Items::parse(&meta).expect("the rest is read");
            assert_eq!((items.primary, items.profile()), (7, None), "{iref:?}");
        }
    }

    #[test]
    fn the_profile_is_that_of_the_picture_or_of_its_first_tile() {
        let boxed = |kind: &[u8], body: &[u8]| {
            let size = u32::try_from(body.len() + 8).unwrap().to_be_bytes();
            [&size[..], kind, body].concat()
        };
        // Item 7 is made of the items 1 and 2; property 1 is a profile,
        // property 2 one of numbers only. `of` has property `place`.
        let meta = |of: u8, place: u8| {
            let ipco = [
                boxed(b"colr", b"profTHE PROFILE"),
                boxed(b"colr", b"nclx\0\x0c\0\x0d\0\x01\x80"),
            ];
            let ipma = [&[0; 4][..], &1_u32.to_be_bytes(), &[0, of, 1, place]].concat();
            let iprp = [boxed(b"ipco", &ipco.concat()), boxed(b"ipma", &ipma)];
            let dimg = boxed(b"dimg", &[0, 7, 0, 2, 0, 1, 0, 2]);
            [
                vec![0; 4],
                boxed(b"pitm", &[0, 0, 0, 0, 0, 7]),
                boxed(b"iref", &[&[0; 4][..], &dimg].concat()),
                boxed(b"iprp", &iprp.concat()),
            ]
            .concat()
        };
        let of = |item, place| Items::parse(&meta(item, place)).unwrap().profile();
        let found = Some(b"THE PROFILE".to_vec());
        assert_eq!(of(7, 1), found);
        assert_eq!(of(1, 1), found);
        // Another tile, numbers instead of a profile, a property that is not there.
        assert_eq!(of(2, 1), None);
        assert_eq!(of(7, 2), None);
        assert_eq!(of(7, 3), None);
        assert_eq!(color_profile(&fixture("tiled.heic")), None);
    }

    /// Only the main picture counts, not a grid of another one.
    #[test]
    fn other_kinds_of_pictures() {
        let dir = std::env::temp_dir().join(format!("picture-tools-heif-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("changed.heic");
        let ask = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            let tools = Tools {
                ffprobe: "no-such-ffprobe-binary",
                ..TOOLS
            };
            tile_filters(&path, tools, &|| true).map_err(|e| e.to_string())
        };
        // Not a HEIF file, and one without a picture made of others.
        assert_eq!(ask(b"\xFF\xD8\xFF\xE0 a JPEG picture"), Ok(None));
        assert_eq!(ask(b""), Ok(None));
        let single = std::fs::read(fixture("single-rotated.heic")).unwrap();
        assert_eq!(ask(&single), Ok(None));
        // Without ffprobe a grid is an error.
        let tiled = std::fs::read(fixture("tiled.heic")).unwrap();
        assert!(ask(&tiled).unwrap_err().contains("ffprobe"));
        // An overlay of pictures is no grid and not supported.
        let at = tiled.windows(4).position(|w| w == b"grid").unwrap();
        let mut overlay = tiled.clone();
        overlay[at..at + 4].copy_from_slice(b"iovl");
        assert!(ask(&overlay).unwrap_err().contains("iovl"));
        // Cut off within the description it is an error, not a picture without
        // tiles; changed anywhere, it never panics.
        let meta = tiled.windows(4).position(|w| w == b"meta").unwrap();
        let end = tiled.windows(4).position(|w| w == b"mdat").unwrap() - 4;
        for at in meta + 4..end {
            assert!(ask(&tiled[..at]).is_err(), "{at}");
        }
        for at in 0..end {
            let mut changed = tiled.clone();
            changed[at] = !changed[at];
            let _ = ask(&changed);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
