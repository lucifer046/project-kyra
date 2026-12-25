//! Kyra's local storage, one SQLite file in `%LOCALAPPDATA%\Kyra\kyra.db`.
//!
//! Tables: `audit` (every decision the safety gate made), `undo` (how to put things back) and
//! `memory` (facts you asked Kyra to remember). `backup_to` / `restore_from` copy the whole
//! database for "back up my Kyra data". Secrets never go in here.

use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Rows kept in the audit table; older ones are trimmed on insert.
const AUDIT_KEEP: i64 = 5_000;
/// Undo entries kept; only the most recent ones are useful.
const UNDO_KEEP: i64 = 200;

/// One audit row as read back for the Actions screen.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditRow {
    pub at_unix: i64,
    pub source: String,
    pub action: String,
    pub risk: String,
    pub reason: String,
    pub outcome: String,
    pub message: String,
}

/// Facts kept at most; the oldest go first.
pub const MEMORY_KEEP: i64 = 200;
/// Longest fact kept, in characters.
pub const MEMORY_MAX_CHARS: usize = 300;

/// One remembered fact.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryRow {
    pub id: i64,
    pub at_unix: i64,
    pub text: String,
}

/// One undo entry: what was done and how to put it back (JSON, owned by the core).
#[derive(Debug, Clone, PartialEq)]
pub struct UndoRow {
    pub id: i64,
    pub action: String,
    pub op_json: String,
}

pub struct Store {
    conn: Connection,
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS audit (
                 id INTEGER PRIMARY KEY,
                 at INTEGER NOT NULL,
                 source TEXT NOT NULL,
                 action TEXT NOT NULL,
                 risk TEXT NOT NULL,
                 reason TEXT NOT NULL,
                 outcome TEXT NOT NULL,
                 message TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS undo (
                 id INTEGER PRIMARY KEY,
                 at INTEGER NOT NULL,
                 action TEXT NOT NULL,
                 op TEXT NOT NULL,
                 undone INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS memory (
                 id INTEGER PRIMARY KEY,
                 at INTEGER NOT NULL,
                 text TEXT NOT NULL
             );
             PRAGMA user_version = 2;",
        )?;
        Ok(Self { conn })
    }

