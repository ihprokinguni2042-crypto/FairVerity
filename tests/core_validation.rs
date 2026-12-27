use ed25519_dalek::SigningKey;
use fairverity::{
    Event, Report,
    integrity::{IntegrityError, Manifest, ManifestFile, SignedManifest},
    rules::{ReviewReason, ReviewRules, RuleConfig, RuleError},
};

fn signing_key() -> SigningKey {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).unwrap();
    SigningKey::from_bytes(&seed)
}

fn report(risk: f64, flags: &[&str]) -> Report {
    Report {
        risk,
        flags: flags.iter().map(|flag| (*flag).to_owned()).collect(),
    }
}

fn manifest() -> Manifest {
    Manifest {
        schema: 1,
        release: "example-1.2.3".to_owned(),
        files: vec![ManifestFile {
            path: "assets/readme.txt".to_owned(),
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_owned(),
        }],
    }
}

#[test]
fn event_and_report_preserve_the_wire_contract() {
    let event: Event = serde_json::from_str(r#"{"tick_ms":42,"x":1.5,"y":-2.0,"z":0.0}"#).unwrap();
    assert_eq!(event.tick_ms, 42);
    assert_eq!([event.x, event.y, event.z], [1.5, -2.0, 0.0]);
    let report = report(25.0, &["position_out_of_bounds"]);
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        serde_json::json!({"risk": 25.0, "flags": ["position_out_of_bounds"]})
    );
}

#[test]
fn review_rules_apply_an_inclusive_threshold_and_explicit_flag_priority() {
    let config = serde_json::from_str(
        r#"{"review_at":65.0,"priority_flags":["immobile_displacement","speed_limit_exceeded"]}"#,
    )
    .unwrap();
    let rules = ReviewRules::new(config).unwrap();
    assert_eq!(rules.evaluate(&report(64.99, &[])).unwrap(), None);
    assert_eq!(
        rules.evaluate(&report(65.0, &[])).unwrap(),
        Some(ReviewReason::RiskThreshold)
    );
    assert_eq!(
        rules
            .evaluate(&report(
                35.0,
                &["speed_limit_exceeded", "immobile_displacement"]
            ))
            .unwrap(),
        Some(ReviewReason::PriorityFlag {
            flag: "immobile_displacement".to_owned()
        })
    );
}

#[test]
fn review_rules_reject_invalid_configuration_and_report_values() {
    for review_at in [f64::NAN, f64::INFINITY, 0.0, 101.0] {
        assert!(matches!(
            ReviewRules::new(RuleConfig {
                review_at,
                ..RuleConfig::default()
            }),
            Err(RuleError::Threshold)
        ));
    }
    let defaults = ReviewRules::default();
    for risk in [f64::NAN, f64::INFINITY, -0.1, 100.01] {
        assert_eq!(defaults.evaluate(&report(risk, &[])), Err(RuleError::Risk));
    }
    for flags in [
        vec![""],
        vec!["name\nforged"],
        vec!["test", "test"],
        vec!["Greek-Ω"],
    ] {
        assert_eq!(
            defaults.evaluate(&report(10.0, &flags)),
            Err(RuleError::Flags)
        );
    }
    assert!(
        ReviewRules::new(RuleConfig {
            priority_flags: vec!["invalid flag".to_owned()],
            ..RuleConfig::default()
        })
        .is_err()
    );
}

