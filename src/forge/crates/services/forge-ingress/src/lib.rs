//! Ingress for Orbyn Forge (S10): sites and their endpoints, routing,
//! ingress profiles and DNS, TLS certificates and their renewal. Services
//! take ports; the HTTP handlers stay in `forge-server`.

pub mod certificates;
pub mod endpoints;
pub mod error;
pub mod node_addresses;
pub mod profiles;
pub mod routing;
pub mod sites;
pub mod tls_certificates;
pub mod unhealthy;

pub use error::{IngressError, IngressResult};
