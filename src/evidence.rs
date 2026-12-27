//! Private local evidence logs with signed records and externally anchored checkpoints.

use crate::{
    Report,
    crypto::SignedText,
    rules::{RuleError, validate_report},
};
use ed25519_dalek::{SigningKey, VerifyingKey};
use rustix::{
    fs::{CWD, Mode, OFlags, ResolveFlags, openat, openat2},
    process::geteuid,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, TryLockError},
    io::{self, BufRead, BufReader, Read, Seek, Write},
    os::unix::fs::MetadataExt,
    path::Path,
};
use thiserror::Error;

const DOMAIN: &[u8] = b"FairVerity/evidence/v1\0";
const MAX_LINE_BYTES: usize = 4096;
const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;
const INITIAL_DIGEST: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Export to separate trusted storage to detect truncation or log replacement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Checkpoint {
    pub stream_id: String,
    pub sequence: u64,
    pub sha256: String,
}

impl Checkpoint {
    fn initial(stream_id: &str) -> Self {
        Self {
            stream_id: stream_id.to_owned(),
            sequence: 0,
            sha256: INITIAL_DIGEST.to_owned(),
        }
    }

    fn advance(&mut self, line: &[u8]) {
        self.sequence += 1;
        self.sha256 = hex::encode(Sha256::digest(line));
    }
}

/// A version-one evidence record. The game observes positions separately.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvidenceRecord {
    pub stream_id: String,
    pub sequence: u64,
    pub previous_sha256: String,
    pub tick_ms: u64,
    pub report: Report,
}

/// The records are returned only after the whole file and checkpoint validate.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VerifiedEvidence {
    pub checkpoint: Checkpoint,
    pub records: Vec<EvidenceRecord>,
}

