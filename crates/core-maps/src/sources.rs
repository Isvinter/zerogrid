//! Reading the catalogs of several sources at once and merging them.

use std::collections::BTreeMap;
use std::thread;
use std::time::Duration;

use crate::{Catalog, CatalogEntry, Fetcher, catalog_location, fetch_document};

/// How long reading a catalog may wait for a connection. Short, so that an
/// unreachable source does not hold up the others.
pub const CATALOG_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// A region that can be installed, and where from.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub entry: CatalogEntry,
    /// The source to install it from.
    pub source: String,
}

/// A source whose catalog could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceError {
    pub source: String,
    pub reason: String,
}

/// The merged result of [`read_offers`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Offers {
    /// One offer per region id, ordered by id.
    pub regions: Vec<Offer>,
    /// The sources that failed, in the order they were given.
    pub errors: Vec<SourceError>,
}

/// Reads the catalogs of all non-empty `sources` at the same time and merges them:
/// per id the highest version; on a tie the source that comes first in `sources`.
/// Addresses are compared after trimming; each is read once.
pub fn read_offers(sources: &[&str], fetcher: &dyn Fetcher) -> Offers {
    let mut unique: Vec<&str> = Vec::new();
    for source in sources.iter().map(|s| s.trim()) {
        if !source.is_empty() && !unique.contains(&source) {
            unique.push(source);
        }
    }

    let results: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = unique
            .iter()
            .map(|&source| scope.spawn(move || read_catalog(source, fetcher)))
            .collect();
        handles
            .into_iter()
            .map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("reading the catalog failed unexpectedly".into()))
            })
            .collect()
    });

    let mut best: BTreeMap<String, Offer> = BTreeMap::new();
    let mut errors = Vec::new();
    for (&source, result) in unique.iter().zip(results) {
        match result {
            Err(reason) => errors.push(SourceError {
                source: source.to_string(),
                reason,
            }),
            Ok(catalog) => {
                for entry in catalog.regions {
                    // Versions are fixed-width date stamps, compared as strings
                    // like everywhere else in the code.
                    // Strictly greater: on a tie the earlier source stays.
                    let better = best
                        .get(&entry.id)
                        .is_none_or(|have| entry.version > have.entry.version);
                    if better {
                        best.insert(
                            entry.id.clone(),
                            Offer {
                                entry,
                                source: source.to_string(),
                            },
                        );
                    }
                }
            }
        }
    }
    Offers {
        regions: best.into_values().collect(),
        errors,
    }
}

fn read_catalog(source: &str, fetcher: &dyn Fetcher) -> Result<Catalog, String> {
    let location = catalog_location(source, "catalog.json");
    let text = fetch_document(fetcher, &location).map_err(|e| e.to_string())?;
    Catalog::parse(&text, &location).map_err(|e| e.to_string())
}
