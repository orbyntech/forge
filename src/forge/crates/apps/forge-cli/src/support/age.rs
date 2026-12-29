//! How long ago something was, in words.

/// `just now`, `40 s ago`, `3 min ago`, `5 h ago` or `4 days ago`.
pub(crate) fn ago(at: i64, now: i64) -> String {
    let seconds = (now - at).max(0) / 1_000;

    match seconds {
        0..5 => "just now".to_owned(),
        s if s < 90 => format!("{s} s ago"),
        s if s < 90 * 60 => format!("{} min ago", s / 60),
        s if s < 48 * 3_600 => format!("{} h ago", s / 3_600),
        s => format!("{} days ago", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_read_in_the_largest_useful_unit() {
        let words = [1, 40, 180, 5 * 3_600, 4 * 86_400].map(|s| ago(0, s * 1_000));
        assert_eq!(words, ["just now", "40 s ago", "3 min ago", "5 h ago", "4 days ago"]);
        assert_eq!(ago(9_000, 0), "just now", "a clock that runs behind");
    }
}
