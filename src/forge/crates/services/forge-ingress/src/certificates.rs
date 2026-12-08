//! Uploaded TLS certificates for ingress endpoints: checking an upload and
//! matching names against it. The private key is sealed by the caller.

use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer};

/// What the upload contains, once checked.
#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    pub domains: Vec<String>,
    pub issuer: String,
    pub not_before: i64,
    pub not_after: i64,
    pub fingerprint: String,
    /// The chain re-encoded as clean PEM (leaf first).
    pub chain_pem: String,
}

/// Checks a chain and key: parseable PEM, the key matches the leaf, the leaf
/// is currently valid. Returns what the console shows.
pub fn parse(chain_pem: &str, key_pem: &str, now_ms: i64) -> Result<Parsed, String> {
    if chain_pem.len() > 64 * 1024 || key_pem.len() > 16 * 1024 {
        return Err("certificate or key too large".into());
    }

    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(chain_pem.as_bytes())
        .collect::<Result<_, _>>()
        .map_err(|_| "the certificate is not valid PEM".to_owned())?;
    let leaf = certs.first().ok_or("no certificate found (expected -----BEGIN CERTIFICATE-----)")?;
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes())
        .map_err(|_| "the private key is not valid PEM (PKCS#8, PKCS#1 or SEC1, unencrypted)".to_owned())?;

    let (_, x) = x509_parser::parse_x509_certificate(leaf.as_ref()).map_err(|_| "the certificate cannot be parsed")?;
    let signing = rustls::crypto::ring::default_provider()
        .key_provider
        .load_private_key(key)
        .map_err(|_| "unsupported private key type (RSA, ECDSA P-256/P-384 or Ed25519)".to_owned())?;
    let spki = signing.public_key().ok_or("cannot derive the public key from the private key")?;
    if spki.as_ref() != x.tbs_certificate.subject_pki.raw {
        return Err("the private key does not belong to this certificate".into());
    }

    let not_before = x.validity().not_before.timestamp() * 1000;
    let not_after = x.validity().not_after.timestamp() * 1000;
    if not_after <= now_ms {
        return Err("the certificate has expired".into());
    }

    let mut domains: Vec<String> = x
        .subject_alternative_name()
        .ok()
        .flatten()
        .map(|san| {
            san.value
                .general_names
                .iter()
                .filter_map(|n| match n {
                    x509_parser::extensions::GeneralName::DNSName(d) => Some(d.to_ascii_lowercase()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();

    if domains.is_empty() {
        domains = x.subject().iter_common_name().filter_map(|c| c.as_str().ok()).map(str::to_ascii_lowercase).collect();
    }

    let issuer = x
        .issuer()
        .iter_organization()
        .chain(x.issuer().iter_common_name())
        .filter_map(|a| a.as_str().ok())
        .next()
        .unwrap_or("unknown")
        .to_owned();
    let fingerprint = hex::encode(ring::digest::digest(&ring::digest::SHA256, leaf.as_ref()));

    let b64 = |der: &[u8]| {
        use base64::Engine;
        let s = base64::engine::general_purpose::STANDARD.encode(der);
        let lines: Vec<&str> = s.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
        format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n", lines.join("\n"))
    };
    let chain_pem = certs.iter().map(|c| b64(c.as_ref())).collect::<String>();

    Ok(Parsed { domains, issuer, not_before, not_after, fingerprint, chain_pem })
}

/// Whether `cert_domains` covers `name` (exact, or one-label wildcard).
#[must_use]
pub fn covers(cert_domains: &[String], name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    cert_domains.iter().any(|d| {
        d == &name
            || d.strip_prefix("*.").is_some_and(|base| name.split_once('.').is_some_and(|(_, rest)| rest == base))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn self_signed(names: &[&str]) -> (String, String) {
        let c = rcgen::generate_simple_self_signed(names.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>()).unwrap();
        (c.cert.pem(), c.signing_key.serialize_pem())
    }

    #[test]
    fn accepts_a_matching_pair_and_reports_names() {
        let (crt, key) = self_signed(&["shop.example.com", "*.shop.example.com"]);
        let p = parse(&crt, &key, 0).unwrap();
        assert_eq!(p.domains, vec!["shop.example.com", "*.shop.example.com"]);
        assert_eq!(p.fingerprint.len(), 64);
        assert!(p.not_after > p.not_before);
        assert!(covers(&p.domains, "shop.example.com"));
        assert!(covers(&p.domains, "api.shop.example.com"));
        assert!(!covers(&p.domains, "a.b.shop.example.com"));
        assert!(!covers(&p.domains, "example.com"));
    }

    #[test]
    fn rejects_mismatched_keys_garbage_and_expired() {
        let (crt, _) = self_signed(&["a.example.com"]);
        let (_, other_key) = self_signed(&["b.example.com"]);
        assert!(parse(&crt, &other_key, 0).unwrap_err().contains("does not belong"));
        assert!(parse("nope", &other_key, 0).is_err());
        let (crt, key) = self_signed(&["a.example.com"]);
        assert!(parse(&crt, &key, i64::MAX).unwrap_err().contains("expired"));
    }
}