#[derive(Debug, Error)]
pub enum EvidenceError {
    #[error("invalid evidence stream identifier")]
    InvalidStream,
    #[error("evidence must be a private regular file owned by the current user with one link")]
    UnsafeFile,
    #[error("the evidence file is already locked")]
    Busy,
    #[error("the evidence file reached its size limit")]
    Full,
    #[error("invalid evidence record at sequence {0}")]
    InvalidRecord(u64),
    #[error("the evidence file does not contain the trusted checkpoint")]
    CheckpointMismatch,
    #[error("reopen and verify the evidence file before appending again")]
    ReopenRequired,
    #[error(transparent)]
    Report(#[from] RuleError),
    #[error("evidence I/O error: {0}")]
    Io(#[from] io::Error),
    #[error("evidence serialization failed: {0}")]
    Json(#[from] serde_json::Error),
}

/// An exclusive writer for a log in an operator-controlled directory.
pub struct EvidenceLog<'a> {
    file: File,
    key: &'a SigningKey,
    head: Checkpoint,
    len: u64,
    can_append: bool,
}

impl<'a> EvidenceLog<'a> {
    /// Acquire an exclusive lock and verify any existing records before appending.
    pub fn open(
        path: &Path,
        stream_id: &str,
        key: &'a SigningKey,
        checkpoint: Option<&Checkpoint>,
    ) -> Result<Self, EvidenceError> {
        validate_stream(stream_id)?;
        let initial = Checkpoint::initial(stream_id);
        let mut access = OFlags::RDWR | OFlags::APPEND;
        if checkpoint.is_none_or(|checkpoint| *checkpoint == initial) {
            access |= OFlags::CREATE;
        }
        let (mut file, directory) = open_private_file(path, access)?;
        file.try_lock().map_err(lock_error)?;
        let (head, len) = scan(
            &mut file,
            stream_id,
            &key.verifying_key(),
            checkpoint,
            |_| {},
        )?;
        directory.sync_all()?;
        Ok(Self {
            file,
            key,
            head,
            len,
            can_append: true,
        })
    }

    pub fn checkpoint(&self) -> &Checkpoint {
        &self.head
    }

    /// Append one signed record and synchronize it before returning the new checkpoint.
    pub fn append(&mut self, tick_ms: u64, report: &Report) -> Result<Checkpoint, EvidenceError> {
        if !self.can_append {
            return Err(EvidenceError::ReopenRequired);
        }
        let metadata = self.file.metadata()?;
        if metadata.len() != self.len || metadata.nlink() != 1 {
            self.can_append = false;
            return Err(EvidenceError::ReopenRequired);
        }
        validate_report(report)?;
        let record = EvidenceRecord {
            stream_id: self.head.stream_id.clone(),
            sequence: self.head.sequence + 1,
            previous_sha256: self.head.sha256.clone(),
            tick_ms,
            report: report.clone(),
        };
        let envelope = SignedText::sign(DOMAIN, serde_json::to_string(&record)?, self.key);
        let mut line = serde_json::to_vec(&envelope)?;
        line.push(b'\n');
        let new_len = self.len + line.len() as u64;
        if line.len() > MAX_LINE_BYTES || new_len > MAX_LOG_BYTES {
            return Err(EvidenceError::Full);
        }
        self.can_append = false;
        self.file.write_all(&line)?;
        self.file.sync_data()?;
        self.head.advance(&line[..line.len() - 1]);
        self.len = new_len;
        self.can_append = true;
        Ok(self.head.clone())
    }
}

/// Verify a private log under a shared file lock before returning its records.
pub fn read_verified(
    path: &Path,
    stream_id: &str,
    key: &VerifyingKey,
    checkpoint: Option<&Checkpoint>,
) -> Result<VerifiedEvidence, EvidenceError> {
    validate_stream(stream_id)?;
    let (mut file, _) = open_private_file(path, OFlags::RDONLY)?;
    file.try_lock_shared().map_err(lock_error)?;
    let mut records = Vec::new();
    let (checkpoint, _) = scan(&mut file, stream_id, key, checkpoint, |record| {
        records.push(record);
    })?;
    Ok(VerifiedEvidence {
        checkpoint,
        records,
    })
}

fn validate_stream(stream_id: &str) -> Result<(), EvidenceError> {
    let valid = (1..=64).contains(&stream_id.len())
        && stream_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-.".contains(&byte));
    if valid {
        Ok(())
    } else {
        Err(EvidenceError::InvalidStream)
    }
}

fn open_private_file(path: &Path, access: OFlags) -> Result<(File, File), EvidenceError> {
    let name = path
        .file_name()
        .filter(|name| {
            path.as_os_str()
                .as_encoded_bytes()
                .rsplit(|byte| *byte == b'/')
                .next()
                == Some(name.as_encoded_bytes())
        })
        .ok_or(EvidenceError::UnsafeFile)?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let directory = openat2(
        CWD,
        parent,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS,
    )
    .map(File::from)
    .map_err(io::Error::from)?;
    let mode = if access.contains(OFlags::CREATE) {
        Mode::RUSR | Mode::WUSR
    } else {
        Mode::empty()
    };
    let file = openat(
        &directory,
        name,
        access | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        mode,
    )
    .map(File::from)
    .map_err(io::Error::from)?;
    let metadata = file.metadata()?;
    if !metadata.is_file()
        || metadata.mode() & 0o077 != 0
        || metadata.nlink() != 1
        || metadata.uid() != geteuid().as_raw()
    {
        return Err(EvidenceError::UnsafeFile);
    }
    Ok((file, directory))
}

fn lock_error(error: TryLockError) -> EvidenceError {
    match error {
        TryLockError::WouldBlock => EvidenceError::Busy,
        TryLockError::Error(error) => EvidenceError::Io(error),
    }
}

fn scan(
    file: &mut File,
    stream_id: &str,
    key: &VerifyingKey,
    checkpoint: Option<&Checkpoint>,
    mut visit: impl FnMut(EvidenceRecord),
) -> Result<(Checkpoint, u64), EvidenceError> {
    if file.metadata()?.len() > MAX_LOG_BYTES {
        return Err(EvidenceError::Full);
    }
    file.rewind()?;
    let mut reader = BufReader::new(file);
    let mut head = Checkpoint::initial(stream_id);
    let mut anchored = checkpoint.is_none_or(|checkpoint| *checkpoint == head);
    let mut line = Vec::new();
    let mut len = 0;
    loop {
        line.clear();
        let read = reader
            .by_ref()
            .take((MAX_LINE_BYTES + 1) as u64)
            .read_until(b'\n', &mut line)?;
        if read == 0 {
            break;
        }
        len += read as u64;
        if len > MAX_LOG_BYTES {
            return Err(EvidenceError::Full);
        }
        let sequence = head.sequence + 1;
        if read > MAX_LINE_BYTES || line.pop() != Some(b'\n') {
            return Err(EvidenceError::InvalidRecord(sequence));
        }
        let record = read_record(&line, key, &head)?;
        head.advance(&line);
        anchored |= checkpoint.is_some_and(|checkpoint| *checkpoint == head);
        visit(record);
    }
    if !anchored {
        return Err(EvidenceError::CheckpointMismatch);
    }
    Ok((head, len))
}

fn read_record(
    line: &[u8],
    key: &VerifyingKey,
    head: &Checkpoint,
) -> Result<EvidenceRecord, EvidenceError> {
    let error = || EvidenceError::InvalidRecord(head.sequence + 1);
    let envelope: SignedText = serde_json::from_slice(line).map_err(|_| error())?;
    if !envelope.verifies(DOMAIN, key) {
        return Err(error());
    }
    let record: EvidenceRecord = serde_json::from_str(&envelope.payload).map_err(|_| error())?;
    if record.sequence != head.sequence + 1
        || record.previous_sha256 != head.sha256
        || record.stream_id != head.stream_id
        || validate_report(&record.report).is_err()
    {
        return Err(error());
    }
    Ok(record)
}
