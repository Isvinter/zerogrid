//! Which photo stands where.

use super::supply::Supply;

/// The photos of a sheet, as places in the supply, in rising order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub(super) struct Group {
    count: usize,
    /// 0 where there is none.
    places: [usize; 4],
}

impl Group {
    pub const MOST: usize = 4;

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn photos(&self) -> &[usize] {
        &self.places[..self.count]
    }

    pub fn has(&self, photo: usize) -> bool {
        self.photos().contains(&photo)
    }

    /// `photo` must not be in it, and there must be room.
    pub fn with(mut self, photo: usize) -> Group {
        self.places[self.count] = photo;
        self.count += 1;
        self.places[..self.count].sort_unstable();
        self
    }

    pub fn without(self, photo: usize) -> Group {
        let left = self.photos().iter().filter(|&&other| other != photo);
        left.fold(Group::default(), |group, &photo| group.with(photo))
    }
}

/// A proposal for the whole calendar.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(super) struct Year {
    pub sheets: [Group; 12],
    pub cover: Option<usize>,
}

impl Year {
    pub fn has(&self, photo: usize) -> bool {
        self.cover == Some(photo) || self.on_sheet(photo).is_some()
    }

    /// The sheet it stands on.
    pub fn on_sheet(&self, photo: usize) -> Option<usize> {
        self.sheets.iter().position(|sheet| sheet.has(photo))
    }

    /// Whether a photo taken within a few minutes of `photo` stands.
    pub fn shows_moment_of(&self, photo: usize, supply: &Supply) -> bool {
        let photo = &supply.photos[photo];
        let on_sheets = self.sheets.iter().flat_map(Group::photos);
        let mut standing = on_sheets.chain(&self.cover);
        standing.any(|&other| supply.photos[other].same_moment(photo))
    }

    pub fn with_sheet(mut self, sheet: usize, group: Group) -> Year {
        self.sheets[sheet] = group;
        self
    }
}
