use crate::{
    Error, Vault,
    assets::{Asset, now, validate},
    cert_format::{Bundle, decode},
    http::{App, Page, Reply, query},
    keys,
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post, put},
};
use rsa::pkcs8::DecodePrivateKey;
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use std::collections::HashMap;
const KIND: &str = "certificates";
type Params = Path<HashMap<String, String>>;

fn merge(target: &mut Value, patch: &Value) {
    if let Some(map) = patch.as_object() {
        if !target.is_object() {
            *target = json!({})
        }
        for (k, v) in map {
            merge(&mut target[k], v)
        }
    } else {
        *target = patch.clone()
    }
}
fn key_version(a: &Asset) -> &str {
    a.doc["_key_version"].as_str().unwrap_or(&a.version)
}
fn secret_version(a: &Asset) -> &str {
    a.doc["_secret_version"].as_str().unwrap_or(&a.version)
}
fn render(a: &Asset, p: u16, summary: bool, versioned: bool) -> Value {
    let mut doc = a.doc.clone();
    doc.as_object_mut().unwrap().remove("_key_version");
    doc.as_object_mut().unwrap().remove("_secret_version");
    let root = format!("https://localhost:{p}/certificates/{}", a.name);
    doc["id"] = json!(if versioned {
        a.id(KIND, p)
    } else {
        root.clone()
    });
    doc.as_object_mut().unwrap().remove("csr");
    if summary {
        for k in ["cer", "policy"] {
            doc.as_object_mut().unwrap().remove(k);
        }
    } else {
        doc["kid"] = json!(format!(
            "https://localhost:{p}/keys/{}/{}",
            a.name,
            key_version(a)
        ));
        doc["sid"] = json!(format!(
            "https://localhost:{p}/secrets/{}/{}",
            a.name,
            secret_version(a)
        ));
        doc["policy"]["id"] = json!(format!("{root}/policy"));
    }
    a.deleted_fields(&mut doc, KIND, p);
    doc
}
fn pending(a: &Asset, p: u16) -> Value {
    let root = format!("https://localhost:{p}/certificates/{}", a.name);
    json!({"id":format!("{root}/pending"),"issuer":a.doc["policy"]["issuer"],"csr":a.doc["csr"],"status":"completed","target":a.id(KIND,p),"request_id":a.version,"cancellation_requested":false})
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Linked {
    cert: Asset,
    key: Asset,
    secret: String,
}
impl Linked {
    fn insert(&self, db: &Connection) -> Result<(), Error> {
        let c = &self.cert;
        c.save(db, KIND)?;
        self.key.save(db, "keys")?;
        let mut meta = json!({"managed":true,"contentType":c.doc["policy"]["secret_props"]["contentType"],"attributes":c.doc["attributes"]});
        if c.doc["tags"].is_object() {
            meta["tags"] = c.doc["tags"].clone()
        }
        db.execute(
            "INSERT INTO secrets(name,version,value,meta,created) VALUES(?,?,?,?,?)",
            params![
                c.name,
                secret_version(c),
                self.secret,
                meta.to_string(),
                c.doc["attributes"]["created"].as_i64()
            ],
        )?;
        Ok(())
    }
}
fn reserved(db: &Connection, name: &str) -> Result<bool, Error> {
    Ok(db.query_row("SELECT EXISTS(SELECT 1 FROM secrets WHERE name=?1 AND json_extract(meta,'$.managed') IS NOT 1)
 OR EXISTS(SELECT 1 FROM assets WHERE name=?1 AND kind='keys' AND json_extract(document,'$.managed') IS NOT 1)",[name],|r|r.get(0))?)
}
impl Vault {
    fn issue(&self, name: &str, body: &Value, mode: &str) -> Result<Asset, Error> {
        validate(name)?;
        if !body.is_object() {
            return Err(Error::Invalid);
        }
        let mut policy = body["policy"].clone();
        if !policy.is_null() && !policy.is_object() {
            return Err(Error::Invalid);
        }
        let bundle = match mode {
            "create" => Bundle::generate(name, &policy)?,
            "import" => Bundle::import(
                &decode(body["value"].as_str().ok_or(Error::Invalid)?)?,
                body["pwd"].as_str().unwrap_or(""),
            )?,
            "merge" => {
                let chain = body["x5c"]
                    .as_array()
                    .ok_or(Error::Invalid)?
                    .iter()
                    .map(|v| decode(v.as_str().ok_or(Error::Invalid)?))
                    .collect::<Result<Vec<_>, Error>>()?;
                let cert = Asset::get(&self.db()?, KIND, name, None, false)?;
                let key = Asset::get(&self.db()?, "keys", name, Some(key_version(&cert)), false)?;
                policy = cert.doc["policy"].clone();
                let first = chain.first().ok_or(Error::Invalid)?;
                if first.starts_with(b"-----BEGIN") {
                    Bundle::import(first, "")?
                } else {
                    Bundle {
                        key: rsa::RsaPrivateKey::from_pkcs8_der(&key.material)
                            .map_err(|_| Error::Invalid)?,
                        chain,
                        format: crate::cert_format::PFX,
                        csr: None,
                    }
                }
            }
            _ => return Err(Error::Invalid),
        };
        let mut doc = bundle.info()?;
        if policy.is_object() {
            merge(&mut doc["policy"], &policy)
        }
        if !doc["policy"]["secret_props"].is_object() {
            return Err(Error::Invalid);
        }
        doc["policy"]["secret_props"]["contentType"] = json!(bundle.format);
        if body["tags"].is_object() {
            doc["tags"] = body["tags"].clone()
        }
        if let Some(enabled) = body["attributes"]["enabled"].as_bool() {
            doc["attributes"]["enabled"] = json!(enabled)
        }
        doc["csr"] = json!(bundle.csr);
        let cert = Asset::new(name, doc, vec![]);
        let mut key = keys::from_private(name, &bundle.key, &cert.doc)?;
        key.version = cert.version.clone();
        key.doc["managed"] = json!(true);
        let secret = bundle.export(name)?;
        let group = Linked { cert, key, secret };
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if reserved(&tx, name)? {
            return Err(Error::Conflict);
        }
        group.insert(&tx)?;
        tx.commit()?;
        Ok(group.cert)
    }
    fn recycle_cert(&self, name: &str, deleted: bool) -> Result<Asset, Error> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut c = Asset::get(&tx, KIND, name, None, !deleted)?;
        c.deleted_at = deleted.then(now);
        tx.execute("UPDATE assets SET deleted_at=? WHERE name=? AND (kind='certificates' OR (kind='keys' AND json_extract(document,'$.managed')=1))",params![c.deleted_at,name])?;
        tx.execute("UPDATE secrets SET deleted=?,deleted_at=? WHERE name=? AND json_extract(meta,'$.managed')=1",params![deleted,c.deleted_at,name])?;
        tx.commit()?;
        Ok(c)
    }
    fn purge_cert(&self, name: &str) -> Result<(), Error> {
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        Asset::get(&tx, KIND, name, None, true)?;
        tx.execute("DELETE FROM assets WHERE name=? AND (kind='certificates' OR (kind='keys' AND json_extract(document,'$.managed')=1))",[name])?;
        tx.execute(
            "DELETE FROM secrets WHERE name=? AND json_extract(meta,'$.managed')=1",
            [name],
        )?;
        tx.execute("DELETE FROM settings WHERE kind='keys' AND name=?", [name])?;
        tx.commit()?;
        Ok(())
    }
    fn backup_cert(&self, name: &str) -> Result<String, Error> {
        let mut db = self.db()?;
        let tx = db.transaction()?;
        let mut out = vec![];
        for cert in Asset::list(&tx, KIND, Some(name), false, true)? {
            let key = Asset::get(&tx, "keys", name, Some(key_version(&cert)), false)?;
            let secret = tx.query_row(
                "SELECT value FROM secrets WHERE name=? AND version=?",
                params![name, secret_version(&cert)],
                |r| r.get(0),
            )?;
            out.push(Linked { cert, key, secret });
        }
        if out.is_empty() {
            return Err(Error::Missing);
        }
        self.seal(KIND.as_bytes(), &out)
    }
    fn restore_cert(&self, blob: &str) -> Result<Asset, Error> {
        let rows: Vec<Linked> = self.unseal(KIND.as_bytes(), blob)?;
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let name = &rows.first().ok_or(Error::Invalid)?.cert.name;
        if reserved(&tx, name)?
            || tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM assets WHERE name=? AND kind='certificates')",
                [name],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(Error::Conflict);
        }
        for group in rows.iter().rev() {
            group.insert(&tx)?
        }
        tx.commit()?;
        Ok(rows.into_iter().next().ok_or(Error::Invalid)?.cert)
    }
    fn patch_cert(
        &self,
        name: &str,
        version: Option<&str>,
        policy: bool,
        body: &Value,
    ) -> Result<Asset, Error> {
        if !body.is_object() {
            return Err(Error::Invalid);
        }
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut c = Asset::get(&tx, KIND, name, version, false)?;
        if policy {
            merge(&mut c.doc["policy"], body)
        } else {
            for key in ["attributes", "tags"] {
                if body[key].is_object() {
                    merge(&mut c.doc[key], &body[key])
                }
            }
        }
        c.doc["attributes"]["updated"] = json!(now());
        c.update(&tx, KIND)?;
        tx.commit()?;
        Ok(c)
    }
    pub fn certificate_command(&self, action: &str, b: &Value, p: u16) -> Result<Value, Error> {
        let name = b["name"].as_str().unwrap_or("");
        let deleted = b["deleted"] == true;
        let version = b["version"].as_str();
        let a = match action {
            "get" => Asset::get(&self.db()?, KIND, name, version, deleted)?,
            "list" | "versions" => {
                let n = (action == "versions").then_some(name);
                return Ok(Value::Array(
                    Asset::list(&self.db()?, KIND, n, deleted, false)?
                        .iter()
                        .map(|c| render(c, p, true, n.is_some() || deleted))
                        .collect(),
                ));
            }
            "create" | "import" => self.issue(name, b, action)?,
            "delete" | "recover" => self.recycle_cert(name, action == "delete")?,
            "purge" => {
                self.purge_cert(name)?;
                return Ok(Value::Null);
            }
            "export" => {
                let c = Asset::get(&self.db()?, KIND, name, version, false)?;
                let secret = self.read(name, Some(secret_version(&c)), false)?;
                if secret.meta["managed"] != true {
                    return Err(Error::Forbidden);
                }
                return Ok(json!({"value":secret.value,"contentType":secret.meta["contentType"]}));
            }
            _ => return Err(Error::Invalid),
        };
        Ok(render(&a, p, false, true))
    }
}

