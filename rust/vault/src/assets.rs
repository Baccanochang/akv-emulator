use crate::{Error, Vault};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub(crate) fn validate(name: &str) -> Result<(), Error> {
    if name.is_empty()
        || name.len() > 127
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Asset {
    pub name: String,
    pub version: String,
    pub doc: Value,
    pub material: Vec<u8>,
    pub deleted_at: Option<u64>,
}
impl Asset {
    pub fn new(name: &str, doc: Value, material: Vec<u8>) -> Self {
        Self {
            name: name.to_owned(),
            version: uuid::Uuid::new_v4().simple().to_string(),
            doc,
            material,
            deleted_at: None,
        }
    }
    fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            name: r.get(0)?,
            version: r.get(1)?,
            doc: serde_json::from_str(&r.get::<_, String>(2)?).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    2,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
            material: r.get(3)?,
            deleted_at: r.get(4)?,
        })
    }
    pub fn save(&self, db: &Connection, kind: &str) -> Result<(), Error> {
        validate(&self.name)?;
        let n=db.execute("INSERT INTO assets(kind,name,version,document,material)
 SELECT ?1,?2,?3,?4,?5 WHERE NOT EXISTS(SELECT 1 FROM assets WHERE kind=?1 AND name=?2 AND deleted_at IS NOT NULL)",params![kind,self.name,self.version,self.doc.to_string(),self.material])?;
        if n == 0 {
            return Err(Error::Deleted);
        }
        Ok(())
    }
    pub fn get(
        db: &Connection,
        kind: &str,
        name: &str,
        version: Option<&str>,
        deleted: bool,
    ) -> Result<Self, Error> {
        db.query_row("SELECT name,version,document,material,deleted_at FROM assets
 WHERE kind=?1 AND name=?2 AND (?3 IS NULL OR version=?3) AND (deleted_at IS NOT NULL)=?4 ORDER BY seq DESC LIMIT 1",
 params![kind,name,version,deleted],Self::row).optional()?.ok_or(if kind=="keys"{Error::KeyMissing}else{Error::Missing})
    }
    pub fn list(
        db: &Connection,
        kind: &str,
        name: Option<&str>,
        deleted: bool,
        backup: bool,
    ) -> Result<Vec<Self>, Error> {
        let mut stmt=db.prepare("SELECT name,version,document,CASE WHEN ?4 THEN material ELSE X'' END,deleted_at FROM assets
 WHERE kind=?1 AND (deleted_at IS NOT NULL)=?3 AND
 (name=?2 OR (?2 IS NULL AND seq IN (SELECT max(seq) FROM assets WHERE kind=?1 GROUP BY name))) ORDER BY seq DESC")?;
        Ok(stmt
            .query_map(params![kind, name, deleted, backup], Self::row)?
            .collect::<rusqlite::Result<_>>()?)
    }
    pub fn id(&self, kind: &str, port: u16) -> String {
        format!(
            "https://localhost:{port}/{kind}/{}/{}",
            self.name, self.version
        )
    }
    pub fn deleted_fields(&self, doc: &mut Value, kind: &str, port: u16) {
        if let Some(t) = self.deleted_at {
            doc["deletedDate"] = json!(t);
            doc["scheduledPurgeDate"] = json!(t + 90 * 86400);
            doc["recoveryId"] = json!(format!(
                "https://localhost:{port}/deleted{kind}/{}",
                self.name
            ));
        }
    }
    pub fn update(&self, db: &Connection, kind: &str) -> Result<(), Error> {
        if db.execute("UPDATE assets SET document=? WHERE kind=? AND name=? AND version=? AND deleted_at IS NULL",params![self.doc.to_string(),kind,self.name,self.version])?==0{return Err(Error::Missing)}
        Ok(())
    }
}
impl Vault {
    pub(crate) fn recycle_asset(
        &self,
        kind: &str,
        name: &str,
        deleted: bool,
    ) -> Result<Asset, Error> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut asset = Asset::get(&tx, kind, name, None, !deleted)?;
        if asset.doc["managed"] == true {
            return Err(Error::Forbidden);
        }
        asset.deleted_at = deleted.then(now);
        tx.execute(
            "UPDATE assets SET deleted_at=? WHERE kind=? AND name=?",
            params![asset.deleted_at, kind, name],
        )?;
        tx.commit()?;
        Ok(asset)
    }
    pub(crate) fn purge_asset(&self, kind: &str, name: &str) -> Result<(), Error> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        if tx.execute(
            "DELETE FROM assets WHERE kind=? AND name=? AND deleted_at IS NOT NULL AND json_extract(document,'$.managed') IS NOT 1",
            params![kind, name],
        )? == 0
        {
            return Err(Error::Missing);
        }
        tx.execute(
            "DELETE FROM settings WHERE kind=? AND name=?",
            params![kind, name],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub(crate) fn backup_asset(&self, kind: &str, name: &str) -> Result<String, Error> {
        let rows = Asset::list(&self.db()?, kind, Some(name), false, true)?;
        if rows.is_empty() {
            return Err(Error::Missing);
        }
        self.seal(kind.as_bytes(), &rows)
    }
    pub(crate) fn restore_asset(&self, kind: &str, blob: &str) -> Result<Asset, Error> {
        let mut rows: Vec<Asset> = self.unseal(kind.as_bytes(), blob)?;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let latest = rows.first().ok_or(Error::Invalid)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM assets WHERE kind=? AND name=?)",
            params![kind, latest.name],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(Error::Conflict);
        }
        for r in rows.iter().rev() {
            r.save(&tx, kind)?
        }
        tx.commit()?;
        Ok(rows.remove(0))
    }
    pub(crate) fn setting(
        &self,
        kind: &str,
        name: &str,
        doc: Option<Value>,
    ) -> Result<Value, Error> {
        let db = self.db()?;
        if let Some(val) = doc {
            db.execute(
                "INSERT OR REPLACE INTO settings(kind,name,doc) VALUES(?,?,?)",
                params![kind, name, val.to_string()],
            )?;
            return Ok(val);
        }
        let stored: String = db
            .query_row(
                "SELECT doc FROM settings WHERE kind=? AND name=?",
                params![kind, name],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(Error::Missing)?;
        serde_json::from_str(&stored).map_err(|_| Error::Storage)
    }
}
