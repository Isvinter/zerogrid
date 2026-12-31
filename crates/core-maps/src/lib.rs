//! Offline map regions: catalog, download, storage and tile access.

mod dark;
mod dem;
mod error;
mod fetch;
mod manifest;
pub mod mvt;
mod pmtiles;
mod sources;
mod store;
mod style;
mod writer;

pub use dark::{Appearance, RELIEF_LAYERS};
pub use dem::{DemTile, ProfilePoint, decode_dem_tile, decode_terrarium};
pub use error::MapsError;
pub use fetch::{DefaultFetcher, Fetched, Fetcher};
pub use manifest::{
    Catalog, CatalogEntry, FORMAT, Layer, ROUTING_FILE, RegionFile, RegionManifest, RoutingInfo,
    SEARCH_FILE, SearchInfo, TilePath, is_plain_name,
};
pub use pmtiles::{Archive, Header, TileType, tile_id};
pub use sources::{CATALOG_CONNECT_TIMEOUT, Offer, Offers, SourceError, read_offers};
pub use store::{
    InstalledRegion, Progress, RegionLock, RegionStore, RoutingTiles, SearchSource, Tile,
    catalog_location, fetch_document,
};
pub use style::{CONTOUR_MAX_ZOOM, Contours, StyleOptions, offline_style};
pub use writer::{ArchiveInfo, write_archive};
