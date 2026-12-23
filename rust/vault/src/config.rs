use anyhow::{Context, Result, ensure};
use axum::http::{HeaderValue, uri::Authority};
use std::{net::IpAddr, sync::Arc};

pub(crate) struct Config {
    pub origin: Option<String>,
    pub identity: HeaderValue,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        fn get(name: &str) -> Result<Option<String>> {
            std::env::var_os(name)
                .map(|s| {
                    s.into_string()
                        .map_err(|_| anyhow::anyhow!("Invalid {name}"))
                })
                .transpose()
        }
        Self::new(get("AKV_PUBLIC_ORIGIN")?, get("AKV_IDENTITY_HEADER")?)
    }

    pub fn new(origin: Option<String>, header: Option<String>) -> Result<Self> {
        let value = header.as_deref().unwrap_or("local-akv-identity-header");
        ensure!(
            !value.is_empty()
                && value.trim() == value
                && value.bytes().all(|b| b == b' ' || b.is_ascii_graphic()),
            "Invalid AKV_IDENTITY_HEADER"
        );
        let mut identity = HeaderValue::from_str(value).context("Invalid AKV_IDENTITY_HEADER")?;
        identity.set_sensitive(true);
        Ok(Self { origin, identity })
    }
}

pub(crate) fn origin(input: Option<&str>, port: u16) -> Result<(Arc<str>, String)> {
    let Some(input) = input else {
        return Ok((
            format!("https://localhost:{port}").into(),
            "localhost".into(),
        ));
    };
    let error = "Invalid AKV_PUBLIC_ORIGIN: expected https://host[:port] without credentials, path, query or fragment";
    let raw = input.strip_prefix("https://").context(error)?;
    let raw = raw.strip_suffix('/').unwrap_or(raw);
    ensure!(
        raw.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b)),
        error
    );
    let authority = raw.parse::<Authority>().context(error)?;
    let name = authority.host();
    let suffix = &raw[name.len()..];
    let port = if suffix.is_empty() {
        443
    } else {
        let digits = suffix.strip_prefix(':').context(error)?;
        ensure!(digits.bytes().all(|b| b.is_ascii_digit()), error);
        let n = digits.parse::<u16>().context(error)?;
        ensure!(n != 0, error);
        n
    };
    let (host, mut endpoint) = if name.starts_with('[') {
        let ip = name
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .context(error)?
            .parse::<std::net::Ipv6Addr>()
            .context(error)?;
        (ip.to_string(), format!("[{ip}]"))
    } else {
        ensure!(
            name.len() <= 253
                && name.split('.').all(|s| (1..=63).contains(&s.len())
                    && !s.starts_with('-')
                    && !s.ends_with('-')
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')),
            error
        );
        ensure!(
            name.bytes().any(|b| b.is_ascii_alphabetic())
                || name.parse::<std::net::Ipv4Addr>().is_ok(),
            error
        );
        (name.to_ascii_lowercase(), name.to_ascii_lowercase())
    };
    if port != 443 {
        endpoint.push_str(&format!(":{port}"));
    }
    Ok((format!("https://{endpoint}").into(), host))
}

pub(crate) fn check_sans(bytes: &[u8], names: &[String]) -> Result<()> {
    use x509_parser::prelude::*;
    let (_, pem) = parse_x509_pem(bytes).map_err(|_| anyhow::anyhow!("Invalid localhost.pem"))?;
    let cert = pem.parse_x509()?;
    let san = cert
        .subject_alternative_name()?
        .context("Missing SAN extension")?;
    for host in names {
        let found =
            san.value
                .general_names
                .iter()
                .any(|name| match (host.parse::<IpAddr>(), name) {
                    (Ok(IpAddr::V4(ip)), GeneralName::IPAddress(bytes)) => *bytes == ip.octets(),
                    (Ok(IpAddr::V6(ip)), GeneralName::IPAddress(bytes)) => *bytes == ip.octets(),
                    (Err(_), GeneralName::DNSName(s)) => s.eq_ignore_ascii_case(host),
                    _ => false,
                });
        ensure!(found, "Missing SAN for {host}");
    }
    Ok(())
}
