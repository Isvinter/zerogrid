//! Tiles that were read once.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// What a kept tile takes up beside what is on it, also one that is missing.
pub(super) const TILE_BYTES: usize = 200;

/// Zoom, column and row.
pub(super) type Tile = (u8, u32, u32);

/// What was read of tiles, up to so many bytes; then it starts anew.
pub(super) struct Kept<T> {
    most: usize,
    /// And how many they are.
    pub(super) held: Mutex<(HashMap<Tile, Arc<T>>, usize)>,
}

impl<T> Kept<T> {
    pub(super) fn new(most: usize) -> Self {
        Kept {
            most,
            held: Mutex::new((HashMap::new(), 0)),
        }
    }

    /// `bytes`: how many it takes up.
    pub(super) fn get(
        &self,
        tile: Tile,
        bytes: impl Fn(&T) -> usize,
        read: impl FnOnce() -> T,
    ) -> Arc<T> {
        let held = || self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = held().0.get(&tile) {
            return Arc::clone(known);
        }
        // Others may ask meanwhile; at worst a tile is read twice.
        let new = Arc::new(read());
        let bytes = bytes(&new) + TILE_BYTES;
        if bytes > self.most {
            return new;
        }
        let mut held = held();
        let (tiles, all) = &mut *held;
        if *all + bytes > self.most {
            tiles.clear();
            *all = 0;
        }
        if tiles.insert(tile, Arc::clone(&new)).is_none() {
            *all += bytes;
        }
        new
    }
}
