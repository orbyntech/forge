//! Ingress types shared by the control plane's crates (S10).

use crate::CertificateId;

/// AAD binding a sealed certificate key to its certificate.
#[must_use]
pub fn certificate_aad(id: CertificateId) -> String {
    format!("tls-certificate:{id}")
}
