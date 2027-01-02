//! Which pictures a finished review keeps.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use uuid::Uuid;

use crate::calendar::{delete_others, keep_best};
use crate::review::Review;
use crate::review::map::is_relief;
use crate::store::PHOTOS;

/// The review with the photos it names on its pages, and for each chapter at most eight to
/// exchange them for.
pub(super) fn trimmed(review: &Review) -> Review {
    let mut review = review.clone();
    let on_pages = placed(&review);
    keep_best(&mut review.photos, &on_pages);
    review
}

/// All that have a place, also on a page that is not shown.
fn placed(review: &Review) -> HashSet<Uuid> {
    let chapters = review.chapters.iter().flat_map(|chapter| {
        let pages = chapter.pages.iter().flat_map(|page| &page.photos);
        pages.chain([&chapter.opener])
    });
    let photos = chapters.chain([&review.cover.photo, &review.numbers.photo]);
    photos.flatten().copied().collect()
}

/// Removes the copies and reliefs that neither of these names. Those that stay by mistake
/// only take room.
pub(super) fn remove_unneeded(named_in: [&Review; 2], folder: &Path) {
    let photos = named_in.iter().flat_map(|review| review.photos.keys());
    let photos: BTreeMap<Uuid, ()> = photos.map(|id| (*id, ())).collect();
    let _ = delete_others(&photos, &folder.join(PHOTOS));
    let reliefs: HashSet<&str> = named_in.into_iter().flat_map(reliefs).collect();
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let relief = name.to_str().filter(|name| is_relief(name));
        if relief.is_some_and(|name| !reliefs.contains(name)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The names of the files of its map.
pub(super) fn reliefs(review: &Review) -> impl Iterator<Item = &str> {
    let views = review.map.iter().flat_map(|map| {
        let insets = map.insets.iter().map(|(_, view)| view);
        [&map.main].into_iter().chain(insets)
    });
    views.filter_map(|view| view.relief.as_deref())
}
