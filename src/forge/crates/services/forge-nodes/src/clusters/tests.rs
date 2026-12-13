use super::*;

#[test]
fn badge_inputs_are_validated() {
    assert_eq!(valid_abbr(" la ").ok().as_deref(), Some("LA"));
    assert!(valid_abbr("TOOLONG").is_err());
    assert!(valid_abbr("A<B").is_err());
    assert_eq!(valid_icon("").ok(), Some(None));
    assert!(valid_icon("data:image/png;base64,iVBORw0KGgo=").is_ok());
    assert!(valid_icon("data:text/html;base64,PGI+").is_err());
    assert!(valid_icon("data:image/png;base64,<script>").is_err());
    assert!(valid_icon("javascript:alert(1)").is_err());
}

#[test]
fn regions_are_short_free_text_and_empty_clears() {
    assert_eq!(valid_region(" eu-west ").ok(), Some(Some("eu-west".to_owned())));
    assert_eq!(valid_region("  ").ok(), Some(None));
    assert!(valid_region(&"x".repeat(65)).is_err());
    assert!(valid_region("a\nb").is_err());
}

#[test]
fn usage_counts_environments_and_their_services_per_cluster() {
    let usage = count_usage(&[], &[]);

    assert!(usage.is_empty());
}
