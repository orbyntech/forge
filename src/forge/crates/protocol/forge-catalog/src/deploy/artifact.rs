//! The artifact a release deploys: an image, a git commit or an archive.

use serde::{Deserialize, Serialize};

use super::ArtifactSpec;
use super::DocError;
use crate::apps::Runtime;

fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn https_url(s: &str) -> bool {
    s.starts_with("https://") && s.len() <= 2048 && !s.bytes().any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
}

impl ArtifactSpec {
    /// The artifact as the release records it.
    pub fn resolve(&self, runtime: Runtime) -> Result<ArtifactRef, DocError> {
        let count =
            usize::from(self.image.is_some()) + usize::from(self.git.is_some()) + usize::from(self.archive.is_some());

        if count != 1 {
            return Err(DocError::new("spec.artifact", "exactly one of image, git and archive"));
        }

        if let Some(image) = &self.image {
            if runtime != Runtime::Container {
                return Err(DocError::new("spec.artifact.image", "an image needs runtime: container"));
            }

            let (name, inline_digest) = match image.split_once('@') {
                Some((n, d)) => (n.to_owned(), Some(d.to_owned())),
                None => (image.clone(), None),
            };

            let digest = match (inline_digest, &self.digest) {
                (Some(a), Some(b)) if a != *b => {
                    return Err(DocError::new("spec.artifact.digest", "differs from the digest in image"));
                }
                (Some(a), _) => Some(a),
                (None, b) => b.clone(),
            };

            if let Some(d) = &digest
                && !d.strip_prefix("sha256:").is_some_and(|h| hex(h, 64))
            {
                return Err(DocError::new("spec.artifact.digest", "sha256: and 64 lower-case hex digits"));
            }

            let probe = format!("{name}{}", digest.as_ref().map(|d| format!("@{d}")).unwrap_or_default());
            if !crate::apps::valid_image_ref(&probe) {
                return Err(DocError::new("spec.artifact.image", "not an image reference"));
            }

            return Ok(ArtifactRef::Image { image: name, digest });
        }

        if runtime == Runtime::Container {
            return Err(DocError::new("spec.artifact", "a container runs an image"));
        }

        if let Some(g) = &self.git {
            if !https_url(&g.repo) {
                return Err(DocError::new("spec.artifact.git.repo", "an https:// URL"));
            }

            if !hex(&g.commit, 40) {
                return Err(DocError::new("spec.artifact.git.commit", "the full 40-character commit SHA, lower case"));
            }

            if !valid_subpath(&g.path) {
                return Err(DocError::new("spec.artifact.git.path", "a relative folder without .."));
            }

            return Ok(ArtifactRef::Git { repo: g.repo.clone(), commit: g.commit.clone(), path: g.path.clone() });
        }

        let Some(a) = &self.archive else { return Err(DocError::new("spec.artifact", "missing")) };
        if !https_url(&a.url) {
            return Err(DocError::new("spec.artifact.archive.url", "an https:// URL"));
        }

        if !hex(&a.sha256, 64) {
            return Err(DocError::new("spec.artifact.archive.sha256", "64 lower-case hex digits"));
        }

        if a.strip_components > 8 {
            return Err(DocError::new("spec.artifact.archive.stripComponents", "at most 8"));
        }

        if ArchiveKind::of(&a.url).is_none() {
            return Err(DocError::new("spec.artifact.archive.url", "a .tar.gz, .tgz, .tar or .zip file"));
        }

        Ok(ArtifactRef::Archive { url: a.url.clone(), sha256: a.sha256.clone(), strip_components: a.strip_components })
    }
}

/// A relative path without `.` or `..` components (empty is allowed).
#[must_use]
pub fn valid_subpath(p: &str) -> bool {
    p.is_empty()
        || (p.len() <= 256
            && !p.starts_with('/')
            && !p.split('/').any(|c| c == ".." || c == ".")
            && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'.')))
}

/// What a release runs, as recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ArtifactRef {
    /// `image` without a digest: the tag is resolved to one when the first
    /// node pulls it, and every other node then pulls that digest.
    Image {
        image: String,
        digest: Option<String>,
    },
    Git {
        repo: String,
        commit: String,
        path: String,
    },
    Archive {
        url: String,
        sha256: String,
        strip_components: u32,
    },
}

impl ArtifactRef {
    /// The image reference a node pulls: by digest when known.
    #[must_use]
    pub fn image_ref(&self) -> Option<String> {
        match self {
            Self::Image { image, digest: Some(d) } => {
                // `repo:tag@sha256:…` pulls by digest; the tag is kept for people.
                Some(format!("{image}@{d}"))
            }
            Self::Image { image, digest: None } => Some(image.clone()),
            _ => None,
        }
    }

    /// One line for lists: `ghcr.io/acme/web@sha256:abc123…`, `git abc1234`, …
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Image { image, digest: Some(d) } => format!("{image}@{}", &d[..d.len().min(19)]),
            Self::Image { image, digest: None } => image.clone(),
            Self::Git { repo, commit, .. } => format!("{repo}#{}", &commit[..commit.len().min(12)]),
            Self::Archive { url, sha256, .. } => format!("{url} ({})", &sha256[..sha256.len().min(12)]),
        }
    }

    /// Native artifacts are unpacked into a release folder on each node.
    #[must_use]
    pub const fn staged(&self) -> bool {
        matches!(self, Self::Git { .. } | Self::Archive { .. })
    }

    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Image { .. } => "image",
            Self::Git { .. } => "git",
            Self::Archive { .. } => "archive",
        }
    }

    /// Checks what a node is asked to fetch (the node checks again).
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Image { image, digest } => {
                if !crate::apps::valid_image_ref(image) {
                    return Err("not an image reference".into());
                }

                if digest.as_deref().is_some_and(|d| !d.strip_prefix("sha256:").is_some_and(|h| hex(h, 64))) {
                    return Err("the digest must be sha256: and 64 hex digits".into());
                }
            }
            Self::Git { repo, commit, path } => {
                if !https_url(repo) || repo.contains(['\'', '"', ' ']) {
                    return Err("the repository must be an https:// URL".into());
                }

                if !hex(commit, 40) {
                    return Err("the commit must be a full 40-character SHA".into());
                }

                if !valid_subpath(path) {
                    return Err("the path must be a relative folder without ..".into());
                }
            }
            Self::Archive { url, sha256, strip_components } => {
                if !https_url(url) {
                    return Err("the archive must be an https:// URL".into());
                }

                if !hex(sha256, 64) {
                    return Err("sha256 must be 64 lower-case hex digits".into());
                }

                if *strip_components > 8 {
                    return Err("strip at most 8 leading folders".into());
                }

                if ArchiveKind::of(url).is_none() {
                    return Err("the archive must be a .tar.gz, .tgz, .tar or .zip".into());
                }
            }
        }

        Ok(())
    }
}

/// How an archive is unpacked, from its URL's path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    TarGz,
    Tar,
    Zip,
}

impl ArchiveKind {
    #[must_use]
    pub fn of(url: &str) -> Option<Self> {
        let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
        if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
            Some(Self::TarGz)
        } else if path.ends_with(".tar") {
            Some(Self::Tar)
        } else if path.ends_with(".zip") {
            Some(Self::Zip)
        } else {
            None
        }
    }
}
