use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct Vault(pub(crate) PathBuf);

#[derive(Serialize, Deserialize, Debug)]
pub struct Entry {
    pub name: String,
    pub version: String,
    pub created: i64,
    pub deleted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    pub meta: Value,
    pub deleted_at: Option<i64>,
}

#[derive(Debug)]
pub enum Error {
    Invalid,
    Missing,
    Deleted,
    Storage,
    Conflict,
    KeyMissing,
    Forbidden,
}
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}
type Result<T> = std::result::Result<T, Error>;

impl Vault {
    pub fn open(dir: &Path) -> anyhow::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let vault = Self(dir.join("studio.sqlite3"));
        let mut db = Connection::open(&vault.0)?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS secrets(
 seq INTEGER PRIMARY KEY, name TEXT NOT NULL COLLATE NOCASE, version TEXT UNIQUE NOT NULL,
 value TEXT NOT NULL, created INTEGER DEFAULT (unixepoch()), deleted INTEGER DEFAULT 0);
 CREATE INDEX IF NOT EXISTS by_name ON secrets(name,seq);
 CREATE TABLE IF NOT EXISTS assets(
    seq INTEGER PRIMARY KEY, kind TEXT NOT NULL,name TEXT COLLATE NOCASE NOT NULL,
    version TEXT NOT NULL, document TEXT NOT NULL, material BLOB NOT NULL, deleted_at INTEGER,
    UNIQUE(kind,name,version));
 CREATE INDEX IF NOT EXISTS latest_asset ON assets(kind,name,seq);
 CREATE TABLE IF NOT EXISTS settings(kind TEXT, name TEXT COLLATE NOCASE, doc TEXT NOT NULL,
    PRIMARY KEY(kind,name));
 CREATE TABLE IF NOT EXISTS local_keys(purpose TEXT PRIMARY KEY, material BLOB NOT NULL);
 INSERT OR IGNORE INTO local_keys VALUES('backup',randomblob(32));",
        )?;
        if !tx
            .prepare("SELECT * FROM secrets")?
            .column_names()
            .contains(&"meta")
        {
            tx.execute_batch(
                "ALTER TABLE secrets ADD COLUMN meta TEXT NOT NULL DEFAULT '{}';
                ALTER TABLE secrets ADD COLUMN deleted_at INTEGER;
                UPDATE secrets SET deleted_at=unixepoch() WHERE deleted=1;",
            )?;
        }
        tx.commit()?;
        Ok(vault)
    }
    pub(crate) fn db(&self) -> Result<Connection> {
        Ok(Connection::open(&self.0)?)
    }
    pub fn put(&self, name: &str, value: &str) -> Result<Entry> {
        self.set(name, value, json!({}))
    }
    pub fn set(&self, name: &str, value: &str, meta: Value) -> Result<Entry> {
        if name.is_empty()
            || name.len() > 127
            || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || value.len() > 25600
        {
            return Err(Error::Invalid);
        }
        let version = uuid::Uuid::new_v4().simple().to_string();
        let db = self.db()?;
        db.query_row(
            "INSERT INTO secrets(name,version,value,meta)
             SELECT ?1,?2,?3,?4 WHERE NOT EXISTS
             (SELECT 1 FROM secrets WHERE name=?1 AND (deleted=1 OR json_extract(meta,'$.managed')=1))
             RETURNING name,version,created,deleted,value,meta,deleted_at",
            params![name, version, value, meta.to_string()],
            Self::entry,
        )
        .optional()?
        .ok_or(Error::Deleted)
    }
    pub(crate) fn entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
        Ok(Entry {
            name: r.get(0)?,
            version: r.get(1)?,
            created: r.get(2)?,
            deleted: r.get(3)?,
            value: r.get(4)?,
            meta: serde_json::from_str(&r.get::<_, String>(5)?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    5,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            deleted_at: r.get(6)?,
        })
    }
    pub fn read(&self, name: &str, version: Option<&str>, deleted: bool) -> Result<Entry> {
        self.db()?
            .query_row(
                "SELECT name,version,created,deleted,value,meta,deleted_at FROM secrets
             WHERE name=?1 AND (version=?2 OR ?2 IS NULL) AND deleted=?3
             ORDER BY seq DESC LIMIT 1",
                params![name, version, deleted],
                Self::entry,
            )
            .optional()?
            .ok_or(Error::Missing)
    }
    pub fn list(&self, name: Option<&str>) -> Result<Vec<Entry>> {
        let db = self.db()?;
        let mut statement = db.prepare(
            "SELECT name,version,created,deleted,NULL,meta,deleted_at FROM secrets
             WHERE (?1 IS NULL AND seq IN (SELECT max(seq) FROM secrets GROUP BY name))
             OR name=?1 ORDER BY seq DESC",
        )?;
        Ok(statement
            .query_map([name], Self::entry)?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn toggle(&self, name: &str, deleted: bool) -> Result<Entry> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE secrets SET deleted=?1, deleted_at=CASE WHEN ?1 THEN unixepoch() ELSE NULL END WHERE name=?2 AND deleted!=?1 AND json_extract(meta,'$.managed') IS NOT 1",
            params![deleted, name],
        )?;
        if tx.changes() == 0 {
            return Err(Error::Missing);
        }
        let entry = tx
            .query_row(
                "SELECT name,version,created,deleted,value,meta,deleted_at FROM secrets
             WHERE name=? AND deleted=? ORDER BY seq DESC LIMIT 1",
                params![name, deleted],
                Self::entry,
            )
            .optional()?
            .ok_or(Error::Missing)?;
        tx.commit()?;
        Ok(entry)
    }
    pub fn purge(&self, name: &str) -> Result<()> {
        if self
            .db()?
            .execute("DELETE FROM secrets WHERE name=? AND deleted=1 AND json_extract(meta,'$.managed') IS NOT 1", [name])?
            == 0
        {
            return Err(Error::Missing);
        }
        Ok(())
    }
    pub fn patch(&self, name: &str, version: &str, meta: Value) -> Result<Entry> {
        self.db()?.query_row("UPDATE secrets SET meta=json_set(json_patch(meta,?3),'$.attributes.updated',unixepoch())
           WHERE name=?1 AND version=?2 AND deleted=0
           RETURNING name,version,created,deleted,NULL,meta,deleted_at",
           params![name,version,meta.to_string()],Self::entry).optional()?.ok_or(Error::Missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_survive_delete_recover_and_restart() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        assert!(matches!(v.put("bad/name", "a"), Err(Error::Invalid)));
        let first = v.put("one", "a").unwrap();
        let second = v.put("ONE", "b").unwrap();
        let rows = v.list(None).unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].value.is_none());
        assert_eq!(rows[0].version, second.version);
        v.toggle("one", true).unwrap();
        assert!(matches!(v.put("one", "c"), Err(Error::Deleted)));
        assert!(matches!(v.read("one", None, false), Err(Error::Missing)));
        let v = Vault::open(dir.path()).unwrap();
        v.toggle("one", false).unwrap();
        assert_eq!(
            v.read("one", Some(&first.version), false)
                .unwrap()
                .value
                .as_deref(),
            Some("a")
        );
        v.put("one", "c").unwrap();
        assert_eq!(v.list(Some("one")).unwrap().len(), 3);
    }
}
