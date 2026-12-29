use super::parse_time_back;

#[test]
fn a_time_is_a_date_epoch_ms_or_back_from_now() {
    assert_eq!(parse_time_back("--from", "2026-11-20T02:00Z").ok(), Some(1_795_140_000_000));
    assert_eq!(parse_time_back("--from", " 2026-11-20T04:00:00+02:00 ").ok(), Some(1_795_140_000_000));
    assert_eq!(parse_time_back("--from", "1795140000000").ok(), Some(1_795_140_000_000));

    let (day, hour) = (parse_time_back("--from", "1d").unwrap(), parse_time_back("--from", "1h").unwrap());
    assert!((hour - day - 23 * 3_600_000).abs() < 60_000, "{day} {hour}");
}

#[test]
fn other_text_is_refused_by_the_flag_s_name() {
    // The last one ends in a letter of two bytes.
    for bad in ["", "d", "-5m", "7w", "tomorrow", "2026-11-20", "2026-11-20T02:00", "99999999999d", "7ä"] {
        let e = parse_time_back("--from", bad).unwrap_err().to_string();
        assert!(e.contains("--from") && e.contains("2026-11-20T02:00Z"), "{bad}: {e}");
    }
}
