mod assets;
mod backup;
mod cert_format;
mod certificates;
mod config;
mod http;
mod keys;
pub mod migrate;
mod oauth;
mod store;
#[cfg(feature = "web-ui")]
mod web;
use axum_server::{Handle, tls_rustls::RustlsConfig};
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
};
pub use store::{Entry, Error, Vault};

pub fn directory() -> anyhow::Result<PathBuf> {
    if let Some(path) = std::env::var_os("AKV_DATA_DIR") {
        return Ok(path.into());
    }
    Ok(directories::BaseDirs::new()
        .ok_or_else(|| anyhow::anyhow!("No user directory"))?
        .data_local_dir()
        .join("AKV-Studio"))
}
pub fn port() -> anyhow::Result<u16> {
    let port = std::env::var("AKV_PORT")
        .unwrap_or_else(|_| "4997".into())
        .parse()?;
    anyhow::ensure!(port != 0, "Invalid AKV_PORT");
    Ok(port)
}
pub struct Server {
    handle: Handle<SocketAddr>,
    pub task: tokio::task::JoinHandle<std::io::Result<()>>,
    pub port: u16,
}
impl Server {
    pub async fn start(vault: Vault, port: u16) -> anyhow::Result<Self> {
        Self::listen(vault, port, false, false).await
    }
    pub async fn listen(
        vault: Vault,
        port: u16,
        web: bool,
        container: bool,
    ) -> anyhow::Result<Self> {
        Self::configured(vault, port, web, container, config::Config::from_env()?).await
    }
    async fn configured(
        vault: Vault,
        port: u16,
        web: bool,
        container: bool,
        config: config::Config,
    ) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !web || cfg!(feature = "web-ui"),
            "Rebuild with --features web-ui"
        );
        let ip = if container {
            [0, 0, 0, 0]
        } else {
            [127, 0, 0, 1]
        };
        let listener = TcpListener::bind(SocketAddr::from((ip, port)))?;
        let port = listener.local_addr()?.port();
        listener.set_nonblocking(true)?;
        let (origin, host) = config::origin(config.origin.as_deref(), port)?;
        let mut names = vec!["localhost".to_owned(), "127.0.0.1".to_owned()];
        if !names.contains(&host) {
            names.push(host);
        }
        let cert = vault.0.with_file_name("localhost.pem");
        let key = cert.with_extension("key");
        let recovery = format!(
            "Back up localhost.pem and localhost.key in {}, then remove or replace both and restart. Update JVM trust after regeneration.",
            cert.parent().unwrap().display()
        );
        let existing = (cert.try_exists()?, key.try_exists()?);
        anyhow::ensure!(
            existing.0 == existing.1,
            "Incomplete TLS file pair. {recovery}"
        );
        if !existing.0 {
            let pair = rcgen::generate_simple_self_signed(names)?;
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            use std::io::Write;
            options
                .open(&key)?
                .write_all(pair.signing_key.serialize_pem().as_bytes())?;
            options.open(&cert)?.write_all(pair.cert.pem().as_bytes())?;
        } else {
            fs::read(&cert)
                .map_err(anyhow::Error::from)
                .and_then(|bytes| config::check_sans(&bytes, &names))
                .map_err(|e| anyhow::anyhow!("{e}. {recovery}"))?;
        }
        let tls = RustlsConfig::from_pem_file(cert, key)
            .await
            .map_err(|e| anyhow::anyhow!("Invalid TLS pair: {e}. {recovery}"))?;
        let handle = Handle::new();
        let server = axum_server::from_tcp_rustls(listener, tls)?.handle(handle.clone());
        let app = http::router(vault.clone(), origin, config.identity);
        #[cfg(feature = "web-ui")]
        let app = if web {
            app.merge(web::routes(vault, port))
        } else {
            app
        };
        let task = tokio::spawn(server.serve(app.into_make_service()));
        Ok(Self { handle, task, port })
    }
    pub async fn stop(self) {
        self.handle.shutdown();
        let _ = self.task.await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn stop_releases_port_and_reuses_identity() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let server = Server::start(vault.clone(), 0).await.unwrap();
        let port = server.port;
        let cert = dir.path().join("localhost.pem");
        let original = fs::read(&cert).unwrap();
        assert!(Server::start(vault.clone(), port).await.is_err());
        server.stop().await;
        let restarted = Server::start(vault, port).await.unwrap();
        assert_eq!(fs::read(cert).unwrap(), original);
        restarted.stop().await;
    }
}

#[cfg(test)]
mod identity_tests;
