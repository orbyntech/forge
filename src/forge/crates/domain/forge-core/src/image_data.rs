//! Images people upload to the console, as base64 data URLs.

/// The image types the console accepts.
const TYPES: [&str; 5] = ["image/png", "image/jpeg", "image/webp", "image/gif", "image/svg+xml"];

/// An accepted image: its type and its still encoded content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageData<'a> {
    pub mime: &'static str,
    pub base64: &'a str,
}

/// Why a data URL is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ImageDataError {
    #[error("image is larger than {} KB", .0 / 1024)]
    TooLarge(usize),
    #[error("image must be a PNG, JPEG, WebP, GIF or SVG data URL")]
    NotAnImage,
}

/// Parses `data:image/…;base64,…` of at most `max` bytes. SVG is allowed:
/// the console shows these with `<img>`, where scripts in an SVG never run.
pub fn parse(url: &str, max: usize) -> Result<ImageData<'_>, ImageDataError> {
    if url.len() > max {
        return Err(ImageDataError::TooLarge(max));
    }

    let (head, base64) = url.split_once(";base64,").ok_or(ImageDataError::NotAnImage)?;
    let mime = head.strip_prefix("data:").and_then(|m| TYPES.into_iter().find(|t| *t == m));
    let encoded = base64.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));

    match mime {
        Some(mime) if encoded => Ok(ImageData { mime, base64 }),
        _ => Err(ImageDataError::NotAnImage),
    }
}
