# FairVerity core

The core authenticates release manifests, compares game files with signed SHA-256 digests, and gives game servers configurable rules for storing advisory evidence.

## Requirements

Use Rust 1.89 or newer. Manifest signing and authentication use `ed25519-dalek` 3, `serde`, and `serde_json`. File verification uses `sha2` and `rustix`. Game-file checks and local evidence logs require Linux 5.6 or newer with `openat2` enabled. The manifest envelope, event and report types, and review rules are available independently of the Linux filesystem APIs. [Linux openat2](https://man7.org/linux/man-pages/man2/openat2.2.html) · [Ed25519 strict verification](https://docs.rs/ed25519-dalek/3.0.0/ed25519_dalek/struct.VerifyingKey.html#method.verify_strict)

## Sign and verify a release

Choose the game files to cover at packaging time. Keep the Ed25519 signing key in the release environment. Give the verifier a trusted public key and the release identifier it expects through an authenticated distribution channel.

```rust
# #[cfg(target_os = "linux")]
# fn example(
#     staged_game: &std::path::Path,
#     installed_game: &std::path::Path,
#     signing_key: &ed25519_dalek::SigningKey,
#     trusted_key: &ed25519_dalek::VerifyingKey,
# ) -> Result<(), Box<dyn std::error::Error>> {
use fairverity::integrity::{Manifest, SignedManifest};

// In the release build.
let release = "game-1.2.3";
let files = ["content/maps/arena.bin", "content/rules.json"];
let manifest = Manifest::from_directory(staged_game, release, &files)?;
let distributed_bytes = serde_json::to_vec(&manifest.sign(signing_key)?)?;

// In the verifier.
let signed = SignedManifest::from_json(&distributed_bytes)?;
let verified = signed.verify(trusted_key, release)?;
let result = verified.verify_files(installed_game)?;
for file in result.files() {
    println!("{} {:?}", file.path, file.result);
}
assert!(result.all_match());
# Ok(())
# }
```

`from_json` bounds the envelope size. The envelope has `payload` and `signature` string fields. The Ed25519 signature covers `FairVerity/manifest/v1` followed by one NUL byte and the exact UTF-8 payload. Express the signature as 128 lowercase hexadecimal characters. Outer JSON formatting can change independently of the signed payload.

The version-one payload contains `schema: 1`, a release identifier, and up to 4,096 file entries. Each entry has a `path`, a byte length in `bytes`, and a 64-character lowercase hexadecimal `sha256` digest. Paths use slash-separated ASCII components made of letters, digits, dots, underscores, hyphens, and spaces. The path limit is 384 bytes and a component limit is 255 bytes. Components require a final character other than a dot or space. Paths must be unique under ASCII case folding. Release identifiers use up to 128 ASCII letters, digits, dots, underscores, or hyphens. The payload limit is 2 MiB.

Linux checks use a descriptor for the selected root. They reject symlinks and nested mounts and require each checked file to have a single filesystem link. Hashing streams the selected file and compares the length and modification metadata around the read. Verify a stable installation while updates are paused. Each result describes the bytes observed during verification. The caller controls the scope through the manifest's file list and selects the current release, including its rollback policy.

## Review and record server events

Pass authoritative game observations as `Event { tick_ms, x, y, z }`. The server validator returns a `Report` containing risk from 0 to 100 and named flags. `ReviewRules` matches the configured priority flags in order, then checks an inclusive threshold. The default policy reviews at 55. Flags use up to 64 characters, start with a lowercase ASCII letter, and may contain lowercase ASCII letters, digits, and underscores. Each list can hold up to 32 distinct flags.

```rust
# #[cfg(target_os = "linux")]
# fn example(
#     log_path: &std::path::Path,
#     evidence_key: &ed25519_dalek::SigningKey,
#     trusted_checkpoint: Option<&fairverity::evidence::Checkpoint>,
#     validator: &mut fairverity::server::Validator,
#     stream_id: &str,
#     event: fairverity::Event,
# ) -> Result<Option<fairverity::evidence::Checkpoint>, Box<dyn std::error::Error>> {
use fairverity::{
    evidence::EvidenceLog,
    rules::{ReviewRules, RuleConfig},
};

let rules = ReviewRules::new(RuleConfig {
    review_at: 65.0,
    priority_flags: vec!["immobile_displacement".into()],
})?;
let mut log = EvidenceLog::open(log_path, stream_id, evidence_key, trusted_checkpoint)?;
let report = validator.observe(event);
let checkpoint = if rules.evaluate(&report)?.is_some() {
    Some(log.append(event.tick_ms, &report)?)
} else {
    None
};
# Ok(checkpoint)
# }
```

Keep the writer open across samples in a server session. Use a unique opaque stream identifier and a dedicated Ed25519 evidence key for server signing. The identifier accepts 1 to 64 ASCII letters, digits, dots, underscores, or hyphens. The evidence contains this identifier, the sequence and previous digest, the game tick, and the advisory report. Choose stream identifiers and flag names that contain only operational labels. Handle review decisions in your game moderation workflow.

Use a local evidence directory controlled by the server user. New logs use mode `0600` subject to the process umask. Existing files require owner-only access, the server user's ownership, and a single link. Writers hold an exclusive lock, readers hold a shared lock, and each successful append synchronizes the record before returning. Both APIs validate the signature chain before accepting the file. `read_verified` returns the verified records and the current checkpoint. The file limits are 4,096 bytes per line and 16 MiB per log. Rotate to a fresh stream as part of your retention policy.

Each newline-delimited JSON envelope has the same fields as a manifest envelope. Evidence signatures cover `FairVerity/evidence/v1` followed by one NUL byte and the exact UTF-8 payload. The chain digest is SHA-256 over the prior envelope line excluding the line feed, starting with 64 zeros. After an append, place its returned checkpoint in separate trusted storage and require that checkpoint on reopen or export. This detects removal of any record up to that checkpoint. The authenticated tail after the most recently saved checkpoint is subject to rollback. Keep the directory and key under operator control, including backups and rotation. An incomplete append yields a verification error and requires operator recovery before writing can resume.

## Verify

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --test core_validation
cargo test --locked --doc
```

The integration tests generate ephemeral in-memory signing keys and create temporary game and evidence files. They exercise the event wire format, review policy boundaries, manifest signature and release binding, SHA-256 comparison, symlink and hard-link rejection, log locking, checkpoint rollback, and tampered and incomplete records.
