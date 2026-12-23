use crate::{Entry, Error, Vault};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
pub(crate) type App = (Vault, std::sync::Arc<str>);
pub(crate) type Reply = Result<Json<Value>, Error>;

impl Error {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Invalid => "请求参数无效，请检查名称、值、属性、分页或备份",
            Self::Conflict => "同名资源已存在，请勿覆盖",
            Self::Deleted => "名称已在回收站中，请先恢复",
            Self::Missing => "找不到此版本，请刷新",
            Self::Storage => "数据库访问失败",
            Self::KeyMissing => "密钥或版本不存在",
            Self::Forbidden => "资源已禁用或不允许此操作",
        }
    }
}
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (code, text) = match self {
            Self::Invalid => (400, "BadParameter"),
            Self::Deleted | Self::Conflict => (409, "Conflict"),
            Self::Missing => (404, "SecretNotFound"),
            Self::Storage => (500, "InternalError"),
            Self::KeyMissing => (404, "KeyNotFound"),
            Self::Forbidden => (403, "Forbidden"),
        };
        (
            StatusCode::from_u16(code).unwrap(),
            Json(json!({"error":{"code":text,"message":self.message()}})),
        )
            .into_response()
    }
}
fn document(e: Entry, base: &str) -> Value {
    let mut obj = e.meta;
    obj["id"] = json!(format!("{base}/secrets/{}/{}", e.name, e.version));
    let attrs = &mut obj["attributes"];
    if attrs["enabled"].is_null() {
        attrs["enabled"] = json!(true)
    }
    attrs["created"] = json!(e.created);
    if attrs["updated"].is_null() {
        attrs["updated"] = json!(e.created)
    }
    attrs["recoveryLevel"] = json!("Recoverable+Purgeable");
    attrs["recoverableDays"] = json!(90);
    if let Some(value) = e.value {
        obj["value"] = json!(value)
    }
    if e.deleted {
        obj["deletedDate"] = json!(e.deleted_at);
        obj["scheduledPurgeDate"] = json!(e.deleted_at.map(|t| t + 90 * 86400));
        obj["recoveryId"] = json!(format!("{base}/deletedsecrets/{}", e.name))
    }
    obj
}
#[derive(Deserialize)]
struct Body {
    value: String,
    #[serde(flatten)]
    properties: Properties,
}
#[derive(Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Properties {
    #[serde(skip_serializing_if = "Option::is_none")]
    content_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    tags: Option<std::collections::BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attributes: Option<Attributes>,
}
#[derive(Deserialize, serde::Serialize)]
struct Attributes {
    #[serde(skip_serializing_if = "Option::is_none")]
    enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    exp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nbf: Option<i64>,
}
pub(crate) async fn query(f: impl FnOnce() -> Reply + Send + 'static) -> Reply {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Error::Storage)?
}

