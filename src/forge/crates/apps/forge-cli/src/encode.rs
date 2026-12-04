//! URL encoding for query strings and path segments.

/// Percent-encodes `s` for a query value or a path segment.
pub(crate) fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_reserved_characters() {
        assert_eq!(enc("a b/c?d&e"), "a+b%2Fc%3Fd%26e");
        assert_eq!(enc("plain-name_1.2"), "plain-name_1.2");
    }
}
