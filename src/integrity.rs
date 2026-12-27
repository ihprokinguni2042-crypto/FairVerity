//! Authenticate a release manifest before checking explicitly listed game files.

use crate::crypto::{SignedText, is_lower_hex};
use ed25519_dalek::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, io};
use thiserror::Error;

const DOMAIN: &[u8] = b"FairVerity/manifest/v1\0";
const SCHEMA: u32 = 1;
const MAX_FILES: usize = 4_096;
const MAX_PATH_BYTES: usize = 384;
const MAX_PAYLOAD_BYTES: usize = 2 * 1024 * 1024;
const MAX_ENVELOPE_BYTES: usize = 2 * MAX_PAYLOAD_BYTES + 1024;

/// Release metadata and the paths, byte lengths, and digests covered by its signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: u32,
    pub release: String,
    pub files: Vec<ManifestFile>,
}

/// One file addressed by a relative path with slash separators.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestFile {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

/// An envelope preserving the exact signed JSON payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SignedManifest(SignedText);

/// A manifest authenticated using the caller's trusted public key and expected release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedManifest(Manifest);

#[derive(Debug, Error)]
pub enum IntegrityError {
    #[error("invalid manifest: {0}")]
    InvalidManifest(&'static str),
    #[error("the manifest does not match the expected release")]
    WrongRelease,
    #[error("invalid manifest signature")]
    InvalidSignature,
    #[error("invalid manifest JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("cannot open the game directory: {0}")]
    GameRoot(#[source] io::Error),
    #[error("cannot build a manifest for {path}: {status:?}")]
    BuildFile { path: String, status: FileStatus },
}

/// The comparison result for a single signed entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FileStatus {
    Match,
    Missing,
    UnsafePath,
    Unreadable,
    ChangedWhileReading,
    SizeMismatch { actual_bytes: u64 },
    DigestMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileCheck {
    pub path: String,
    #[serde(flatten)]
    pub result: FileStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IntegrityReport {
    files: Vec<FileCheck>,
}

impl IntegrityReport {
    pub fn files(&self) -> &[FileCheck] {
        &self.files
    }

    pub fn all_match(&self) -> bool {
        self.files
            .iter()
            .all(|file| file.result == FileStatus::Match)
    }
}

impl Manifest {
    /// Sign a structurally valid manifest with a release key held by the caller.
    pub fn sign(&self, key: &SigningKey) -> Result<SignedManifest, IntegrityError> {
        self.validate()?;
        let payload = serde_json::to_string(self)?;
        validate_payload_len(payload.len())?;
        Ok(SignedManifest(SignedText::sign(DOMAIN, payload, key)))
    }

    fn validate(&self) -> Result<(), IntegrityError> {
        if self.schema != SCHEMA {
            return Err(IntegrityError::InvalidManifest("unsupported schema"));
        }
        validate_entries(
            &self.release,
            self.files.len(),
            self.files.iter().map(|file| file.path.as_str()),
        )?;
        if self
            .files
            .iter()
            .any(|file| !is_lower_hex(&file.sha256, 64))
        {
            return Err(IntegrityError::InvalidManifest("invalid SHA-256 digest"));
        }
        Ok(())
    }
}

impl SignedManifest {
    /// Decode a bounded JSON envelope. Use `verify` before trusting its contents.
    pub fn from_json(json: &[u8]) -> Result<Self, IntegrityError> {
        if json.len() > MAX_ENVELOPE_BYTES {
            return Err(IntegrityError::InvalidManifest("envelope is too large"));
        }
        Ok(serde_json::from_slice(json)?)
    }

    /// Authenticate the exact payload and require the release selected by the caller.
    pub fn verify(
        &self,
        key: &VerifyingKey,
        expected_release: &str,
    ) -> Result<VerifiedManifest, IntegrityError> {
        validate_payload_len(self.0.payload.len())?;
        if !self.0.verifies(DOMAIN, key) {
            return Err(IntegrityError::InvalidSignature);
        }
        let manifest: Manifest = serde_json::from_str(&self.0.payload)?;
        manifest.validate()?;
        if manifest.release != expected_release {
            return Err(IntegrityError::WrongRelease);
        }
        Ok(VerifiedManifest(manifest))
    }
}

impl VerifiedManifest {
    pub fn manifest(&self) -> &Manifest {
        &self.0
    }
}

fn validate_payload_len(len: usize) -> Result<(), IntegrityError> {
    if len == 0 || len > MAX_PAYLOAD_BYTES {
        return Err(IntegrityError::InvalidManifest("invalid payload length"));
    }
    Ok(())
}

fn validate_entries<'a>(
    release: &str,
    file_count: usize,
    paths: impl Iterator<Item = &'a str>,
) -> Result<(), IntegrityError> {
    let valid_release = (1..=128).contains(&release.len())
        && release
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte));
    if !valid_release {
        return Err(IntegrityError::InvalidManifest(
            "invalid release identifier",
        ));
    }
    if !(1..=MAX_FILES).contains(&file_count) {
        return Err(IntegrityError::InvalidManifest("invalid file count"));
    }
    let mut seen = HashSet::with_capacity(file_count);
    for path in paths {
        if !valid_path(path) {
            return Err(IntegrityError::InvalidManifest("unsafe relative path"));
        }
        if !seen.insert(path.to_ascii_lowercase()) {
            return Err(IntegrityError::InvalidManifest("duplicate path"));
        }
    }
    Ok(())
}