#[test]
fn signed_manifest_binds_payload_to_key_and_release() {
    let key = signing_key();
    let manifest = manifest();
    let signed = manifest.sign(&key).unwrap();
    let bytes = serde_json::to_vec(&signed).unwrap();
    let signed = SignedManifest::from_json(&bytes).unwrap();
    let authenticated = signed
        .verify(&key.verifying_key(), &manifest.release)
        .unwrap();
    assert_eq!(authenticated.manifest(), &manifest);
    assert!(matches!(
        signed.verify(&signing_key().verifying_key(), &manifest.release),
        Err(IntegrityError::InvalidSignature)
    ));
    assert!(matches!(
        signed.verify(&key.verifying_key(), "example-2.0.0"),
        Err(IntegrityError::WrongRelease)
    ));

    let mut envelope = serde_json::to_value(signed).unwrap();
    let payload = envelope["payload"]
        .as_str()
        .unwrap()
        .replace("readme", "config");
    envelope["payload"] = serde_json::Value::String(payload);
    let edited = SignedManifest::from_json(&serde_json::to_vec(&envelope).unwrap()).unwrap();
    assert!(matches!(
        edited.verify(&key.verifying_key(), &manifest.release),
        Err(IntegrityError::InvalidSignature)
    ));
}

#[test]
fn manifest_rejects_unsafe_paths_ambiguous_entries_and_bad_digests() {
    let key = signing_key();
    for path in [
        "",
        "/absolute",
        "../game.bin",
        "assets/../game.bin",
        "assets/./game.bin",
        "assets//game.bin",
        "assets/game.bin/",
        "assets\\game.bin",
        "C:/game.bin",
        "assets/game.bin.",
        "assets/game.bin ",
    ] {
        let mut manifest = manifest();
        manifest.files[0].path = path.to_owned();
        assert!(
            matches!(
                manifest.sign(&key),
                Err(IntegrityError::InvalidManifest("unsafe relative path"))
            ),
            "{path:?}"
        );
    }
    let mut ambiguous = manifest();
    let mut duplicate = ambiguous.files[0].clone();
    duplicate.path = duplicate.path.to_ascii_uppercase();
    ambiguous.files.push(duplicate);
    assert!(matches!(
        ambiguous.sign(&key),
        Err(IntegrityError::InvalidManifest("duplicate path"))
    ));
    let mut invalid = manifest();
    invalid.files[0].sha256.pop();
    assert!(matches!(
        invalid.sign(&key),
        Err(IntegrityError::InvalidManifest("invalid SHA-256 digest"))
    ));
    invalid.files.clear();
    assert!(invalid.sign(&key).is_err());
    assert!(SignedManifest::from_json(&vec![b' '; 5 * 1024 * 1024]).is_err());
}

