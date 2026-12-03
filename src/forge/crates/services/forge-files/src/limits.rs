//! Size and lifetime limits for uploads and archives.

/// How long an upload session may stay unfinished.
pub const UPLOAD_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// How long a temporary download archive stays readable (nodes remove
/// them after an hour too).
pub const ARCHIVE_TTL_MS: i64 = 60 * 60 * 1000;

/// Largest upload accepted.
pub const MAX_UPLOAD_BYTES: u64 = 50 * 1024 * 1024 * 1024;