fn valid_path(path: &str) -> bool {
    (1..=MAX_PATH_BYTES).contains(&path.len())
        && path.split('/').all(|segment| {
            (1..=255).contains(&segment.len())
                && !segment.ends_with(['.', ' '])
                && segment
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"._- ".contains(&byte))
        })
}

#[cfg(target_os = "linux")]
mod local_files {
    use super::*;
    use rustix::{
        fs::{CWD, Mode, OFlags, ResolveFlags, openat2},
        io::Errno,
    };
    use sha2::{Digest, Sha256};
    use std::{
        fs::{File, Metadata},
        io::Read,
        os::unix::fs::MetadataExt,
        path::Path,
    };

    const SCOPE: ResolveFlags = ResolveFlags::BENEATH
        .union(ResolveFlags::NO_SYMLINKS)
        .union(ResolveFlags::NO_XDEV);

    impl Manifest {
        /// Hash only the supplied paths underneath a staged game installation on Linux.
        pub fn from_directory(
            root: &Path,
            release: &str,
            paths: &[&str],
        ) -> Result<Self, IntegrityError> {
            validate_entries(release, paths.len(), paths.iter().copied())?;
            let root = open_root(root)?;
            let mut files = Vec::with_capacity(paths.len());
            for &path in paths {
                let (bytes, sha256) =
                    measure(&root, path, None).map_err(|status| IntegrityError::BuildFile {
                        path: path.to_owned(),
                        status,
                    })?;
                files.push(ManifestFile {
                    path: path.to_owned(),
                    bytes,
                    sha256,
                });
            }
            files.sort_unstable_by(|left, right| left.path.cmp(&right.path));
            Ok(Self {
                schema: SCHEMA,
                release: release.to_owned(),
                files,
            })
        }
    }

    impl VerifiedManifest {
        /// Compare the authenticated entries against a game installation on Linux.
        pub fn verify_files(&self, root: &Path) -> Result<IntegrityReport, IntegrityError> {
            let root = open_root(root)?;
            let files = self
                .0
                .files
                .iter()
                .map(|expected| {
                    let result = match measure(&root, &expected.path, Some(expected.bytes)) {
                        Ok((_, digest)) if digest == expected.sha256 => FileStatus::Match,
                        Ok(_) => FileStatus::DigestMismatch,
                        Err(status) => status,
                    };
                    FileCheck {
                        path: expected.path.clone(),
                        result,
                    }
                })
                .collect();
            Ok(IntegrityReport { files })
        }
    }

    fn open_root(root: &Path) -> Result<File, IntegrityError> {
        let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::CLOEXEC;
        openat2(CWD, root, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS)
            .map(File::from)
            .map_err(|error| IntegrityError::GameRoot(error.into()))
    }

    fn measure(
        root: &File,
        path: &str,
        expected_bytes: Option<u64>,
    ) -> Result<(u64, String), FileStatus> {
        let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY;
        let file = openat2(root, path, flags, Mode::empty(), SCOPE)
            .map(File::from)
            .map_err(path_status)?;
        let before = file.metadata().map_err(|_| FileStatus::Unreadable)?;
        if !before.is_file() || before.nlink() != 1 {
            return Err(FileStatus::UnsafePath);
        }
        if expected_bytes.is_some_and(|expected| expected != before.len()) {
            return Err(FileStatus::SizeMismatch {
                actual_bytes: before.len(),
            });
        }
        let mut file = file.take(before.len());
        let mut hasher = Sha256::new();
        let bytes = io::copy(&mut file, &mut hasher).map_err(|_| FileStatus::Unreadable)?;
        let after = file
            .get_ref()
            .metadata()
            .map_err(|_| FileStatus::Unreadable)?;
        if bytes != before.len() || version(&before) != version(&after) {
            return Err(FileStatus::ChangedWhileReading);
        }
        Ok((bytes, hex::encode(hasher.finalize())))
    }

    fn version(metadata: &Metadata) -> (u64, i64, i64, i64, i64) {
        (
            metadata.len(),
            metadata.mtime(),
            metadata.mtime_nsec(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        )
    }

    fn path_status(error: Errno) -> FileStatus {
        match error {
            Errno::NOENT => FileStatus::Missing,
            Errno::LOOP | Errno::XDEV | Errno::NOTDIR => FileStatus::UnsafePath,
            _ => FileStatus::Unreadable,
        }
    }
}
