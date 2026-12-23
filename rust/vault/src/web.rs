//! Optional same-origin management UI. No trust-store or process control commands.
use crate::{
    Error, Vault,
    http::{Reply, query},
};
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use include_dir::{Dir, include_dir};
use serde_json::{Value, json};
static DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../web/dist");
fn file(path: &str) -> Response {
    let Some(f) = DIST.get_file(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = if path.ends_with(".js") {
        "text/javascript"
    } else if path.ends_with(".css") {
        "text/css"
    } else {
        "text/html; charset=utf-8"
    };
    ([(header::CONTENT_TYPE,mime),(header::CACHE_CONTROL,"no-store"),(header::CONTENT_SECURITY_POLICY,"default-src 'self'; frame-ancestors 'none'; style-src 'self' 'unsafe-inline'; object-src 'none'; base-uri 'none'")],f.contents()).into_response()
}
pub fn routes(v: Vault, p: u16) -> Router {
    Router::new()
        .route("/admin/", get(|| async { file("index.html") }))
        .route("/admin", get(|| async { file("index.html") }))
        .route(
            "/assets/{file}",
            get(|Path(f): Path<String>| async move { file(&format!("assets/{f}")) }),
        )
        .route("/admin/api/{command}", post(command))
        .with_state((v, p))
}
async fn command(
    State((v, p)): State<(Vault, u16)>,
    Path(cmd): Path<String>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    Json(args): Json<Value>,
) -> Reply {
    let header = |k: &str| headers.get(k).and_then(|s| s.to_str().ok()).unwrap_or("");
    let host = uri
        .authority()
        .map(|s| s.as_str())
        .unwrap_or_else(|| header("host"));
    if ![format!("localhost:{p}"), format!("127.0.0.1:{p}")].contains(&host.to_string())
        || header("origin") != format!("https://{host}")
        || header("x-akv-studio") != "1"
    {
        return Err(Error::Forbidden);
    }
    query(move || {
        let name = args["name"].as_str().unwrap_or("");
        let action = args["action"].as_str().unwrap_or("");
        let data = match cmd.as_str() {
            "service" => json!({"running":true,"port":p,"dir":"Web · localhost"}),
            "list" => json!(v.list(args["name"].as_str())?),
            "reveal" => json!(
                v.read(
                    name,
                    Some(args["version"].as_str().ok_or(Error::Invalid)?),
                    false
                )?
                .value
            ),
            "save" => {
                v.put(name, args["value"].as_str().ok_or(Error::Invalid)?)?;
                Value::Null
            }
            "recycle" => {
                v.toggle(name, args["deleted"].as_bool().ok_or(Error::Invalid)?)?;
                Value::Null
            }
            "purge" => {
                v.purge(name)?;
                Value::Null
            }
            "keys" => v.key_command(action, &args["body"], p)?,
            "certificates" => v.certificate_command(action, &args["body"], p)?,
            _ => return Err(Error::Forbidden),
        };
        Ok(Json(data))
    })
    .await
}