async fn put(State((v, p)): State<App>, Path(n): Path<String>, Json(body): Json<Body>) -> Reply {
    query(move || {
        Ok(Json(document(
            v.set(&n, &body.value, json!(body.properties))?,
            &p,
        )))
    })
    .await
}
async fn latest(State((v, p)): State<App>, Path(n): Path<String>) -> Reply {
    query(move || Ok(Json(document(v.read(&n, None, false)?, &p)))).await
}
async fn version(State((v, p)): State<App>, Path((n, id)): Path<(String, String)>) -> Reply {
    query(move || Ok(Json(document(v.read(&n, Some(&id), false)?, &p)))).await
}
async fn deleted(State((v, p)): State<App>, Path(n): Path<String>) -> Reply {
    query(move || Ok(Json(document(v.read(&n, None, true)?, &p)))).await
}
async fn change_deleted<const DELETE: bool>(
    State((v, p)): State<App>,
    Path(n): Path<String>,
) -> Reply {
    query(move || Ok(Json(document(v.toggle(&n, DELETE)?, &p)))).await
}
async fn patch(
    State((v, p)): State<App>,
    Path((name, id)): Path<(String, String)>,
    Json(props): Json<Properties>,
) -> Reply {
    query(move || Ok(Json(document(v.patch(&name, &id, json!(props))?, &p)))).await
}
async fn backup(State((v, _)): State<App>, Path(name): Path<String>) -> Reply {
    query(move || Ok(Json(json!({"value":v.backup(&name)?})))).await
}
async fn restore(State((v, p)): State<App>, Json(body): Json<Body>) -> Reply {
    query(move || Ok(Json(document(v.restore(&body.value)?, &p)))).await
}
async fn purge(State((v, _)): State<App>, Path(name): Path<String>) -> Result<StatusCode, Error> {
    tokio::task::spawn_blocking(move || v.purge(&name))
        .await
        .map_err(|_| Error::Storage)??;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
pub(crate) struct Page {
    #[serde(rename = "maxresults", alias = "maxResults")]
    limit: Option<usize>,
    #[serde(rename = "$skiptoken", alias = "$skipToken", default)]
    offset: usize,
    #[serde(rename = "api-version")]
    api: Option<String>,
}
impl Page {
    pub(crate) fn render(&self, base: &str, path: &str, rows: Vec<Value>) -> Reply {
        let limit = self.limit.unwrap_or(25);
        let api = self.api.as_deref().unwrap_or("7.4");
        if limit == 0
            || limit > 25
            || !api
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return Err(Error::Invalid);
        }
        let end = self.offset.saturating_add(limit);
        let more = rows.len() > end;
        let mut out =
            json!({"value":rows.into_iter().skip(self.offset).take(limit).collect::<Vec<_>>()});
        if more {
            out["nextLink"] = json!(format!(
                "{base}/{path}?api-version={api}&maxresults={limit}&$skiptoken={end}"
            ))
        }
        Ok(Json(out))
    }
}
async fn versions(
    State(app): State<App>,
    Path(name): Path<String>,
    Query(page): Query<Page>,
) -> Reply {
    query(move || items(app, Some(name), false, page)).await
}
async fn list<const DELETED: bool>(State(app): State<App>, Query(page): Query<Page>) -> Reply {
    query(move || items(app, None, DELETED, page)).await
}
fn items((v, p): App, name: Option<String>, deleted: bool, page: Page) -> Reply {
    let path = match &name {
        Some(n) => format!("secrets/{n}/versions"),
        None if deleted => "deletedsecrets".into(),
        None => "secrets".into(),
    };
    let rows = v
        .list(name.as_deref())?
        .into_iter()
        .filter(|e| e.deleted == deleted && (!deleted || e.meta["managed"] != true))
        .map(|e| document(e, &p))
        .collect();
    page.render(&p, &path, rows)
}
pub fn router(v: Vault, p: std::sync::Arc<str>, identity: axum::http::HeaderValue) -> Router {
    Router::new()
        .route("/secrets", get(list::<false>))
        .route(
            "/secrets/{name}",
            get(latest).put(put).delete(change_deleted::<true>),
        )
        .route("/secrets/{name}/versions", get(versions))
        .route("/secrets/{name}/{version}", get(version).patch(patch))
        .route("/deletedsecrets", get(list::<true>))
        .route("/deletedsecrets/{name}", get(deleted).delete(purge))
        .route(
            "/deletedsecrets/{name}/recover",
            post(change_deleted::<false>),
        )
        .route("/secrets/{name}/", get(latest))
        .route("/secrets/{name}/backup", post(backup))
        .route("/secrets/restore", post(restore))
        .merge(crate::keys::routes())
        .merge(crate::certificates::routes())
        .route_layer(middleware::from_fn_with_state(
            p.clone(),
            crate::oauth::auth,
        ))
        .route("/", get(|| async { "AKV Studio" }))
        .merge(crate::oauth::routes(identity))
        .with_state((v, p))
}
