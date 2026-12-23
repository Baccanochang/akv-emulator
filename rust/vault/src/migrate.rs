//! Read an offline copy of the original EF Core SQLite store. Import only into an empty vault.
use crate::{
    Vault,
    assets::{now, validate},
    keys,
};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use rsa::RsaPrivateKey;
use rusqlite::{Connection, OpenFlags, Row, params};
use serde_json::{Value, json};
use std::path::Path;
fn field(r: &Row, k: &str) -> Result<Value> {
    Ok(serde_json::from_str(
        r.get::<_, Option<String>>(k)?.as_deref().unwrap_or("null"),
    )?)
}
fn text(r: &Row, k: &str) -> Result<String> {
    Ok(r.get(k)?)
}
fn link_id(uri: String) -> Result<String> {
    let id = uri.rsplit('/').next().unwrap_or_default();
    validate(id).map_err(|_| anyhow::anyhow!("Invalid linked version"))?;
    Ok(id.into())
}
pub fn import(vault: &Vault, source: &Path) -> Result<[usize; 3]> {
    let mut source = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let src = source.transaction()?;
    let mut dest = vault
        .db()
        .map_err(|_| anyhow::anyhow!("Cannot open target"))?;
    let tx = dest.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    ensure!(!tx.query_row("SELECT EXISTS(SELECT 1 FROM secrets UNION ALL SELECT 1 FROM assets UNION ALL SELECT 1 FROM settings)",[],|r|r.get::<_,bool>(0))?,"Target must be empty");
    let mut counts = [0; 3];
    for (i, table) in ["Secrets", "Keys", "Certificates"].iter().enumerate() {
        let mut stmt = src.prepare(&format!(
            "SELECT * FROM {table} ORDER BY json_extract(Attributes,'$.created'),rowid"
        ))?;
        let mut rows = stmt.query([])?;
        while let Some(r) = rows.next()? {
            let name = text(r, "PersistedName")?;
            let version = text(r, "PersistedVersion")?;
            for id in [&name, &version] {
                validate(id).map_err(|_| anyhow::anyhow!("Invalid {table} identifier"))?;
            }
            let attrs = field(r, "Attributes")?;
            let created = attrs["created"].as_u64().unwrap_or_else(now);
            let deleted = r.get::<_, bool>("Deleted")?;
            let mut doc = json!({"tags":field(r,"Tags")?,"attributes":attrs});
            if i < 2 {
                doc["managed"] = json!(r.get::<_, Option<bool>>("Managed")?.unwrap_or(false));
            }
            if i == 0 {
                doc["contentType"] = json!(text(r, "ContentType")?);
                tx.execute("INSERT INTO secrets(name,version,value,created,deleted,deleted_at,meta) VALUES(?,?,?,?,?,?,?)",params![name,version,text(r,"Value")?,created,deleted,deleted.then(now),doc.to_string()])?;
            } else {
                let mut material = vec![];
                let kind = if i == 1 {
                    let jwk = field(r, "Key")?;
                    let num = |k: &str| {
                        keys::number(&jwk[k]).map_err(|_| anyhow::anyhow!("Missing {k} for {name}"))
                    };
                    let private = RsaPrivateKey::from_components(
                        num("n")?,
                        num("e")?,
                        num("d")?,
                        vec![num("p")?, num("q")?],
                    )?;
                    private.validate()?;
                    let key = keys::from_private(&name, &private, &doc)
                        .map_err(|_| anyhow::anyhow!("Invalid key for {name}"))?;
                    doc["key"] = key.doc["key"].clone();
                    if jwk["key_ops"].as_array().is_some_and(|a| !a.is_empty()) {
                        doc["key"]["key_ops"] = jwk["key_ops"].clone()
                    }
                    material = key.material;
                    "keys"
                } else {
                    let key = link_id(text(r, "KeyId")?)?;
                    let secret = link_id(text(r, "SecretId")?)?;
                    ensure!(tx.query_row("SELECT EXISTS(SELECT 1 FROM assets WHERE name=?1 AND kind='keys' AND version=?2) AND EXISTS(SELECT 1 FROM secrets WHERE name=?1 AND version=?3)",params![name,key,secret],|row|row.get::<_,bool>(0))?,"Orphan certificate {name}");
                    doc["_key_version"] = json!(key);
                    doc["_secret_version"] = json!(secret);
                    doc["cer"] = json!(text(r, "CertificateContents")?);
                    let der = crate::cert_format::decode(doc["cer"].as_str().unwrap())
                        .map_err(|_| anyhow::anyhow!("Invalid certificate {name}"))?;
                    use sha1::Digest;
                    doc["x5t"] = json!(URL_SAFE_NO_PAD.encode(sha1::Sha1::digest(der)));
                    let mut q=src.prepare("SELECT p.*,i.IssuerName FROM CertificatePolicies p LEFT JOIN Issuers i ON p.IssuerId=i.PersistedId WHERE p.ParentCertificateId=?")?;
                    let mut policies = q.query([text(r, "PersistedId")?])?;
                    let policy = policies.next()?.context("Missing certificate policy")?;
                    doc["policy"] = json!({"issuer":{"name":policy.get::<_,Option<String>>("IssuerName")?.unwrap_or("Unknown".into())},
 "x509_props":{"subject":policy.get::<_,Option<String>>("CertificateProperties_Subject")?,
 "validity_months":policy.get::<_,Option<i64>>("CertificateProperties_ValidityMonths")?,
 "ekus":field(policy,"CertificateProperties_BackingEnhancedUsage")?,"key_usage":field(policy,"CertificateProperties_BackingKeyUsage")?,
 "sans":{"dns_names":field(policy,"CertificateProperties_SubjectAlternativeNames_BackingDns")?,"emails":field(policy,"CertificateProperties_SubjectAlternativeNames_BackingEmails")?,"upns":field(policy,"CertificateProperties_SubjectAlternativeNames_BackingUpns")?}},
 "key_props":field(policy,"KeyProperties")?,"secret_props":field(policy,"SecretProperies")?,"lifetime_actions":field(policy,"BackingLifetimeActions")?});
                    "certificates"
                };
                tx.execute("INSERT INTO assets(kind,name,version,document,material,deleted_at) VALUES(?,?,?,?,?,?)",params![kind,name,version,doc.to_string(),material,deleted.then(now)])?;
            }
            counts[i] += 1;
        }
    }
    let mut issuers = src.prepare("SELECT * FROM Issuers WHERE Deleted=0")?;
    let mut rows = issuers.query([])?;
    while let Some(r) = rows.next()? {
        let doc = json!({"provider":r.get::<_,Option<String>>("Provider")?,"attributes":field(r,"Attributes")?,"credentials":field(r,"Credentials")?,"org_details":field(r,"OrganisationDetails")?});
        tx.execute(
            "INSERT OR REPLACE INTO settings VALUES('issuers',?,?)",
            params![text(r, "IssuerName")?, doc.to_string()],
        )?;
    }
    let mut contacts =
        src.prepare("SELECT BackingContacts FROM CertificateContacts WHERE Deleted=0")?;
    let mut rows = contacts.query([])?;
    while let Some(r) = rows.next()? {
        tx.execute(
            "INSERT OR REPLACE INTO settings VALUES('contacts','',?)",
            [json!({"contacts":field(r,"BackingContacts")?}).to_string()],
        )?;
    }
    tx.commit()?;
    Ok(counts)
}
