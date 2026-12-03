//! Writing the index at build time.

use std::path::Path;

use rusqlite::{Connection, params};

use crate::{Entry, SEARCH_FORMAT, SearchError, index_terms, number_key};

pub struct SearchWriter {
    conn: Connection,
    next_id: i64,
}

/// Positions of house numbers are stored in millionths of a degree.
pub(crate) const ADDRESS_SCALE: f64 = 1e6;

impl SearchWriter {
    /// Creates a new index file. Fails if the file already holds an index.
    pub fn create(path: &Path, osm_timestamp: Option<&str>) -> Result<Self, SearchError> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = MEMORY;
             PRAGMA synchronous = OFF;
             CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE entry (
                 id INTEGER PRIMARY KEY,
                 kind INTEGER NOT NULL,
                 category INTEGER,
                 subtype TEXT,
                 name TEXT NOT NULL,
                 town TEXT,
                 lat REAL NOT NULL,
                 lon REAL NOT NULL
             );
             CREATE VIRTUAL TABLE name_terms USING fts5(
                 name, town, content='', tokenize='unicode61 remove_diacritics 0'
             );
             CREATE TABLE address (
                 owner INTEGER NOT NULL,
                 number TEXT NOT NULL,
                 shown TEXT,
                 lat INTEGER NOT NULL,
                 lon INTEGER NOT NULL,
                 PRIMARY KEY (owner, number)
             ) WITHOUT ROWID;
             BEGIN;",
        )?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('format', ?1)",
            [SEARCH_FORMAT.to_string()],
        )?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('addresses', '1')",
            [],
        )?;
        if let Some(ts) = osm_timestamp {
            conn.execute(
                "INSERT INTO meta (key, value) VALUES ('osm_timestamp', ?1)",
                [ts],
            )?;
        }
        Ok(Self { conn, next_id: 1 })
    }

    /// Adds an entry and returns its id.
    pub fn add(&mut self, entry: &Entry) -> Result<i64, SearchError> {
        let id = self.next_id;
        self.conn
            .prepare_cached(
                "INSERT INTO entry (id, kind, category, subtype, name, town, lat, lon)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?
            .execute(params![
                id,
                entry.kind.code(),
                entry.category.map(|c| c.code()),
                entry.subtype,
                entry.name,
                entry.town,
                entry.lat,
                entry.lon,
            ])?;

        let mut terms: Vec<String> = Vec::new();
        for name in std::iter::once(&entry.name).chain(&entry.alt_names) {
            for term in index_terms(name) {
                if !terms.contains(&term) {
                    terms.push(term);
                }
            }
        }
        // An entry without a name is found by category only; its town alone
        // never makes it a match.
        if !terms.is_empty() {
            let mut town_terms: Vec<String> = Vec::new();
            for town in entry.town.iter().chain(&entry.town_names) {
                for term in index_terms(town) {
                    if !town_terms.contains(&term) {
                        town_terms.push(term);
                    }
                }
            }
            self.conn
                .prepare_cached("INSERT INTO name_terms (rowid, name, town) VALUES (?1, ?2, ?3)")?
                .execute(params![id, terms.join(" "), town_terms.join(" ")])?;
        }
        self.next_id += 1;
        Ok(id)
    }

    /// Adds a house number to the entry `owner`. `false` when the owner has
    /// that number already; the first one stays.
    ///
    /// `shown` is stored only where it differs from the number's key, and the
    /// position to a millionth of a degree (about 10 cm).
    pub fn add_address(
        &mut self,
        owner: i64,
        shown: &str,
        lat: f64,
        lon: f64,
    ) -> Result<bool, SearchError> {
        let key = number_key(shown);
        let shown = (shown != key).then_some(shown);
        let added = self
            .conn
            .prepare_cached(
                "INSERT OR IGNORE INTO address (owner, number, shown, lat, lon)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(params![owner, key, shown, scaled(lat), scaled(lon)])?;
        Ok(added == 1)
    }

    /// Commits, compacts the full-text index and the file.
    pub fn finish(self) -> Result<(), SearchError> {
        let conn = self.conn;
        conn.execute_batch(
            "COMMIT;
             CREATE INDEX entry_category_lat ON entry (category, lat);
             INSERT INTO name_terms (name_terms) VALUES ('optimize');
             VACUUM;",
        )?;
        Ok(())
    }
}

/// A coordinate in millionths of a degree.
fn scaled(degrees: f64) -> i64 {
    (degrees * ADDRESS_SCALE).round() as i64
}
