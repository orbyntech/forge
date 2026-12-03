//! API-level enforcement: authentication, CSRF, Cedar authorization, audit.

mod auth;
mod mfa;
mod networking;
mod nodes;
mod resources;
mod vault;

use nodes::test_node;
