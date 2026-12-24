//! Kayra's local storage, one SQLite file in `%LOCALAPPDATA%\Kayra\kayra.db`.
//!
//! Milestone 1 keeps the audit log (every decision the safety gate made) and the undo log.
//! Memory, learned names, recipes and backups join in later milestones, each as its own table.
//! Secrets never go in here.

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
             PRAGMA user_version = 1;",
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