async fn issue<const MODE: u8>(
    State((v, p)): State<App>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> Result<(StatusCode, Json<Value>), Error> {
    let doc = query(move || {
        let c = v.issue(&name, &body, ["create", "import", "merge"][MODE as usize])?;
        if MODE == 0 {
            let mut result = pending(&c, p);
            result["status"] = json!("inProgress");
            Ok(Json(result))
        } else {
            Ok(Json(render(&c, p, false, true)))
        }
    })
    .await?;
    Ok((
        if MODE == 1 {
            StatusCode::OK
        } else {
            StatusCode::ACCEPTED
        },
        doc,
    ))
}
async fn fetch<const DELETED: bool, const MODE: u8>(
    State((v, p)): State<App>,
    Path(path): Params,
) -> Reply {
    query(move || {
        let a = Asset::get(
            &v.db()?,
            KIND,
            &path["name"],
            path.get("version").map(String::as_str),
            DELETED,
        )?;
        let doc = render(&a, p, false, true);
        Ok(Json(match MODE {
            1 => pending(&a, p),
            2 => doc["policy"].clone(),
            _ => doc,
        }))
    })
    .await
}
async fn list<const DELETED: bool>(
    State((v, p)): State<App>,
    Path(path): Params,
    Query(page): Query<Page>,
) -> Reply {
    query(move || {
        let n = path.get("name").map(String::as_str);
        let uri = match n {
            Some(name) => format!("certificates/{name}/versions"),
            None if DELETED => "deletedcertificates".into(),
            None => KIND.into(),
        };
        let assets = Asset::list(&v.db()?, KIND, n, DELETED, false)?;
        page.render(
            p,
            &uri,
            assets
                .iter()
                .map(|a| render(a, p, true, n.is_some() || DELETED))
                .collect(),
        )
    })
    .await
}
async fn patch<const POLICY: bool>(
    State((v, p)): State<App>,
    Path(path): Params,
    Json(body): Json<Value>,
) -> Reply {
    query(move || {
        let a = v.patch_cert(
            &path["name"],
            path.get("version").map(String::as_str),
            POLICY,
            &body,
        )?;
        let doc = render(&a, p, false, true);
        Ok(Json(if POLICY { doc["policy"].clone() } else { doc }))
    })
    .await
}
async fn recycle<const DELETE: bool>(State((v, p)): State<App>, Path(n): Path<String>) -> Reply {
    query(move || Ok(Json(render(&v.recycle_cert(&n, DELETE)?, p, false, true)))).await
}
async fn purge(State((v, _)): State<App>, Path(n): Path<String>) -> Result<StatusCode, Error> {
    tokio::task::spawn_blocking(move || v.purge_cert(&n))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(StatusCode::NO_CONTENT)
}
async fn backup(State((v, _)): State<App>, Path(n): Path<String>) -> Reply {
    query(move || Ok(Json(json!({"value":v.backup_cert(&n)?})))).await
}
async fn restore(State((v, p)): State<App>, Json(b): Json<Value>) -> Reply {
    query(move || {
        Ok(Json(render(
            &v.restore_cert(b["value"].as_str().ok_or(Error::Invalid)?)?,
            p,
            false,
            true,
        )))
    })
    .await
}
async fn settings<const OP: u8>(
    State((v, p)): State<App>,
    Path(path): Params,
    body: axum::body::Bytes,
) -> Reply {
    query(move || {
        let (kind, n) = match path.get("name") {
            Some(n) => ("issuers", n.as_str()),
            None => ("contacts", ""),
        };
        let mut doc = match OP {
            1 => serde_json::from_slice(&body).map_err(|_| Error::Invalid)?,
            2 => {
                let mut doc = v.setting(kind, n, None)?;
                merge(
                    &mut doc,
                    &serde_json::from_slice(&body).map_err(|_| Error::Invalid)?,
                );
                doc
            }
            _ => v.setting(kind, n, None)?,
        };
        if !doc.is_object() {
            return Err(Error::Invalid);
        }
        doc["id"] =
            json!(format!("https://localhost:{p}/certificates/{kind}/{n}").trim_end_matches('/'));
        if OP == 3 {
            v.db()?.execute(
                "DELETE FROM settings WHERE kind=? AND name=?",
                params![kind, n],
            )?;
        }
        if OP == 1 || OP == 2 {
            v.setting(kind, n, Some(doc.clone()))?;
        }
        Ok(Json(doc))
    })
    .await
}
pub fn routes() -> Router<App> {
    Router::new()
        .route("/certificates", get(list::<false>))
        .route("/certificates/{name}/create", post(issue::<0>))
        .route("/certificates/{name}/import", post(issue::<1>))
        .route("/certificates/{name}/pending/merge", post(issue::<2>))
        .route("/certificates/{name}/pending", get(fetch::<false, 1>))
        .route("/certificates/{name}/completed", get(fetch::<false, 1>))
        .route("/certificates/{name}/versions", get(list::<false>))
        .route(
            "/certificates/{name}/policy",
            get(fetch::<false, 2>).patch(patch::<true>),
        )
        .route(
            "/certificates/{name}",
            get(fetch::<false, 0>)
                .patch(patch::<false>)
                .delete(recycle::<true>),
        )
        .route(
            "/certificates/{name}/",
            get(fetch::<false, 0>).patch(patch::<false>),
        )
        .route(
            "/certificates/{name}/{version}",
            get(fetch::<false, 0>).patch(patch::<false>),
        )
        .route("/certificates/{name}/backup", post(backup))
        .route("/certificates/restore", post(restore))
        .route(
            "/certificates/issuers/{name}",
            put(settings::<1>)
                .get(settings::<0>)
                .patch(settings::<2>)
                .delete(settings::<3>),
        )
        .route(
            "/certificates/contacts",
            put(settings::<1>).get(settings::<0>).delete(settings::<3>),
        )
        .route("/deletedcertificates", get(list::<true>))
        .route(
            "/deletedcertificates/{name}",
            get(fetch::<true, 0>).delete(purge),
        )
        .route("/deletedcertificates/{name}/pending", get(fetch::<true, 1>))
        .route(
            "/deletedcertificates/{name}/recover",
            post(recycle::<false>),
        )
        .route(
            "/deletedcertificates/{name}/recover/pending",
            post(fetch::<false, 1>),
        )
}
