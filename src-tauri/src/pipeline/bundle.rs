use crate::pipeline::hash_cache::sha256_file;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path};

pub const SUPPORTED_SCHEMA_VERSION: u32 = 1;
const SECONDS_PER_DAY: u64 = 86_400;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleFileEntry {
    pub relative_path: String,
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleManifest {
    pub schema_version: u32,
    pub bundle_id: String,
    pub created_at_epoch_sec: u64,
    pub engines: Vec<String>,
    pub files: Vec<BundleFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BundleVerification {
    pub valid: bool,
    pub stale: bool,
    pub age_days: u64,
    pub missing_files: Vec<String>,
    pub hash_mismatches: Vec<String>,
    pub size_mismatches: Vec<String>,
    pub path_rejections: Vec<String>,
    pub errors: Vec<String>,
}

fn is_safe_relative_path(raw: &str) -> bool {
    if raw.trim().is_empty() || raw.contains('\\') {
        return false;
    }
    let path = Path::new(raw);
    if path.is_absolute() {
        return false;
    }
    path.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

pub fn load_manifest_json(path: &Path) -> Result<BundleManifest, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

/// Verifies an air-gapped offline signature/rules bundle against its manifest before import.
pub fn verify_bundle(
    bundle_root: &Path,
    manifest: &BundleManifest,
    now_epoch_sec: u64,
    max_age_days: u64,
) -> BundleVerification {
    let mut missing_files = Vec::new();
    let mut hash_mismatches = Vec::new();
    let mut size_mismatches = Vec::new();
    let mut path_rejections = Vec::new();
    let mut errors = Vec::new();

    if manifest.schema_version != SUPPORTED_SCHEMA_VERSION {
        errors.push(format!(
            "Unsupported bundle schema version {} (expected {})",
            manifest.schema_version, SUPPORTED_SCHEMA_VERSION
        ));
    }

    if manifest.files.is_empty() {
        errors.push("Bundle manifest contains zero files".to_string());
    }

    for entry in &manifest.files {
        if !is_safe_relative_path(&entry.relative_path) {
            path_rejections.push(entry.relative_path.clone());
            continue;
        }
        let target = bundle_root.join(&entry.relative_path);
        match fs::metadata(&target) {
            Ok(meta) if meta.is_file() => {
                if meta.len() != entry.size_bytes {
                    size_mismatches.push(format!(
                        "{}: expected {} bytes, got {}",
                        entry.relative_path,
                        entry.size_bytes,
                        meta.len()
                    ));
                }
                match sha256_file(&target) {
                    Ok(actual) => {
                        if !actual.eq_ignore_ascii_case(&entry.sha256) {
                            hash_mismatches.push(format!(
                                "{}: expected {}, got {}",
                                entry.relative_path, entry.sha256, actual
                            ));
                        }
                    }
                    Err(e) => errors.push(e),
                }
            }
            _ => missing_files.push(entry.relative_path.clone()),
        }
    }

    let age_days = now_epoch_sec.saturating_sub(manifest.created_at_epoch_sec) / SECONDS_PER_DAY;
    let stale = age_days > max_age_days;
    let valid = errors.is_empty()
        && missing_files.is_empty()
        && hash_mismatches.is_empty()
        && size_mismatches.is_empty()
        && path_rejections.is_empty();

    BundleVerification {
        valid,
        stale,
        age_days,
        missing_files,
        hash_mismatches,
        size_mismatches,
        path_rejections,
        errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::hash_cache::sha256_hex;

    #[test]
    fn verifies_bundle_integrity_staleness_and_blocks_traversal() {
        let root = std::env::temp_dir().join(format!("maut_bundle_test_{}", std::process::id()));
        let sig_dir = root.join("sigs");
        fs::create_dir_all(&sig_dir).unwrap();
        let data = b"rule eicar {}";
        let sig_path = sig_dir.join("rules.json");
        fs::write(&sig_path, data).unwrap();

        let manifest = BundleManifest {
            schema_version: 1,
            bundle_id: "offline-2026-12".to_string(),
            created_at_epoch_sec: 1_000_000,
            engines: vec!["ClamAV".to_string(), "StaticRules".to_string()],
            files: vec![BundleFileEntry {
                relative_path: "sigs/rules.json".to_string(),
                sha256: sha256_hex(data),
                size_bytes: data.len() as u64,
            }],
        };

        let fresh = verify_bundle(&root, &manifest, 1_000_000 + 2 * SECONDS_PER_DAY, 7);
        assert!(fresh.valid);
        assert!(!fresh.stale);
        assert_eq!(fresh.age_days, 2);

        let stale = verify_bundle(&root, &manifest, 1_000_000 + 10 * SECONDS_PER_DAY, 7);
        assert!(stale.valid);
        assert!(stale.stale);

        let mut bad_manifest = manifest.clone();
        bad_manifest.schema_version = 2;
        bad_manifest.files.push(BundleFileEntry {
            relative_path: "../secret.txt".to_string(),
            sha256: "0".repeat(64),
            size_bytes: 1,
        });
        bad_manifest.files.push(BundleFileEntry {
            relative_path: "sigs/missing.cvd".to_string(),
            sha256: "0".repeat(64),
            size_bytes: 10,
        });

        let invalid = verify_bundle(&root, &bad_manifest, 1_000_000, 7);
        assert!(!invalid.valid);
        assert_eq!(invalid.path_rejections, vec!["../secret.txt"]);
        assert_eq!(invalid.missing_files, vec!["sigs/missing.cvd"]);
        assert_eq!(invalid.errors.len(), 1);

        fs::write(&sig_path, b"tampered!").unwrap();
        let tampered = verify_bundle(&root, &manifest, 1_000_000, 7);
        assert!(!tampered.valid);
        assert_eq!(tampered.hash_mismatches.len(), 1);
        assert_eq!(tampered.size_mismatches.len(), 1);

        let _ = fs::remove_dir_all(&root);
    }
}
