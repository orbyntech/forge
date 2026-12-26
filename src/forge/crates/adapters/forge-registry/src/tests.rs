use crate::token::realm_trusted;
use crate::*;

#[test]
fn image_refs_name_the_registry_repository_and_tag() {
    let r = ImageRef::parse("nginx").unwrap();
    assert_eq!((r.host.as_str(), r.repo.as_str(), r.tag.as_str()), ("docker.io", "library/nginx", "latest"));
    assert_eq!(r.base(), "https://registry-1.docker.io/v2/library/nginx");
    let r = ImageRef::parse("ghcr.io/acme/api:latest").unwrap();
    assert_eq!((r.host.as_str(), r.repo.as_str(), r.tag.as_str()), ("ghcr.io", "acme/api", "latest"));
    let r = ImageRef::parse("registry.example.test:5000/team/app:v2").unwrap();
    assert_eq!((r.host.as_str(), r.repo.as_str(), r.tag.as_str()), ("registry.example.test:5000", "team/app", "v2"));
    assert!(ImageRef::parse("app@sha256:abc").is_err(), "a pinned digest never moves");
}

#[test]
fn token_challenges_become_https_urls() {
    let c = r#"Bearer realm="https://ghcr.io/token",service="ghcr.io",scope="repository:acme/api:pull""#;
    assert_eq!(
        token_url(c).as_deref(),
        Some("https://ghcr.io/token?service=ghcr.io&scope=repository%3Aacme%2Fapi%3Apull")
    );
    assert_eq!(token_url(r#"Bearer realm="http://inside/token""#), None, "plain HTTP is refused");
    assert_eq!(token_url("Basic realm=x"), None);
}

#[test]
fn credentials_go_only_to_the_registry_or_docker_hubs_token_service() {
    let ghcr = ImageRef::parse("ghcr.io/acme/api").unwrap();
    assert!(realm_trusted(&ghcr, "https://ghcr.io/token?service=ghcr.io"));
    assert!(!realm_trusted(&ghcr, "https://attacker.example.test/token"), "another host gets nothing");
    assert!(!realm_trusted(&ghcr, "https://ghcr.io.attacker.example.test/token"));
    let hub = ImageRef::parse("nginx").unwrap();
    assert!(realm_trusted(&hub, "https://auth.docker.io/token?service=registry.docker.io"));
    let own = ImageRef::parse("registry.example.test:5000/team/app").unwrap();
    assert!(realm_trusted(&own, "https://registry.example.test:5000/auth"));
    assert!(!realm_trusted(&own, "https://registry.example.test/auth"), "the port is part of the host");
    assert!(!realm_trusted(&own, "not a url"));
}

#[test]
fn only_allowed_registries_are_asked() {
    let other = ImageRef::parse("registry.example.test/team/app").unwrap();
    assert!(registry_allowed(&other, false).is_err(), "an image changed to an unknown registry is held");
    assert!(registry_allowed(&other, true).is_ok());
    assert!(registry_allowed(&ImageRef::parse("ghcr.io/acme/api").unwrap(), false).is_ok());
}