    pub fn record_audit(&self, row: &AuditRow) -> Result<()> {
        self.conn.execute(
            "INSERT INTO audit (at, source, action, risk, reason, outcome, message)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                if row.at_unix == 0 {
                    now_unix()
                } else {
                    row.at_unix
                },
                row.source,
                row.action,
                row.risk,
                row.reason,
                row.outcome,
                row.message
            ],
        )?;
        self.conn.execute(
            "DELETE FROM audit WHERE id <= (SELECT MAX(id) FROM audit) - ?1",
            params![AUDIT_KEEP],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn recent_audit(&self, limit: u32) -> Result<Vec<AuditRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT at, source, action, risk, reason, outcome, message FROM audit ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(AuditRow {
                at_unix: r.get(0)?,
                source: r.get(1)?,
                action: r.get(2)?,
                risk: r.get(3)?,
                reason: r.get(4)?,
                outcome: r.get(5)?,
                message: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn push_undo(&self, action: &str, op_json: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO undo (at, action, op) VALUES (?1, ?2, ?3)",
            params![now_unix(), action, op_json],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "DELETE FROM undo WHERE id <= ?1 - ?2",
            params![id, UNDO_KEEP],
        )?;
        Ok(id)
    }

    /// The most recent entry not yet undone.
    pub fn last_undo(&self) -> Result<Option<UndoRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, action, op FROM undo WHERE undone = 0 ORDER BY id DESC LIMIT 1",
                [],
                |r| {
                    Ok(UndoRow {
                        id: r.get(0)?,
                        action: r.get(1)?,
                        op_json: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn mark_undone(&self, id: i64) -> Result<()> {
        self.conn
            .execute("UPDATE undo SET undone = 1 WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Keeps a fact. The same fact again (ignoring case) is not stored twice. Returns false
    /// if it was already known.
    pub fn remember(&self, text: &str) -> Result<bool> {
        let text: String = text.trim().chars().take(MEMORY_MAX_CHARS).collect();
        if text.is_empty() {
            return Ok(false);
        }
        let known: bool = self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM memory WHERE lower(text) = lower(?1))",
            params![text],
            |r| r.get(0),
        )?;
        if known {
            return Ok(false);
        }
        self.conn.execute(
            "INSERT INTO memory (at, text) VALUES (?1, ?2)",
            params![now_unix(), text],
        )?;
        self.conn.execute(
            "DELETE FROM memory WHERE id <= (SELECT MAX(id) FROM memory) - ?1",
            params![MEMORY_KEEP],
        )?;
        Ok(true)
    }

    /// Every fact, oldest first.
    pub fn memories(&self) -> Result<Vec<MemoryRow>> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, at, text FROM memory ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok(MemoryRow {
                id: r.get(0)?,
                at_unix: r.get(1)?,
                text: r.get(2)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Forgets every fact that contains all of `words` (ignoring case). Returns what was
    /// forgotten.
    pub fn forget_matching(&self, words: &str) -> Result<Vec<String>> {
        let words: Vec<String> = words
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let hits: Vec<MemoryRow> = self
            .memories()?
            .into_iter()
            .filter(|m| {
                let t = m.text.to_lowercase();
                words.iter().all(|w| t.contains(w.as_str()))
            })
            .collect();
        for m in &hits {
            self.conn
                .execute("DELETE FROM memory WHERE id = ?1", params![m.id])?;
        }
        Ok(hits.into_iter().map(|m| m.text).collect())
    }

    pub fn forget_all(&self) -> Result<usize> {
        Ok(self.conn.execute("DELETE FROM memory", [])?)
    }

    /// Writes a consistent copy of the whole database to `path` (which must not exist).
    pub fn backup_to(&self, path: &Path) -> Result<()> {
        self.conn
            .execute("VACUUM INTO ?1", params![path.to_string_lossy()])?;
        Ok(())
    }

    /// Replaces the whole database with the copy at `path`, in place, while Kyra runs.
    pub fn restore_from(&mut self, path: &Path) -> Result<()> {
        self.conn.restore(
            rusqlite::MAIN_DB,
            path,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        // A backup made before a table existed still gets it.
        let conn = std::mem::replace(&mut self.conn, Connection::open_in_memory()?);
        *self = Self::init(conn)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_round_trip() {
        let s = Store::in_memory().unwrap();
        s.record_audit(&AuditRow {
            at_unix: 0,
            source: "router".into(),
            action: "media.set_volume".into(),
            risk: "ALLOW".into(),
            reason: String::new(),
            outcome: "Ok".into(),
            message: "Volume set to 30 percent.".into(),
        })
        .unwrap();
        let rows = s.recent_audit(10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].action, "media.set_volume");
        assert!(rows[0].at_unix > 0);
    }

    #[test]
    fn memory_remember_forget() {
        let s = Store::in_memory().unwrap();
        assert!(s.remember("My sister's name is Asha").unwrap());
        assert!(
            !s.remember("my sister's name is asha").unwrap(),
            "no duplicates"
        );
        assert!(s.remember("I like tea, not coffee").unwrap());
        assert_eq!(s.memories().unwrap().len(), 2);
        assert_eq!(
            s.forget_matching("SISTER").unwrap(),
            vec!["My sister's name is Asha"]
        );
        assert!(s.forget_matching("").unwrap().is_empty());
        assert_eq!(s.forget_all().unwrap(), 1);
        let long = "x".repeat(1000);
        s.remember(&long).unwrap();
        assert_eq!(s.memories().unwrap()[0].text.len(), MEMORY_MAX_CHARS);
    }

    #[test]
    fn backup_and_restore_round_trip() {
        let dir = std::env::temp_dir().join(format!("kyra-store-bk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Store::open(&dir.join("kyra.db")).unwrap();
        s.remember("first fact").unwrap();
        let copy = dir.join("backup.db");
        s.backup_to(&copy).unwrap();
        s.forget_all().unwrap();
        s.remember("later fact").unwrap();
        s.restore_from(&copy).unwrap();
        let texts: Vec<String> = s.memories().unwrap().into_iter().map(|m| m.text).collect();
        assert_eq!(texts, vec!["first fact"]);
        // Windows will not delete a database that is still open.
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undo_is_last_in_first_out() {
        let s = Store::in_memory().unwrap();
        s.push_undo("a", "{\"x\":1}").unwrap();
        let second = s.push_undo("b", "{\"x\":2}").unwrap();
        let last = s.last_undo().unwrap().unwrap();
        assert_eq!(last.id, second);
        s.mark_undone(second).unwrap();
        assert_eq!(s.last_undo().unwrap().unwrap().action, "a");
    }
}
