use crate::{Entry, Error, Vault};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::params;
const FORMAT: &[u8] = b"akv-studio/secrets/1";

impl Vault {
    fn backup_key(&self) -> Result<LessSafeKey, Error> {
        let bytes: Vec<u8> = self.db()?.query_row(
            "SELECT material FROM local_keys WHERE purpose='backup'",
            [],
            |row| row.get(0),
        )?;
        Ok(LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| Error::Storage)?,
        ))
    }
    pub fn backup(&self, name: &str) -> Result<String, Error> {
        let db = self.db()?;
        let mut stmt=db.prepare("SELECT name,version,created,deleted,value,meta,deleted_at FROM secrets WHERE name=? AND deleted=0 ORDER BY seq")?;
        let versions = stmt
            .query_map([name], Self::entry)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if versions.is_empty() {
            return Err(Error::Missing);
        }
        self.seal(FORMAT, &versions)
    }
    pub(crate) fn seal(
        &self,
        context: &[u8],
        data: &impl serde::Serialize,
    ) -> Result<String, Error> {
        let mut payload = serde_json::to_vec(data).map_err(|_| Error::Storage)?;
        let mut nonce = [0; 12];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| Error::Storage)?;
        self.backup_key()?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from(context),
                &mut payload,
            )
            .map_err(|_| Error::Storage)?;
        Ok(URL_SAFE_NO_PAD.encode([nonce.as_slice(), &payload].concat()))
    }
    pub(crate) fn unseal<T: serde::de::DeserializeOwned>(
        &self,
        context: &[u8],
        blob: &str,
    ) -> Result<T, Error> {
        let mut data = URL_SAFE_NO_PAD.decode(blob).map_err(|_| Error::Invalid)?;
        let (nonce, ciphertext) = data.split_at_mut_checked(12).ok_or(Error::Invalid)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Error::Invalid)?;
        let payload = self
            .backup_key()?
            .open_in_place(nonce, Aad::from(context), ciphertext)
            .map_err(|_| Error::Invalid)?;
        serde_json::from_slice(payload).map_err(|_| Error::Invalid)
    }
    pub fn restore(&self, blob: &str) -> Result<Entry, Error> {
        let mut rows: Vec<Entry> = self.unseal(FORMAT, blob)?;
        let latest = rows.last().ok_or(Error::Invalid)?;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM secrets WHERE name=?)",
            [&latest.name],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(Error::Conflict);
        }
        for r in &rows {
            tx.execute(
                "INSERT INTO secrets(name,version,value,created,meta) VALUES(?,?,?,?,?)",
                params![r.name, r.version, r.value, r.created, r.meta.to_string()],
            )?;
        }
        tx.commit()?;
        rows.pop().ok_or(Error::Invalid)
    }
}
