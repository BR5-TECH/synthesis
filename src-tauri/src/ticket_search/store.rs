//! The ticket store of a repository (TIX-FR-DXQJ, TIX-FR-RZLD): one SQLite
//! file, `tickets.sqlite`, in the repository store.
//!
//! It holds the tickets, the position of the sync, and one vector for each
//! passage hash. The passages themselves are not stored, because they are
//! derived from the title and the body.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension};

use crate::fs::RootFs;

/// TIX-FR-DXQJ: the file name of the store in the repository store.
pub const STORE_FILE: &str = "tickets.sqlite";

/// TIX-FR-YQRB: the store cannot be opened, read, or written.
pub const ERR_STORE_UNAVAILABLE: &str = "ticket_store_unavailable";

/// A store of another version is deleted and built again.
const SCHEMA_VERSION: &str = "1";

/// How long an open waits for another process (RMS-FR-QCVB).
const BUSY_TIMEOUT: Duration = Duration::from_millis(500);

/// One stored ticket (TIX-FR-RZLD).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredTicket {
    pub number: u64,
    pub title: String,
    pub body: String,
    /// `open` or `closed`.
    pub state: String,
    pub issue_type: Option<String>,
    pub url: String,
    /// The time of the last edit of the body, empty when it was never edited.
    pub edited_at: String,
}

/// The keys of the `meta` table.
pub mod meta {
    pub const SCHEMA: &str = "schema";
    pub const REPOSITORY: &str = "repository";
    pub const COMPLETE: &str = "complete";
    pub const SINCE: &str = "since";
    pub const LAST_PASS: &str = "last_pass";
    pub const LAST_SUCCESS: &str = "last_success";
    pub const LAST_ERROR: &str = "last_error";
    pub const RESUME_AT: &str = "resume_at";
    pub const PASS_ID: &str = "pass_id";
    pub const PASS_ACTIVE: &str = "pass_active";
    pub const PASS_CURSOR: &str = "pass_cursor";
    pub const PASS_HIGH: &str = "pass_high";
    pub const VECTOR_MODEL: &str = "vector_model";
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open the store in `dir`, creating it when absent.
    pub fn open(dir: &RootFs) -> Result<Store, String> {
        let path = dir.path().join(STORE_FILE);
        let store = Store::connect(&path)?;
        match store.meta(meta::SCHEMA)? {
            Some(version) if version == SCHEMA_VERSION => Ok(store),
            None => {
                store.set_meta(meta::SCHEMA, SCHEMA_VERSION)?;
                Ok(store)
            }
            Some(_) => {
                drop(store);
                delete(dir)?;
                let store = Store::connect(&path)?;
                store.set_meta(meta::SCHEMA, SCHEMA_VERSION)?;
                Ok(store)
            }
        }
    }

    /// Open the store only where its file exists. A read of the state or a
    /// search creates no file.
    pub fn open_existing(dir: &RootFs) -> Result<Option<Store>, String> {
        match dir.file_info(dir.path().join(STORE_FILE)) {
            Ok(_) => Store::open(dir).map(Some),
            Err(crate::fs::FsError::NotFound { .. }) => Ok(None),
            Err(_) => Err(ERR_STORE_UNAVAILABLE.to_string()),
        }
    }

    /// FSA-FR-19 exception, deliberate and narrow: SQLite owns its database
    /// file, its journal, and its locks, so it opens the path itself. The path
    /// is the one file of TIX-FR-DXQJ in the repository store, which the caller
    /// reached through the `RootFs` of that store.
    fn connect(path: &Path) -> Result<Store, String> {
        crate::embeddings::register_sqlite_vec();
        let conn = Connection::open(path).map_err(sql)?;
        conn.busy_timeout(BUSY_TIMEOUT).map_err(sql)?;
        conn.pragma_update(None, "journal_mode", "WAL").map_err(sql)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS tickets (
                 number INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 body TEXT NOT NULL,
                 state TEXT NOT NULL,
                 issue_type TEXT,
                 url TEXT NOT NULL,
                 edited_at TEXT NOT NULL,
                 seen INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS vectors (hash TEXT PRIMARY KEY, embedding BLOB NOT NULL);",
        )
        .map_err(sql)?;
        Ok(Store { conn })
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, String> {
        self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(sql)
    }

    pub fn number(&self, key: &str) -> Result<Option<i64>, String> {
        Ok(self.meta(key)?.and_then(|v| v.parse().ok()))
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), String> {
        self.conn
            .execute("INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)", [key, value])
            .map(|_| ())
            .map_err(sql)
    }

    pub fn remove_meta(&self, key: &str) -> Result<(), String> {
        self.conn.execute("DELETE FROM meta WHERE key = ?1", [key]).map(|_| ()).map_err(sql)
    }

    /// TIX-FR-ANBL: remove every ticket, every vector, and the position of the
    /// sync, before the tickets of another repository arrive.
    pub fn clear(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "DELETE FROM tickets;
                 DELETE FROM vectors;
                 DELETE FROM meta WHERE key != 'schema';",
            )
            .map_err(sql)
    }

    pub fn ticket(&self, number: u64) -> Result<Option<StoredTicket>, String> {
        self.conn
            .query_row(&format!("{SELECT_TICKET} WHERE number = ?1"), [number as i64], ticket_of)
            .optional()
            .map_err(sql)
    }

