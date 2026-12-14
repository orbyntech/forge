use super::*;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 86_400_000;

#[test]
fn a_window_is_aligned_and_ends_with_the_bucket_of_now() {
    let now = Timestamp(1_000 * DAY + 5 * HOUR + 7);
    let w = TimeWindow::new(Some(Timestamp(now.0 - 3 * DAY)), now, BucketWidth::Day);
    assert_eq!(w, TimeWindow { from: Timestamp(997 * DAY), step_ms: DAY, count: 4 });
    assert_eq!(w.starts().collect::<Vec<_>>(), [997 * DAY, 998 * DAY, 999 * DAY, 1_000 * DAY]);

    // Without `since`: the last 48 hours, or the last 30 days.
    let w = TimeWindow::new(None, now, BucketWidth::Hour);
    assert_eq!((w.from.0, w.count), (1_000 * DAY + 5 * HOUR - 48 * HOUR, 49));
    assert_eq!(TimeWindow::new(None, now, BucketWidth::Day).count, 31);
}

#[test]
fn a_window_holds_at_most_200_buckets_and_never_starts_after_now() {
    let now = Timestamp(1_000 * DAY);
    let w = TimeWindow::new(Some(Timestamp(0)), now, BucketWidth::Hour);
    assert_eq!(w.count, MAX_BUCKETS);
    assert_eq!(w.from.0 + (w.count - 1) * HOUR, now.0);

    let w = TimeWindow::new(Some(Timestamp(now.0 + 10 * DAY)), now, BucketWidth::Day);
    assert_eq!((w.from, w.count), (now, 1));
}

#[test]
fn bucket_widths_read_from_their_names() {
    assert_eq!(serde_json::from_str::<BucketWidth>("\"hour\"").ok(), Some(BucketWidth::Hour));
    assert_eq!(serde_json::from_str::<BucketWidth>("\"day\"").ok(), Some(BucketWidth::Day));
    assert!(serde_json::from_str::<BucketWidth>("\"week\"").is_err());
}
