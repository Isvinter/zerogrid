//! What several maps, or map and index, have of the same place.

use core_book::review::{Place, PlaceKind};
use core_search::normalize;

use super::languages::is_german_hut;
use super::metres;

/// Things of one name this near are one: neighbouring regions are of different days.
const SAME_NAME_M: f64 = 100.0;
/// Of a hut one has the house and another the entrance, and not quite the same name.
pub(super) const SAME_HUT_M: f64 = 200.0;
/// And so near whatever their names.
const SAME_SPOT_M: f64 = 10.0;

/// `near`, the nearest first, without what is there twice. The place is that of the
/// nearer one, the name that of the one with a height, but of a hut
/// a German one.
pub(super) fn each_once(near: Vec<(f64, Place)>) -> Vec<(f64, Place)> {
    let mut kept: Vec<(f64, Place)> = Vec::new();
    for (away, place) in near {
        // What is the same is about as far away.
        let before = kept.iter_mut().rev();
        let mut before = before.take_while(|(other, _)| away - other <= SAME_HUT_M);
        match before.find(|(_, other)| same(other, &place)) {
            Some((_, other)) => {
                let german = |place: &Place| is_german_hut(&place.name);
                let gives_height = other.ele.is_none() && place.ele.is_some();
                let takes_name = match place.kind {
                    PlaceKind::Hut if german(other) != german(&place) => german(&place),
                    _ => gives_height,
                };
                if gives_height {
                    other.ele = place.ele;
                }
                if takes_name {
                    other.name = place.name;
                }
            }
            None => kept.push((away, place)),
        }
    }
    kept
}

fn same(a: &Place, b: &Place) -> bool {
    if a.kind != b.kind {
        return false;
    }
    let apart = metres(a.at, b.at);
    let of_one_name = match a.kind {
        PlaceKind::Hut => apart <= SAME_HUT_M && alike(&a.name, &b.name),
        _ => apart <= SAME_NAME_M && a.name == b.name,
    };
    apart <= SAME_SPOT_M || of_one_name
}

/// Whether two names are the same but for how they are written, or one has more words to
/// it, as the name in another language.
fn alike(a: &str, b: &str) -> bool {
    let words = |name: &str| {
        let name = name.to_lowercase().replace('ä', "ae");
        let name = name.replace('ö', "oe").replace('ü', "ue");
        format!(" {} ", normalize(&name))
    };
    let (one, other) = (words(a), words(b));
    let none = |name: &str| name.trim().is_empty();
    if none(&one) || none(&other) {
        return a == b;
    }
    let whole = |name: &str| name.replace(' ', "");
    one.contains(&other) || other.contains(&one) || whole(&one) == whole(&other)
}
