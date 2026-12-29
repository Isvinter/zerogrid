    -- Schema 1 as Base made it until December 2026. Frozen: never change it.
    -- `real_path`: without links, to find folders inside each other.
    -- `read_at`: of the last reading to the end at this path.
    CREATE TABLE folders (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL,
        path BLOB NOT NULL, real_path BLOB NOT NULL,
        state TEXT NOT NULL, read_at INTEGER,
        videos INTEGER NOT NULL DEFAULT 0, raw INTEGER NOT NULL DEFAULT 0,
        links INTEGER NOT NULL DEFAULT 0, unreadable INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE TABLE photos (
        id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, print BLOB NOT NULL,
        local_ms INTEGER, day_only INTEGER NOT NULL, lat REAL, lon REAL,
        UNIQUE (owner, print)
    ) STRICT;
    -- To see whether any owner still has a content.
    CREATE INDEX photos_by_print ON photos (print);
    -- `missing`: 0 is there, at most one of a path; 1 was not found by a reading of
    -- everything; 2 is not at its path any more, but there was no such reading since:
    -- the content may still turn up at another path. Only 1 is ever tidied.
    CREATE TABLE files (
        folder BLOB NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
        path BLOB NOT NULL, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
        photo BLOB NOT NULL REFERENCES photos (id), missing INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (folder, path, photo)
    ) STRICT;
    CREATE INDEX files_by_photo ON files (photo, missing);
    -- What the last reading to the end could not read. With size and time if it is
    -- no whole picture: then it is not read again until these change.
    CREATE TABLE unreadable (
        folder BLOB NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
        path BLOB NOT NULL, size INTEGER, mtime_ns INTEGER,
        PRIMARY KEY (folder, path)
    ) STRICT;
    CREATE TABLE labels (
        photo BLOB PRIMARY KEY NOT NULL REFERENCES photos (id) ON DELETE CASCADE,
        kind TEXT NOT NULL, people INTEGER NOT NULL, words_json TEXT NOT NULL,
        sentence TEXT NOT NULL, model TEXT NOT NULL, version INTEGER NOT NULL,
        made_at INTEGER NOT NULL
    ) STRICT;
    -- The contents of the photos of tours, which are kept elsewhere.
    CREATE TABLE tour_prints (
        media BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL,
        size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, print BLOB NOT NULL
    ) STRICT;
    CREATE INDEX tour_prints_by_print ON tour_prints (print);
