use crate::http::App;
use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::collections::HashMap;

const TENANT: &str = "a0c2a3f5-e1b3-4d6a-9c41-2cdd1f2c7e0f";
const TOKEN: &str = "akv-local";
fn tenant() -> String {
    std::env::var("AZURE_TENANT_ID")
        .ok()
        .filter(|s| valid(s))
        .unwrap_or_else(|| TENANT.into())
}
fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'.')
}
pub async fn auth(State(port): State<u16>, req: Request, next: Next) -> Response {
    if req
        .headers()
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .is_some_and(|(scheme, t)| scheme.eq_ignore_ascii_case("Bearer") && t == TOKEN)
    {
        return next.run(req).await;
    }
    let challenge = format!(
        r#"Bearer authorization="https://localhost:{port}/{}", scope="https://vault.azure.net/.default", resource="https://vault.azure.net""#,
        tenant()
    );
    (StatusCode::UNAUTHORIZED,[("www-authenticate",challenge)],Json(json!({"error":{"code":"Unauthorized","message":"Local emulator bearer token required"}}))).into_response()
}
async fn discover(
    State((_, p)): State<App>,
    Query(q): Query<HashMap<String, String>>,
) -> Json<Value> {
    let host = format!("localhost:{p}");
    let id = q
        .get("authorization_endpoint")
        .and_then(|s| s.split('/').nth(3))
        .filter(|s| valid(s))
        .map(str::to_string)
        .unwrap_or_else(tenant);
    Json(
        json!({"tenant_discovery_endpoint":format!("https://{host}/{id}/v2.0/.well-known/openid-configuration"),"api_version":"1.1","metadata":[{"preferred_network":host,"preferred_cache":host,"aliases":[host]}]}),
    )
}
async fn config(
    State((_, p)): State<App>,
    Path(id): Path<String>,
) -> Result<Json<Value>, StatusCode> {
    if !valid(&id) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let authority = format!("https://localhost:{p}/{id}");
    Ok(Json(
        json!({"issuer":format!("{authority}/v2.0"),"authorization_endpoint":format!("{authority}/oauth2/v2.0/authorize"),"token_endpoint":format!("{authority}/oauth2/v2.0/token"),"jwks_uri":format!("{authority}/discovery/v2.0/keys"),"response_types_supported":["code","token"],"token_endpoint_auth_methods_supported":["client_secret_post","client_secret_basic"],"tenant_region_scope":"EMU","cloud_instance_name":format!("localhost:{p}")}),
    ))
}
async fn token() -> Json<Value> {
    Json(
        json!({"access_token":TOKEN,"token_type":"Bearer","expires_in":3600,"ext_expires_in":3600}),
    )
}
pub fn routes() -> Router<App> {
    Router::new()
        .route("/token", get(|| async { TOKEN }))
        .route("/common/discovery/instance", get(discover))
        .route(
            "/{tenant}/v2.0/.well-known/openid-configuration",
            get(config),
        )
        .route("/{tenant}/.well-known/openid-configuration", get(config))
        .route("/{tenant}/oauth2/v2.0/token", post(token))
        .route("/{tenant}/oauth2/token", post(token))
        .route(
            "/{tenant}/discovery/v2.0/keys",
            get(|| async { Json(json!({"keys":[]})) }),
        )
}
