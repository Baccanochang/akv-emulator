use super::*;
use config::{Config, origin};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

const HOST: &str = "localhost.vault.azure.net";
const BASE: &str = "https://localhost.vault.azure.net";

#[test]
fn configuration() {
    assert_eq!(&*origin(None, 4997).unwrap().0, "https://localhost:4997");
    for (input, expected, host) in [
        ("https://LOCALHOST.vault.azure.net:443/", BASE, HOST),
        (
            "https://127.0.0.1:8443",
            "https://127.0.0.1:8443",
            "127.0.0.1",
        ),
        ("https://[::1]", "https://[::1]", "::1"),
    ] {
        let (base, name) = origin(Some(input), 4997).unwrap();
        assert_eq!(&*base, expected);
        assert_eq!(name, host);
    }
    for bad in [
        "",
        "http://x",
        "https://",
        "https://a/b",
        "https://x//",
        "https://a?",
        "https://a#b",
        "https://a@b",
        "https://a:",
        "https://a:0",
        "https://a:65536",
        "https://a:xyz",
        "https://a\r\nHeader: injected",
        "https://a\\b",
        "https://a..b",
        "https://*.x",
        "https://256.0.0.1",
        "https://a%0a",
        "https://a\"",
    ] {
        assert!(origin(Some(bad), 443).is_err(), "{bad:?}");
    }
    for bad in ["", " bad", "bad\nheader"] {
        assert!(Config::new(None, Some(bad.into())).is_err());
    }
}

#[tokio::test]
async fn preserve_files() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let vault = Vault::open(dir.path())?;
    let start = |base: Option<&str>| {
        Server::configured(
            vault.clone(),
            0,
            false,
            false,
            Config::new(base.map(String::from), None).unwrap(),
        )
    };
    start(None).await?.stop().await;
    let cert = dir.path().join("localhost.pem");
    let key = cert.with_extension("key");
    let original = (fs::read(&cert)?, fs::read(&key)?);
    let e = start(Some(BASE)).await.err().unwrap().to_string();
    assert!(
        e.contains(HOST) && e.contains("Back up") && e.contains("restart"),
        "{e}"
    );
    assert_eq!((fs::read(&cert)?, fs::read(&key)?), original);
    fs::remove_file(&key)?;
    assert!(start(None).await.is_err());
    assert!(!key.exists());
    let other = rcgen::KeyPair::generate()?.serialize_pem();
    fs::write(&key, &other)?;
    assert!(start(None).await.is_err());
    assert_eq!(fs::read_to_string(&key)?, other);
    fs::write(&cert, "broken")?;
    assert!(start(None).await.is_err());
    assert_eq!(fs::read_to_string(&cert)?, "broken");
    Ok(())
}

async fn json(req: reqwest::RequestBuilder) -> anyhow::Result<Value> {
    Ok(serde_json::from_str(
        &req.send().await?.error_for_status()?.text().await?,
    )?)
}