    pub fn tickets(&self) -> Result<Vec<StoredTicket>, String> {
        let mut stmt =
            self.conn.prepare(&format!("{SELECT_TICKET} ORDER BY number")).map_err(sql)?;
        let rows = stmt.query_map([], ticket_of).map_err(sql)?;
        rows.collect::<Result<_, _>>().map_err(sql)
    }

    pub fn count(&self) -> Result<u64, String> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tickets", [], |r| r.get(0))
            .map_err(sql)?;
        Ok(count.max(0) as u64)
    }

    /// Store one ticket as seen by the full pass `pass`. The result says if a
    /// stored value changed.
    pub fn upsert(&self, ticket: &StoredTicket, pass: i64) -> Result<bool, String> {
        let changed = self.ticket(ticket.number)?.as_ref() != Some(ticket);
        self.conn
            .execute(
                "INSERT OR REPLACE INTO tickets
                     (number, title, body, state, issue_type, url, edited_at, seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    ticket.number as i64,
                    ticket.title,
                    ticket.body,
                    ticket.state,
                    ticket.issue_type,
                    ticket.url,
                    ticket.edited_at,
                    pass
                ],
            )
            .map_err(sql)?;
        Ok(changed)
    }

    /// TIX-FR-UOPK: remove each ticket that the full pass `pass` did not list.
    pub fn purge_unseen(&self, pass: i64) -> Result<usize, String> {
        self.conn.execute("DELETE FROM tickets WHERE seen != ?1", [pass]).map_err(sql)
    }

    /// Of `hashes`, those with no vector.
    pub fn without_vector(&self, hashes: &[String]) -> Result<Vec<String>, String> {
        let mut stmt = self.conn.prepare("SELECT hash FROM vectors").map_err(sql)?;
        let held: HashSet<String> = stmt
            .query_map([], |r| r.get(0))
            .map_err(sql)?
            .collect::<Result<_, _>>()
            .map_err(sql)?;
        Ok(hashes.iter().filter(|h| !held.contains(*h)).cloned().collect())
    }

    pub fn put_vectors(&mut self, vectors: &[(String, Vec<f32>)]) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(sql)?;
        {
            let mut insert = tx
                .prepare("INSERT OR REPLACE INTO vectors (hash, embedding) VALUES (?1, ?2)")
                .map_err(sql)?;
            for (hash, vector) in vectors {
                insert.execute(params![hash, blob(vector)]).map_err(sql)?;
            }
        }
        tx.commit().map_err(sql)
    }

    /// TIX-FR-CFFC: remove the vectors of texts that no passage has now.
    pub fn retain_vectors(&mut self, hashes: &HashSet<String>) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(sql)?;
        {
            let held: Vec<String> = tx
                .prepare("SELECT hash FROM vectors")
                .map_err(sql)?
                .query_map([], |r| r.get(0))
                .map_err(sql)?
                .collect::<Result<_, _>>()
                .map_err(sql)?;
            let mut delete = tx.prepare("DELETE FROM vectors WHERE hash = ?1").map_err(sql)?;
            for hash in held.iter().filter(|h| !hashes.contains(*h)) {
                delete.execute([hash]).map_err(sql)?;
            }
        }
        tx.commit().map_err(sql)
    }

    pub fn clear_vectors(&self) -> Result<(), String> {
        self.conn.execute("DELETE FROM vectors", []).map(|_| ()).map_err(sql)
    }

    /// The `limit` hashes whose vectors are nearest to `query`, nearest first.
    pub fn nearest(&self, query: &[f32], limit: usize) -> Result<Vec<String>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT hash FROM vectors
                  ORDER BY vec_distance_cosine(embedding, ?1), hash LIMIT ?2",
            )
            .map_err(sql)?;
        let rows =
            stmt.query_map(params![blob(query), limit as i64], |r| r.get(0)).map_err(sql)?;
        rows.collect::<Result<_, _>>().map_err(sql)
    }
}

const SELECT_TICKET: &str =
    "SELECT number, title, body, state, issue_type, url, edited_at FROM tickets";

fn ticket_of(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredTicket> {
    Ok(StoredTicket {
        number: row.get::<_, i64>(0)?.max(0) as u64,
        title: row.get(1)?,
        body: row.get(2)?,
        state: row.get(3)?,
        issue_type: row.get(4)?,
        url: row.get(5)?,
        edited_at: row.get(6)?,
    })
}

/// A vector as the little-endian `float32` blob that `sqlite-vec` reads.
fn blob(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// The error of SQLite can hold a value of a row, so it is not passed on.
fn sql(_: rusqlite::Error) -> String {
    ERR_STORE_UNAVAILABLE.to_string()
}

/// TIX-FR-PLXI: delete the store with its journal files.
pub fn delete(dir: &RootFs) -> Result<(), String> {
    for suffix in ["", "-wal", "-shm"] {
        let target: PathBuf = dir.path().join(format!("{STORE_FILE}{suffix}"));
        match dir.access().delete_path(&target, false) {
            Ok(()) | Err(crate::fs::FsError::NotFound { .. }) => {}
            Err(_) => return Err(ERR_STORE_UNAVAILABLE.to_string()),
        }
    }
    Ok(())
}
