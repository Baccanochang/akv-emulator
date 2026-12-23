use akv_server::{Server, Vault};
use azure_core::{
    credentials::{AccessToken, TokenCredential, TokenRequestOptions},
    http::Transport,
};
use azure_security_keyvault_secrets::{
    ResourceExt, SecretClient, SecretClientOptions,
    models::{SecretClientGetSecretOptions, SetSecretParameters},
};
use futures::TryStreamExt;
use std::sync::Arc;
use time::OffsetDateTime;

#[derive(Debug)]
struct LocalCredential(String);
#[async_trait::async_trait]
impl TokenCredential for LocalCredential {
    async fn get_token(
        &self,
        scopes: &[&str],
        _: Option<TokenRequestOptions<'_>>,
    ) -> azure_core::Result<AccessToken> {
        assert_eq!(scopes, ["https://vault.azure.net/.default"]);
        Ok(AccessToken::new(
            self.0.clone(),
            OffsetDateTime::now_utc() + time::Duration::hours(1),
        ))
    }
}
#[tokio::test]
async fn official_rust_sdk() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let server = Server::start(Vault::open(dir.path())?, 0).await?;
    let url = format!("https://localhost:{}", server.port);
    let cert = reqwest::Certificate::from_pem(&std::fs::read(dir.path().join("localhost.pem"))?)?;
    let http = reqwest::Client::builder()
        .no_proxy()
        .add_root_certificate(cert)
        .build()?;
    let token = http
        .get(format!("{url}/token"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let mut options = SecretClientOptions {
        verify_challenge_resource: Some(false),
        ..Default::default()
    };
    let http = Arc::new(http);
    let credential = Arc::new(LocalCredential(token));
    options.client_options.transport = Some(Transport::new(http.clone()));
    let client = SecretClient::new(&url, credential.clone(), Some(options))?;
    let mut first = None;
    for value in ["one", "two"] {
        let params = SetSecretParameters {
            value: Some(value.into()),
            content_type: Some("text/plain".into()),
            ..Default::default()
        };
        let saved = client
            .set_secret("sdk-demo", params.try_into()?, None)
            .await?
            .into_model()?;
        if first.is_none() {
            first = saved.resource_id()?.version;
        }
    }
    let latest = client.get_secret("sdk-demo", None).await?.into_model()?;
    assert_eq!(latest.value, Some("two".into()));
    let old = client
        .get_secret(
            "sdk-demo",
            Some(SecretClientGetSecretOptions {
                secret_version: first,
                ..Default::default()
            }),
        )
        .await?
        .into_model()?;
    assert_eq!(old.value, Some("one".into()));
    let rows = client
        .list_secret_properties(None)?
        .try_collect::<Vec<_>>()
        .await?;
    assert_eq!(rows.len(), 1);
    {
        use azure_security_keyvault_keys::{
            KeyClient, KeyClientOptions, ResourceExt,
            models::{CreateKeyParameters, EncryptionAlgorithm, KeyOperationParameters, KeyType},
        };
        let mut options = KeyClientOptions {
            verify_challenge_resource: Some(false),
            ..Default::default()
        };
        options.client_options.transport = Some(Transport::new(http.clone()));
        let keys = KeyClient::new(&url, credential.clone(), Some(options))?;
        let params = CreateKeyParameters {
            kty: Some(KeyType::Rsa),
            key_size: Some(2048),
            ..Default::default()
        };
        let key = keys
            .create_key("sdk-key", params.try_into()?, None)
            .await?
            .into_model()?;
        let version = key.resource_id()?.version.unwrap();
        let mut b = KeyOperationParameters {
            algorithm: Some(EncryptionAlgorithm::RsaOaep256),
            value: Some(b"sample".to_vec()),
            ..Default::default()
        };
        b.value = keys
            .encrypt("sdk-key", b.clone().try_into()?, None)
            .await?
            .into_model()?
            .result;
        for id in [version.as_str(), ""] {
            let d = keys
                .decrypt("sdk-key", id, b.clone().try_into()?, None)
                .await?
                .into_model()?;
            assert_eq!(d.result, Some(b"sample".to_vec()));
        }
    }
    {
        use azure_security_keyvault_certificates::{
            CertificateClient, CertificateClientOptions, ResourceExt,
            models::CreateCertificateParameters,
        };
        let mut options = CertificateClientOptions {
            verify_challenge_resource: Some(false),
            ..Default::default()
        };
        options.client_options.transport = Some(Transport::new(http));
        let certs = CertificateClient::new(&url, credential, Some(options))?;
        let body = CreateCertificateParameters::default();
        let op = certs.begin_create_certificate("sdk-cert", body.try_into()?, None)?;
        let cert = tokio::time::timeout(std::time::Duration::from_secs(65), async { op.await })
            .await??
            .into_model()?;
        assert!(cert.resource_id()?.version.is_some());
    }
    server.stop().await;
    Ok(())
}