#[tokio::test]
async fn managed_identity() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let v = Vault::open(dir.path())?;
    for bad in ["", "bad_name", "\u{4e2d}", &"x".repeat(128)] {
        assert!(v.put(bad, "test").is_err());
    }
    for name in ["a", "B-2", &"x".repeat(127)] {
        v.put(name, "https://localhost:4997").unwrap();
    }
    let start = |header| {
        Server::configured(
            v.clone(),
            0,
            false,
            false,
            Config::new(Some(BASE.into()), header).unwrap(),
        )
    };
    let server = start(None).await?;
    let cert = fs::read(dir.path().join("localhost.pem"))?;
    let client = |port| {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        reqwest::Client::builder()
            .no_proxy()
            .resolve(HOST, addr)
            .resolve("bad.test", addr)
            .add_root_certificate(reqwest::Certificate::from_pem(&cert).unwrap())
            .build()
            .unwrap()
    };
    let c = client(server.port);
    assert!(c.get("https://bad.test/token").send().await.is_err());
    let msi = format!("{BASE}/msi/token?api-version=2019-08-01");
    let header = "X-IDENTITY-HEADER";
    let default = "local-akv-identity-header";
    let request = |url: &str| c.get(url).header(header, default);
    let denied = request(&format!("{BASE}/secrets"))
        .header("Host", "evil.test")
        .header("X-Forwarded-Host", "evil.test")
        .send()
        .await?;
    assert_eq!(denied.status(), 401);
    let challenge = denied.headers()["www-authenticate"].to_str()?;
    assert!(
        challenge.contains(&format!("authorization=\"{BASE}/"))
            && challenge.contains("resource=\"https://vault.azure.net\"")
            && challenge.contains("scope=\"https://vault.azure.net/.default\"")
    );
    for req in [
        c.get(&msi),
        c.get(&msi).header(header, "bad").bearer_auth("akv-local"),
        request(&msi).header(header, default),
    ] {
        assert_eq!(req.send().await?.status(), 401);
    }
    for query in [
        "",
        "?api-version=bad",
        "?api-version=2019-08-01&client_id=a&client_id=b",
    ] {
        assert_eq!(
            request(&format!("{BASE}/msi/token{query}"))
                .send()
                .await?
                .status(),
            400
        );
    }
    let now = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            + 3600
    };
    let before = now();
    let token = json(request(&msi)).await?;
    assert!((before..=now()).contains(&token["expires_on"].as_str().unwrap().parse::<u64>()?));
    assert_eq!(token["client_id"], "");
    assert_eq!(token["resource"], "https://vault.azure.net");
    assert_eq!(token["token_type"], "Bearer");
    assert_eq!(token["access_token"], "akv-local");
    let custom = json(request(&format!(
        "{msi}&client_id=abc&mi_res_id=x&object_id=y&resource=https%3A%2F%2Fexample.com"
    )))
    .await?;
    assert_eq!(custom["client_id"], "abc");
    assert_eq!(custom["resource"], "https://example.com");
    let bearer = token["access_token"].as_str().unwrap();
    let get = |path: &str| c.get(format!("{BASE}/{path}")).bearer_auth(bearer);
    let first = json(get("secrets?maxresults=1")).await?;
    let link = first["nextLink"].as_str().unwrap();
    assert!(link.starts_with(&format!("{BASE}/secrets?")));
    let next = json(c.get(link).bearer_auth(bearer)).await?;
    assert_ne!(first["value"][0]["id"], next["value"][0]["id"]);
    let item = json(get("secrets/a")).await?;
    assert_eq!(item["value"], "https://localhost:4997");
    assert!(
        item["id"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{BASE}/secrets/a/"))
    );
    for name in ["bad_name", "\u{4e2d}", &"x".repeat(128)] {
        assert_eq!(
            c.put(format!("{BASE}/secrets/{name}"))
                .bearer_auth(bearer)
                .header("content-type", "application/json")
                .body(r#"{"value":"test"}"#)
                .send()
                .await?
                .status(),
            400
        );
    }
    let deleted = json(c.delete(format!("{BASE}/secrets/a")).bearer_auth(bearer)).await?;
    assert_eq!(deleted["recoveryId"], format!("{BASE}/deletedsecrets/a"));
    let recovered = json(
        c.post(format!("{BASE}/deletedsecrets/a/recover"))
            .bearer_auth(bearer),
    )
    .await?;
    assert_eq!(recovered["id"], item["id"]);
    let post = |path: &str, body: &str| {
        c.post(format!("{BASE}/{path}"))
            .bearer_auth(bearer)
            .header("content-type", "application/json")
            .body(body.to_owned())
    };
    for name in ["a", &"x".repeat(127)] {
        let version = json(
            c.put(format!("{BASE}/secrets/{name}"))
                .bearer_auth(bearer)
                .header("content-type", "application/json")
                .body(r#"{"value":"v2"}"#),
        )
        .await?;
        assert!(
            version["id"]
                .as_str()
                .unwrap()
                .starts_with(&format!("{BASE}/secrets/{name}/"))
        );
    }
    let versions = json(get("secrets/a/versions?maxresults=1")).await?;
    assert!(
        versions["nextLink"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{BASE}/secrets/a/versions?"))
    );
    let backup = json(post("secrets/a/backup", "{}")).await?;
    json(c.delete(format!("{BASE}/secrets/a")).bearer_auth(bearer)).await?;
    c.delete(format!("{BASE}/deletedsecrets/a"))
        .bearer_auth(bearer)
        .send()
        .await?
        .error_for_status()?;
    let restored = json(post("secrets/restore", &backup.to_string())).await?;
    assert!(
        restored["id"]
            .as_str()
            .unwrap()
            .starts_with(&format!("{BASE}/secrets/a/"))
    );
    let policy = r#"{"policy":{"issuer":{"name":"Self"},"x509_props":{"subject":"CN=localhost"}}}"#;
    let pending = json(post("certificates/site/create", policy)).await?;
    assert_eq!(pending["id"], format!("{BASE}/certificates/site/pending"));
    let issued = json(get("certificates/site")).await?;
    for (key, kind) in [("id", "certificates"), ("kid", "keys"), ("sid", "secrets")] {
        assert!(
            issued[key]
                .as_str()
                .unwrap()
                .starts_with(&format!("{BASE}/{kind}/site/"))
        );
    }
    assert_eq!(issued["sid"], json(get("secrets/site")).await?["id"]);
    assert_eq!(issued["kid"], json(get("keys/site")).await?["key"]["kid"]);
    let discovery = json(get(
        "common/discovery/instance?authorization_endpoint=https://evil.test/custom/oauth2",
    ))
    .await?;
    assert_eq!(discovery["metadata"][0]["preferred_network"], HOST);
    assert_eq!(
        discovery["tenant_discovery_endpoint"],
        format!("{BASE}/custom/v2.0/.well-known/openid-configuration")
    );
    for prefix in ["", "v2.0/"] {
        let cfg = json(get(&format!(
            "custom/{prefix}.well-known/openid-configuration"
        )))
        .await?;
        for key in [
            "issuer",
            "authorization_endpoint",
            "token_endpoint",
            "jwks_uri",
        ] {
            assert!(
                cfg[key]
                    .as_str()
                    .unwrap()
                    .starts_with(&format!("{BASE}/custom/"))
            );
        }
        let oauth = json(c.post(format!("{BASE}/custom/oauth2/{prefix}token"))).await?;
        assert_eq!(oauth["expires_in"], 3600);
    }
    assert_eq!(get("token").send().await?.text().await?, bearer);
    server.stop().await;
    let server = start(Some("custom".into())).await?;
    assert_eq!(fs::read(dir.path().join("localhost.pem"))?, cert);
    let c = client(server.port);
    assert_eq!(
        c.get(&msi).header(header, default).send().await?.status(),
        401
    );
    assert_eq!(
        c.get(&msi).header(header, "custom").send().await?.status(),
        200
    );
    server.stop().await;
    Ok(())
}
