//! What a certificate a web server serves is good for.

use crate::{PkiError, ca::pem_to_der};

/// The names and the end of a served certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServedCertificate {
    /// The DNS names it covers, in lower case.
    pub domains: Vec<String>,
    /// When it ends: epoch ms, and as text in UTC.
    pub not_after: i64,
    pub expiry: String,
}

/// Reads the first certificate of a PEM chain. No signature is checked.
pub fn served_certificate(chain_pem: &str) -> Result<ServedCertificate, PkiError> {
    use x509_parser::extensions::GeneralName;

    let der = pem_to_der(chain_pem)?;
    let (_, cert) = x509_parser::parse_x509_certificate(&der).map_err(|e| PkiError::Parse(e.to_string()))?;
    let names = cert.subject_alternative_name().map_err(|e| PkiError::Parse(e.to_string()))?;
    let domains = names
        .into_iter()
        .flat_map(|n| &n.value.general_names)
        .filter_map(|n| match n {
            GeneralName::DNSName(d) => Some(d.to_ascii_lowercase()),
            _ => None,
        })
        .collect();
    let end = cert.validity().not_after.to_datetime();

    Ok(ServedCertificate {
        domains,
        not_after: end.unix_timestamp() * 1000,
        expiry: format!("{} {:02}:{:02}:{:02}+00:00", end.date(), end.hour(), end.minute(), end.second()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chain_tells_its_names_and_end() {
        let mut p = rcgen::CertificateParams::new(vec!["Shop.example.com".into(), "*.example.net".into()]).unwrap();
        p.not_after = rcgen::date_time_ymd(2030, 2, 8);
        let key = rcgen::KeyPair::generate().unwrap();
        let pem = p.self_signed(&key).unwrap().pem();
        let other = rcgen::generate_simple_self_signed(vec!["ca.example.org".into()]).unwrap().cert.pem();

        let c = served_certificate(&format!("{pem}{other}")).unwrap();
        assert_eq!(c.domains, ["shop.example.com", "*.example.net"]);
        assert_eq!((c.expiry.as_str(), c.not_after), ("2030-02-08 00:00:00+00:00", 1_896_739_200_000));
        assert!(served_certificate("nothing").is_err());
    }
}