#[test]
fn verified_signature_still_requires_a_supported_manifest_schema() {
    use ed25519_dalek::Signer;
    let key = signing_key();
    let mut manifest = manifest();
    manifest.schema = 2;
    let payload = serde_json::to_string(&manifest).unwrap();
    let message = format!("FairVerity/manifest/v1\0{payload}");
    let signature = hex::encode(key.sign(message.as_bytes()).to_bytes());
    let envelope = serde_json::json!({ "payload": payload, "signature": signature });
    let signed = SignedManifest::from_json(&serde_json::to_vec(&envelope).unwrap()).unwrap();
    assert!(matches!(
        signed.verify(&key.verifying_key(), &manifest.release),
        Err(IntegrityError::InvalidManifest("unsupported schema"))
    ));
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use fairverity::{
        evidence::{EvidenceError, EvidenceLog, read_verified},
        integrity::{FileStatus, VerifiedManifest},
    };
    use std::{
        fs,
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
    };
    use tempfile::TempDir;

    fn game() -> TempDir {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("assets")).unwrap();
        fs::write(root.path().join("assets/readme.txt"), b"abc").unwrap();
        root
    }

    fn verified(key: &SigningKey) -> VerifiedManifest {
        let manifest = manifest();
        manifest
            .sign(key)
            .unwrap()
            .verify(&key.verifying_key(), &manifest.release)
            .unwrap()
    }

    #[test]
    fn staged_files_are_streamed_and_compared_to_actual_sha256() {
        let root = game();
        let expected = manifest();
        let built =
            Manifest::from_directory(root.path(), &expected.release, &["assets/readme.txt"])
                .unwrap();
        assert_eq!(built, expected);
        let key = signing_key();
        let verified = verified(&key);
        assert!(verified.verify_files(root.path()).unwrap().all_match());
        let file = root.path().join("assets/readme.txt");
        fs::write(&file, b"abd").unwrap();
        let mismatched = verified.verify_files(root.path()).unwrap();
        assert!(!mismatched.all_match());
        assert_eq!(mismatched.files()[0].result, FileStatus::DigestMismatch);
        fs::write(&file, b"abcd").unwrap();
        assert_eq!(
            verified.verify_files(root.path()).unwrap().files()[0].result,
            FileStatus::SizeMismatch { actual_bytes: 4 }
        );
        fs::remove_file(&file).unwrap();
        assert_eq!(
            verified.verify_files(root.path()).unwrap().files()[0].result,
            FileStatus::Missing
        );
    }

    #[test]
    fn checks_reject_root_ancestor_leaf_and_hard_links() {
        let root = tempfile::tempdir().unwrap();
        let outside = game();
        let key = signing_key();
        let verified = verified(&key);
        let root_alias = root.path().join("game-alias");
        symlink(outside.path(), &root_alias).unwrap();
        assert!(matches!(
            verified.verify_files(&root_alias),
            Err(IntegrityError::GameRoot(_))
        ));
        let assets = root.path().join("assets");
        symlink(outside.path().join("assets"), &assets).unwrap();
        assert_eq!(
            verified.verify_files(root.path()).unwrap().files()[0].result,
            FileStatus::UnsafePath
        );
        fs::remove_file(&assets).unwrap();
        fs::create_dir(&assets).unwrap();
        let file = assets.join("readme.txt");
        symlink(outside.path().join("assets/readme.txt"), &file).unwrap();
        assert_eq!(
            verified.verify_files(root.path()).unwrap().files()[0].result,
            FileStatus::UnsafePath
        );
        fs::remove_file(&file).unwrap();
        fs::hard_link(outside.path().join("assets/readme.txt"), &file).unwrap();
        assert_eq!(
            verified.verify_files(root.path()).unwrap().files()[0].result,
            FileStatus::UnsafePath
        );
        assert!(matches!(
            Manifest::from_directory(root.path(), "test-1", &["assets/readme.txt"]),
            Err(IntegrityError::BuildFile {
                status: FileStatus::UnsafePath,
                ..
            })
        ));
    }

    #[test]
    fn evidence_reopens_with_previous_anchor_and_contains_only_review_data() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("match.jsonl");
        let key = signing_key();
        let mut writer = EvidenceLog::open(&path, "round-9", &key, None).unwrap();
        assert_eq!(writer.checkpoint().sequence, 0);
        let first = writer
            .append(15, &report(55.0, &["position_out_of_bounds"]))
            .unwrap();
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        drop(writer);

        let mut writer = EvidenceLog::open(&path, "round-9", &key, Some(&first)).unwrap();
        let second = writer
            .append(40, &report(62.5, &["speed_limit_exceeded"]))
            .unwrap();
        assert_eq!(second.sequence, 2);
        drop(writer);

        let verified = read_verified(&path, "round-9", &key.verifying_key(), Some(&first)).unwrap();
        assert_eq!(verified.checkpoint, second);
        assert_eq!(verified.records[1].previous_sha256, first.sha256);
        assert_eq!(verified.records[1].tick_ms, 40);
        assert_eq!(verified.records[1].report.risk, 62.5);
        let record = serde_json::to_value(&verified.records[1]).unwrap();
        assert!(record.get("x").is_none() && record.get("player_id").is_none());
        assert!(matches!(
            read_verified(&path, "other-round", &key.verifying_key(), None),
            Err(EvidenceError::InvalidRecord(1))
        ));
        assert!(matches!(
            read_verified(&path, "round-9", &signing_key().verifying_key(), None),
            Err(EvidenceError::InvalidRecord(1))
        ));
    }

    #[test]
    fn evidence_detects_tampering_and_anchored_tail_removal() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("match.jsonl");
        let key = signing_key();
        let mut log = EvidenceLog::open(&path, "match", &key, None).unwrap();
        log.append(17, &report(42.0, &["first"])).unwrap();
        let prefix = fs::read(&path).unwrap();
        let anchor = log.append(20, &report(44.0, &["second"])).unwrap();
        drop(log);

        let complete = fs::read_to_string(&path).unwrap();
        let tampered = complete.replacen("second", "edited", 1);
        fs::write(&path, &tampered).unwrap();
        assert!(matches!(
            read_verified(&path, "match", &key.verifying_key(), None),
            Err(EvidenceError::InvalidRecord(2))
        ));
        let incomplete = complete.strip_suffix('\n').unwrap();
        fs::write(&path, incomplete).unwrap();
        assert!(matches!(
            EvidenceLog::open(&path, "match", &key, None),
            Err(EvidenceError::InvalidRecord(2))
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), incomplete);
        fs::write(&path, prefix).unwrap();
        assert!(matches!(
            read_verified(&path, "match", &key.verifying_key(), Some(&anchor)),
            Err(EvidenceError::CheckpointMismatch)
        ));
        assert!(matches!(
            EvidenceLog::open(&path, "match", &key, Some(&anchor)),
            Err(EvidenceError::CheckpointMismatch)
        ));
        fs::remove_file(&path).unwrap();
        assert!(EvidenceLog::open(&path, "match", &key, Some(&anchor)).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn evidence_rejects_reordered_authentic_records() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("match.jsonl");
        let key = signing_key();
        let mut log = EvidenceLog::open(&path, "match", &key, None).unwrap();
        log.append(1, &report(40.0, &[])).unwrap();
        log.append(2, &report(45.0, &[])).unwrap();
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        let mut records = text.lines();
        let first = records.next().unwrap();
        let second = records.next().unwrap();
        fs::write(&path, format!("{second}\n{first}\n")).unwrap();
        assert!(matches!(
            read_verified(&path, "match", &key.verifying_key(), None),
            Err(EvidenceError::InvalidRecord(1))
        ));
    }

    #[test]
    fn evidence_file_is_locked_and_unsafe_existing_paths_are_rejected() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("match.jsonl");
        let key = signing_key();
        assert!(matches!(
            EvidenceLog::open(&path.join("."), "match", &key, None),
            Err(EvidenceError::UnsafeFile)
        ));
        assert!(!path.exists());
        let mut log = EvidenceLog::open(&path, "match", &key, None).unwrap();
        assert!(matches!(
            EvidenceLog::open(&path, "match", &key, None),
            Err(EvidenceError::Busy)
        ));
        assert!(matches!(
            read_verified(&path, "match", &key.verifying_key(), None),
            Err(EvidenceError::Busy)
        ));
        assert!(matches!(
            log.append(1, &report(f64::NAN, &[])),
            Err(EvidenceError::Report(RuleError::Risk))
        ));
        assert_eq!(log.checkpoint().sequence, 0);
        drop(log);

        let alias = directory.path().join("alias.jsonl");
        symlink(&path, &alias).unwrap();
        assert!(EvidenceLog::open(&alias, "match", &key, None).is_err());
        fs::remove_file(&alias).unwrap();
        fs::hard_link(&path, &alias).unwrap();
        assert!(matches!(
            EvidenceLog::open(&path, "match", &key, None),
            Err(EvidenceError::UnsafeFile)
        ));
        fs::remove_file(&alias).unwrap();
        let alias_dir = directory.path().join("alias");
        symlink(directory.path(), &alias_dir).unwrap();
        assert!(EvidenceLog::open(&alias_dir.join("match.jsonl"), "match", &key, None).is_err());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            read_verified(&path, "match", &key.verifying_key(), None),
            Err(EvidenceError::UnsafeFile)
        ));
    }
}
