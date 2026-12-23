use crate::Error;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use p12_keystore::{
    Certificate, KeyStore, KeyStoreEntry, Pkcs12ImportPolicy, PrivateKey, PrivateKeyChain,
};
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, KeyUsagePurpose as Usage};
use rsa::{
    RsaPrivateKey,
    pkcs1::{DecodeRsaPrivateKey, EncodeRsaPublicKey},
    pkcs8::{DecodePrivateKey, EncodePrivateKey},
    traits::PublicKeyParts,
};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use time::{Duration, OffsetDateTime};
use x509_parser::parse_x509_certificate;

pub const PEM: &str = "application/x-pem-file";
pub const PFX: &str = "application/x-pkcs12";
pub struct Bundle {
    pub key: RsaPrivateKey,
    pub chain: Vec<Vec<u8>>,
    pub format: &'static str,
    pub csr: Option<String>,
}
fn invalid<T>(_: T) -> Error {
    Error::Invalid
}
pub fn decode(v: &str) -> Result<Vec<u8>, Error> {
    if v.trim_start().starts_with("-----BEGIN") {
        return Ok(v.as_bytes().to_vec());
    }
    STANDARD
        .decode(v)
        .or_else(|_| URL_SAFE_NO_PAD.decode(v))
        .map_err(invalid)
}
fn dn(subject: &str) -> Result<DistinguishedName, Error> {
    let mut dn = DistinguishedName::new();
    for part in subject.split(',') {
        let (field, value) = part.trim().split_once('=').ok_or(Error::Invalid)?;
        if value.is_empty() {
            return Err(Error::Invalid);
        }
        let kind = match field.to_ascii_uppercase().as_str() {
            "CN" => DnType::CommonName,
            "C" => DnType::CountryName,
            "ST" => DnType::StateOrProvinceName,
            "O" => DnType::OrganizationName,
            "OU" => DnType::OrganizationalUnitName,
            "L" => DnType::LocalityName,
            _ => return Err(Error::Invalid),
        };
        dn.push(kind, value);
    }
    Ok(dn)
}
impl Bundle {
    pub fn generate(name: &str, policy: &Value) -> Result<Self, Error> {
        let bits = policy["key_props"]["key_size"].as_u64().unwrap_or(2048);
        if !matches!(bits, 2048 | 3072 | 4096)
            || policy["key_props"]["kty"].as_str().unwrap_or("RSA") != "RSA"
        {
            return Err(Error::Invalid);
        }
        let x = &policy["x509_props"];
        let months = x["validity_months"].as_i64().unwrap_or(12);
        if !(1..=1200).contains(&months) {
            return Err(Error::Invalid);
        }
        let mut names = vec![];
        for field in ["dns_names", "ip_addresses"] {
            if let Some(values) = x["sans"][field].as_array() {
                for n in values {
                    names.push(n.as_str().ok_or(Error::Invalid)?.to_owned())
                }
            }
        }
        let mut params = CertificateParams::new(names).map_err(invalid)?;
        params.distinguished_name = dn(x["subject"].as_str().unwrap_or(&format!("CN={name}")))?;
        params.not_before = OffsetDateTime::now_utc() - Duration::minutes(1);
        params.not_after = OffsetDateTime::now_utc() + Duration::days(365 * months / 12);
        if let Some(usage) = x["key_usage"].as_array() {
            for u in usage {
                params.key_usages.push(
                    match u.as_str().unwrap_or("").to_ascii_lowercase().as_str() {
                        "digitalsignature" => Usage::DigitalSignature,
                        "keyencipherment" => Usage::KeyEncipherment,
                        "dataencipherment" => Usage::DataEncipherment,
                        "keyagreement" => Usage::KeyAgreement,
                        "keycertsign" => Usage::KeyCertSign,
                        "crlsign" => Usage::CrlSign,
                        "nonrepudiation" | "contentcommitment" => Usage::ContentCommitment,
                        "encipheronly" => Usage::EncipherOnly,
                        "decipheronly" => Usage::DecipherOnly,
                        _ => return Err(Error::Invalid),
                    },
                )
            }
        }
        let key = RsaPrivateKey::new(&mut rand::rngs::OsRng, bits as usize).map_err(invalid)?;
        let der = key.to_pkcs8_der().map_err(invalid)?;
        let pair = KeyPair::try_from(der.as_bytes()).map_err(invalid)?;
        let csr = STANDARD.encode(params.serialize_request(&pair).map_err(invalid)?.der());
        let cert = params.self_signed(&pair).map_err(invalid)?;
        let format = if policy["secret_props"]["contentType"] == PEM {
            PEM
        } else {
            PFX
        };
        Ok(Self {
            key,
            chain: vec![cert.der().to_vec()],
            format,
            csr: Some(csr),
        })
    }
    pub fn import(data: &[u8], password: &str) -> Result<Self, Error> {
        if data.starts_with(b"-----BEGIN") {
            let mut key = None;
            let mut chain = vec![];
            for part in pem::parse_many(data).map_err(invalid)? {
                match part.tag() {
                    "CERTIFICATE" => chain.push(part.into_contents()),
                    "PRIVATE KEY" => {
                        key = Some(RsaPrivateKey::from_pkcs8_der(part.contents()).map_err(invalid)?)
                    }
                    "RSA PRIVATE KEY" => {
                        key = Some(RsaPrivateKey::from_pkcs1_der(part.contents()).map_err(invalid)?)
                    }
                    _ => return Err(Error::Invalid),
                }
            }
            Ok(Self {
                key: key.ok_or(Error::Invalid)?,
                chain,
                format: PEM,
                csr: None,
            })
        } else {
            let store = KeyStore::from_pkcs12(data, password, Pkcs12ImportPolicy::Strict)
                .map_err(invalid)?;
            let (_, chain) = store.private_key_chain().ok_or(Error::Invalid)?;
            let key = RsaPrivateKey::from_pkcs8_der(chain.key().as_der()).map_err(invalid)?;
            Ok(Self {
                key,
                chain: chain.certs().iter().map(|c| c.as_der().to_vec()).collect(),
                format: PFX,
                csr: None,
            })
        }
    }
    pub fn info(&self) -> Result<Value, Error> {
        let der = self.chain.first().ok_or(Error::Invalid)?;
        let (_, cert) = parse_x509_certificate(der).map_err(invalid)?;
        let public = self.key.to_public_key().to_pkcs1_der().map_err(invalid)?;
        if public.as_bytes() != cert.public_key().subject_public_key.data.as_ref()
            || !(2048..=4096).contains(&self.key.n().bits())
        {
            return Err(Error::Invalid);
        }
        let now = crate::assets::now();
        Ok(
            json!({"cer":STANDARD.encode(der),"x5t":URL_SAFE_NO_PAD.encode(Sha1::digest(der)),
 "attributes":{"enabled":true,"created":now,"updated":now,"nbf":cert.validity().not_before.timestamp(),"exp":cert.validity().not_after.timestamp(),"recoveryLevel":"Recoverable+Purgeable","recoverableDays":90},
 "policy":{"issuer":{"name":"Unknown"},"x509_props":{"subject":cert.subject().to_string()},"key_props":{"kty":"RSA","key_size":self.key.n().bits(),"exportable":true},"secret_props":{"contentType":self.format}}}),
        )
    }
    pub fn export(&self, name: &str) -> Result<String, Error> {
        let der = self.key.to_pkcs8_der().map_err(invalid)?;
        if self.format == PEM {
            let mut parts = vec![pem::Pem::new("PRIVATE KEY", der.as_bytes())];
            for cert in &self.chain {
                parts.push(pem::Pem::new("CERTIFICATE", cert.as_slice()))
            }
            Ok(pem::encode_many(&parts))
        } else {
            let mut store = KeyStore::new();
            let certs = self
                .chain
                .iter()
                .map(|c| Certificate::from_der(c))
                .collect::<Result<Vec<_>, _>>()
                .map_err(invalid)?;
            let chain = PrivateKeyChain::new(
                name,
                PrivateKey::from_der(der.as_bytes()).map_err(invalid)?,
                certs,
            );
            store.add_entry(name, KeyStoreEntry::PrivateKeyChain(chain));
            Ok(STANDARD.encode(store.writer("").write().map_err(invalid)?))
        }
    }
}
