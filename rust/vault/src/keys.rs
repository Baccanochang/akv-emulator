use crate::{
    Error, Vault,
    assets::{Asset, now, validate},
    http::{App, Page, Reply, query},
};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use rand::{RngCore, rngs::OsRng};
use rsa::{
    BigUint, Oaep, Pkcs1v15Encrypt, Pkcs1v15Sign, Pss, RsaPrivateKey, RsaPublicKey,
    pkcs8::{DecodePrivateKey, EncodePrivateKey},
    sha2::{Sha256, Sha384, Sha512},
    traits::PublicKeyParts,
};
use serde_json::{Value, json};
use std::collections::HashMap;

fn bytes(v: &Value) -> Result<Vec<u8>, Error> {
    B64.decode(v.as_str().ok_or(Error::Invalid)?)
        .map_err(|_| Error::Invalid)
}
pub(crate) fn number(v: &Value) -> Result<BigUint, Error> {
    Ok(BigUint::from_bytes_be(&bytes(v)?))
}
fn public(key: &RsaPublicKey) -> Value {
    json!({"kty":"RSA","n":B64.encode(key.n().to_bytes_be()),"e":B64.encode(key.e().to_bytes_be())})
}
fn parse_public(j: &Value) -> Result<RsaPublicKey, Error> {
    let n = number(&j["n"])?;
    if !(2048..=4096).contains(&n.bits()) {
        return Err(Error::Invalid);
    }
    RsaPublicKey::new(n, number(&j["e"])?).map_err(|_| Error::Invalid)
}
pub(crate) fn from_private(
    name: &str,
    private: &RsaPrivateKey,
    body: &Value,
) -> Result<Asset, Error> {
    let der = private.to_pkcs8_der().map_err(|_| Error::Storage)?;
    Ok(build(
        name,
        &private.to_public_key(),
        der.as_bytes().to_vec(),
        body,
    ))
}
fn build(name: &str, key: &RsaPublicKey, material: Vec<u8>, body: &Value) -> Asset {
    let mut doc = json!({"key":public(key),"attributes":{"enabled":true,"created":now(),"updated":now(),"recoveryLevel":"Recoverable+Purgeable","recoverableDays":90}});
    doc["key"]["key_ops"] = if material.is_empty() {
        json!(["encrypt", "verify", "wrapKey"])
    } else {
        json!([
            "encrypt",
            "decrypt",
            "sign",
            "verify",
            "wrapKey",
            "unwrapKey"
        ])
    };
    update(&mut doc, body);
    Asset::new(name, doc, material)
}
fn update(doc: &mut Value, body: &Value) {
    for k in ["enabled", "exp", "nbf", "exportable"] {
        if !body["attributes"][k].is_null() {
            doc["attributes"][k] = body["attributes"][k].clone()
        }
    }
    if body["tags"].is_object() {
        doc["tags"] = body["tags"].clone()
    }
    if body["key_ops"].is_array() {
        doc["key"]["key_ops"] = body["key_ops"].clone()
    }
    doc["attributes"]["updated"] = json!(now());
}
fn render(a: &Asset, p: &str, summary: bool, versioned: bool) -> Value {
    let mut doc = a.doc.clone();
    let id = if versioned {
        a.id("keys", p)
    } else {
        format!("{p}/keys/{}", a.name)
    };
    if summary {
        doc.as_object_mut().unwrap().remove("key");
        doc["kid"] = json!(id)
    } else {
        doc["key"]["kid"] = json!(id)
    }
    a.deleted_fields(&mut doc, "keys", p);
    doc
}
impl Vault {
    pub fn key_command(&self, action: &str, body: &Value, p: u16) -> Result<Value, Error> {
        let name = body["name"].as_str().unwrap_or("");
        let version = body["version"].as_str();
        match action {
            "list" => Ok(json!(self.keys(None, body["deleted"] == true, p)?)),
            "versions" => Ok(json!(self.keys(Some(name), false, p)?)),
            "get" => self.key(name, version, false, p),
            "create" | "import" => self.create_key(name, body, action == "import", p),
            "delete" | "recover" => self.recycle_key(name, action == "delete", p),
            "purge" => {
                self.purge_asset("keys", name)?;
                Ok(Value::Null)
            }
            "sign" | "verify" => self.key_operation(name, version, action, body, p),
            _ => Err(Error::Invalid),
        }
    }
    pub fn create_key(
        &self,
        name: &str,
        body: &Value,
        import: bool,
        p: u16,
    ) -> Result<Value, Error> {
        self.create_key_at(name, body, import, &format!("https://localhost:{p}"))
    }
    fn create_key_at(
        &self,
        name: &str,
        body: &Value,
        import: bool,
        p: &str,
    ) -> Result<Value, Error> {
        validate(name)?;
        let a = if import {
            let jwk = &body["key"];
            if jwk["kty"] != "RSA" {
                return Err(Error::Invalid);
            }
            let key = parse_public(jwk)?;
            let mut opts = body.clone();
            opts["key_ops"] = jwk["key_ops"].clone();
            if jwk["d"].is_null() {
                build(name, &key, vec![], &opts)
            } else {
                let d = number(&jwk["d"])?;
                let p = number(&jwk["p"])?;
                let q = number(&jwk["q"])?;
                if d.bits() > 4096 || p.bits() > 4096 || q.bits() > 4096 {
                    return Err(Error::Invalid);
                }
                let private =
                    RsaPrivateKey::from_components(key.n().clone(), key.e().clone(), d, vec![p, q])
                        .map_err(|_| Error::Invalid)?;
                private.validate().map_err(|_| Error::Invalid)?;
                from_private(name, &private, &opts)?
            }
        } else {
            if body["kty"] != "RSA" {
                return Err(Error::Invalid);
            }
            let bits = body["key_size"].as_u64().unwrap_or(2048);
            if !matches!(bits, 2048 | 3072 | 4096) {
                return Err(Error::Invalid);
            }
            let private =
                RsaPrivateKey::new(&mut OsRng, bits as usize).map_err(|_| Error::Storage)?;
            from_private(name, &private, body)?
        };
        let mut db = self.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM assets WHERE kind='certificates' AND name=?)",
            [name],
            |r| r.get::<_, bool>(0),
        )? {
            return Err(Error::Conflict);
        }
        a.save(&tx, "keys")?;
        tx.commit()?;
        Ok(render(&a, p, false, true))
    }
    pub fn keys(&self, name: Option<&str>, deleted: bool, p: u16) -> Result<Vec<Value>, Error> {
        self.keys_at(name, deleted, &format!("https://localhost:{p}"))
    }
    fn keys_at(&self, name: Option<&str>, deleted: bool, p: &str) -> Result<Vec<Value>, Error> {
        Ok(Asset::list(&self.db()?, "keys", name, deleted, false)?
            .iter()
            .filter(|a| !deleted || a.doc["managed"] != true)
            .map(|a| render(a, p, true, name.is_some() || deleted))
            .collect())
    }
    pub fn key(
        &self,
        name: &str,
        version: Option<&str>,
        deleted: bool,
        p: u16,
    ) -> Result<Value, Error> {
        self.key_at(name, version, deleted, &format!("https://localhost:{p}"))
    }
    fn key_at(
        &self,
        name: &str,
        version: Option<&str>,
        deleted: bool,
        p: &str,
    ) -> Result<Value, Error> {
        let a = Asset::get(&self.db()?, "keys", name, version, deleted)?;
        Ok(render(&a, p, false, true))
    }
    pub fn recycle_key(&self, name: &str, delete: bool, p: u16) -> Result<Value, Error> {
        self.recycle_key_at(name, delete, &format!("https://localhost:{p}"))
    }
    fn recycle_key_at(&self, name: &str, delete: bool, p: &str) -> Result<Value, Error> {
        Ok(render(
            &self.recycle_asset("keys", name, delete)?,
            p,
            false,
            true,
        ))
    }
    pub fn key_operation(
        &self,
        name: &str,
        version: Option<&str>,
        op: &str,
        b: &Value,
        p: u16,
    ) -> Result<Value, Error> {
        self.key_operation_at(name, version, op, b, &format!("https://localhost:{p}"))
    }
    fn key_operation_at(
        &self,
        name: &str,
        version: Option<&str>,
        op: &str,
        b: &Value,
        p: &str,
    ) -> Result<Value, Error> {
        let a = Asset::get(&self.db()?, "keys", name, version, false)?;
        let meta = &a.doc["attributes"];
        if meta["enabled"] == false
            || meta["exp"].as_u64().is_some_and(|exp| exp <= now())
            || meta["nbf"].as_u64().is_some_and(|nbf| nbf > now())
        {
            return Err(Error::Forbidden);
        }
        if op == "release" {
            // Local opaque simulator response. Never include private material in the response.
            return Ok(json!({"value":self.seal(b"release",&render(&a,p,false,true))?}));
        }
        let jwk = &a.doc["key"];
        let allowed = jwk["key_ops"].as_array().ok_or(Error::Invalid)?;
        if !allowed
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.eq_ignore_ascii_case(op)))
        {
            return Err(Error::Forbidden);
        }
        let public = parse_public(jwk)?;
        let private = || RsaPrivateKey::from_pkcs8_der(&a.material).map_err(|_| Error::Forbidden);
        let algorithm = b["alg"].as_str().ok_or(Error::Invalid)?;
        let data = bytes(&b["value"])?;
        macro_rules! crypt {
            ($pad:expr) => {
                if matches!(op, "encrypt" | "wrapkey") {
                    public.encrypt(&mut OsRng, $pad, &data)
                } else {
                    private()?.decrypt_blinded(&mut OsRng, $pad, &data)
                }
            };
        }
        macro_rules! signature {($pad:expr,$size:literal)=>{{
 let hash=if op=="verify"{bytes(&b["digest"])?}else{data.clone()};
 if hash.len()!=$size{return Err(Error::Invalid)}
 if op=="verify"{return Ok(json!({"value":public.verify($pad,&hash,&data).is_ok()}))}
 private()?.sign_with_rng(&mut OsRng,$pad,&hash)
 }}}
        let result = match op {
            "encrypt" | "decrypt" | "wrapkey" | "unwrapkey" => match algorithm {
                "RSA-OAEP" => crypt!(Oaep::new::<sha1::Sha1>()),
                "RSA-OAEP-256" => crypt!(Oaep::new::<Sha256>()),
                "RSA1_5" => crypt!(Pkcs1v15Encrypt),
                _ => return Err(Error::Invalid),
            },
            "sign" | "verify" => match algorithm {
                "RS256" => signature!(Pkcs1v15Sign::new::<Sha256>(), 32),
                "RS384" => signature!(Pkcs1v15Sign::new::<Sha384>(), 48),
                "RS512" => signature!(Pkcs1v15Sign::new::<Sha512>(), 64),
                "PS256" => signature!(Pss::new::<Sha256>(), 32),
                "PS384" => signature!(Pss::new::<Sha384>(), 48),
                "PS512" => signature!(Pss::new::<Sha512>(), 64),
                _ => return Err(Error::Invalid),
            },
            _ => return Err(Error::Invalid),
        }
        .map_err(|_| Error::Invalid)?;
        Ok(json!({"kid":a.id("keys",p),"value":B64.encode(result)}))
    }
}
type Params = Path<HashMap<String, String>>;
async fn read<const DELETED: bool>(State((v, p)): State<App>, Path(path): Params) -> Reply {
    query(move || {
        Ok(Json(v.key_at(
            &path["name"],
            path.get("version").map(String::as_str),
            DELETED,
            &p,
        )?))
    })
    .await
}
async fn create<const IMPORT: bool>(
    State((v, p)): State<App>,
    Path(name): Path<String>,
    Json(body): Json<Value>,
) -> Reply {
    query(move || Ok(Json(v.create_key_at(&name, &body, IMPORT, &p)?))).await
}
async fn patch(State((v, p)): State<App>, Path(path): Params, Json(body): Json<Value>) -> Reply {
    query(move || {
        let mut db = v.db()?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut a = Asset::get(
            &tx,
            "keys",
            &path["name"],
            path.get("version").map(String::as_str),
            false,
        )?;
        update(&mut a.doc, &body);
        a.update(&tx, "keys")?;
        tx.commit()?;
        Ok(Json(render(&a, &p, false, true)))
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
        let path = match n {
            Some(name) => format!("keys/{name}/versions"),
            None if DELETED => "deletedkeys".into(),
            None => "keys".into(),
        };
        page.render(&p, &path, v.keys_at(n, DELETED, &p)?)
    })
    .await
}
async fn recycle<const DELETE: bool>(State((v, p)): State<App>, Path(name): Path<String>) -> Reply {
    query(move || Ok(Json(v.recycle_key_at(&name, DELETE, &p)?))).await
}
async fn purge(State((v, _)): State<App>, Path(name): Path<String>) -> Result<StatusCode, Error> {
    let _ = query(move || {
        v.purge_asset("keys", &name)?;
        Ok(Json(Value::Null))
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
async fn operation(
    State((v, p)): State<App>,
    Path(path): Params,
    Json(body): Json<Value>,
) -> Reply {
    query(move || {
        Ok(Json(v.key_operation_at(
            &path["name"],
            path.get("version").map(String::as_str),
            &path["op"],
            &body,
            &p,
        )?))
    })
    .await
}
async fn backup(State((v, _)): State<App>, Path(name): Path<String>) -> Reply {
    query(move || Ok(Json(json!({"value":v.backup_asset("keys",&name)?})))).await
}
async fn restore(State((v, p)): State<App>, Json(body): Json<Value>) -> Reply {
    query(move || {
        Ok(Json(render(
            &v.restore_asset("keys", body["value"].as_str().ok_or(Error::Invalid)?)?,
            &p,
            false,
            true,
        )))
    })
    .await
}
async fn policy(State((v, p)): State<App>, Path(name): Path<String>) -> Reply {
    query(move || {
        let mut doc = v.setting("keys", &name, None)?;
        if doc.is_object() {
            doc["id"] = json!(format!("{p}/keys/{name}/rotationpolicy"));
        }
        Ok(Json(doc))
    })
    .await
}
async fn set_policy(
    State((v, p)): State<App>,
    Path(name): Path<String>,
    Json(mut body): Json<Value>,
) -> Reply {
    query(move || {
        Asset::get(&v.db()?, "keys", &name, None, false)?;
        if !body.is_object() || (!body["attributes"].is_null() && !body["attributes"].is_object()) {
            return Err(Error::Invalid);
        }
        body["id"] = json!(format!("{p}/keys/{name}/rotationpolicy"));
        body["attributes"]["updated"] = json!(now());
        Ok(Json(v.setting("keys", &name, Some(body))?))
    })
    .await
}
async fn rng(Json(body): Json<Value>) -> Reply {
    let n = body["count"]
        .as_u64()
        .filter(|n| *n <= 128)
        .ok_or(Error::Invalid)?;
    let mut data = vec![0; n as usize];
    OsRng.fill_bytes(&mut data);
    Ok(Json(json!({"value":B64.encode(data)})))
}
pub fn routes() -> Router<App> {
    Router::new()
        .route("/rng", post(rng))
        .route("/keys", get(list::<false>))
        .route(
            "/keys/{name}",
            get(read::<false>)
                .patch(patch)
                .put(create::<true>)
                .delete(recycle::<true>),
        )
        .route("/keys/{name}/", get(read::<false>).patch(patch))
        .route("/keys/{name}/create", post(create::<false>))
        .route("/keys/{name}/versions", get(list::<false>))
        .route("/keys/{name}/backup", post(backup))
        .route("/keys/restore", post(restore))
        .route("/keys/{name}/rotationpolicy", get(policy).put(set_policy))
        .route(
            "/keys/{name}/{op}",
            post(operation).get(read_op).patch(patch_op),
        )
        .route("/keys/{name}/{version}/{op}", post(operation))
        .route("/keys/{name}//{op}", post(operation))
        .route("/deletedkeys", get(list::<true>))
        .route("/deletedkeys/{name}", get(read::<true>).delete(purge))
        .route("/deletedkeys/{name}/recover", post(recycle::<false>))
}
async fn read_op(s: State<App>, Path(mut path): Params) -> Reply {
    path.insert("version".into(), path["op"].clone());
    read::<false>(s, Path(path)).await
}
async fn patch_op(s: State<App>, Path(mut path): Params, b: Json<Value>) -> Reply {
    path.insert("version".into(), path["op"].clone());
    patch(s, Path(path), b).await
}
