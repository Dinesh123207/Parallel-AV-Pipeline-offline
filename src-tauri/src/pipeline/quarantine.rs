use crate::pipeline::hash_cache::sha256_hex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const VAULT_XOR_MASK: u8 = 0x5A; // Neutralizes executable headers on disk (obfuscation, NOT strong encryption)
static ID_COUNTER: AtomicU64 = AtomicU64::new(0);

fn next_nonce_hex() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{:x}-{:x}", nanos, seq)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuarantineRecord {
    pub id: String,
    pub sha256: String,
    pub original_path: String,
    pub vault_file: String,
    pub triggers: Vec<String>,
    pub size_bytes: u64,
    pub quarantined_at: String,
}

fn xor_transform(bytes: &[u8]) -> Vec<u8> {
    bytes.iter().map(|b| b ^ VAULT_XOR_MASK).collect()
}

pub struct QuarantineVault {
    root: PathBuf,
    index_path: PathBuf,
}

impl QuarantineVault {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let index_path = root.join("vault_index.json");
        Self { root, index_path }
    }

    pub fn list(&self) -> Result<Vec<QuarantineRecord>, String> {
        if !self.index_path.exists() {
            return Ok(vec![]);
        }
        let raw = fs::read_to_string(&self.index_path).map_err(|e| e.to_string())?;
        if raw.trim().is_empty() {
            return Ok(vec![]);
        }
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }

    fn save_index(&self, records: &[QuarantineRecord]) -> Result<(), String> {
        fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        let json = serde_json::to_string_pretty(records).map_err(|e| e.to_string())?;
        fs::write(&self.index_path, json).map_err(|e| e.to_string())
    }

    /// Moves a flagged file into the vault, neutering its bytes with reversible XOR masking.
    pub fn quarantine(
        &self,
        source_path: &Path,
        triggers: Vec<String>,
        timestamp_iso: impl Into<String>,
    ) -> Result<QuarantineRecord, String> {
        let raw = fs::read(source_path)
            .map_err(|e| format!("Failed to read source {}: {}", source_path.display(), e))?;
        let digest = sha256_hex(&raw);
        let id = format!("{}-{}", &digest[..12], next_nonce_hex());
        let vault_name = format!("{}.vault", id);
        let vault_path = self.root.join(&vault_name);

        fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        fs::write(&vault_path, xor_transform(&raw)).map_err(|e| e.to_string())?;
        fs::remove_file(source_path)
            .map_err(|e| format!("Vaulted copy written but failed to remove source: {}", e))?;

        let record = QuarantineRecord {
            id,
            sha256: digest,
            original_path: source_path.to_string_lossy().to_string(),
            vault_file: vault_name,
            triggers,
            size_bytes: raw.len() as u64,
            quarantined_at: timestamp_iso.into(),
        };

        let mut records = self.list()?;
        records.push(record.clone());
        self.save_index(&records)?;
        Ok(record)
    }

    /// Restores a quarantined file back to its original path (or explicit destination) and verifies SHA-256.
    pub fn restore(&self, id: &str, dest_override: Option<&Path>) -> Result<PathBuf, String> {
        let mut records = self.list()?;
        let pos = records
            .iter()
            .position(|r| r.id == id)
            .ok_or_else(|| format!("Quarantine record '{}' not found", id))?;
        let record = records.remove(pos);
        let vault_path = self.root.join(&record.vault_file);
        let masked = fs::read(&vault_path).map_err(|e| e.to_string())?;
        let restored = xor_transform(&masked);
        if sha256_hex(&restored) != record.sha256 {
            return Err("SHA-256 integrity verification failed on restore".to_string());
        }

        let target = dest_override
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(&record.original_path));
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        fs::write(&target, restored).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(&vault_path);
        self.save_index(&records)?;
        Ok(target)
    }

    pub fn purge(&self, id: &str) -> Result<(), String> {
        let mut records = self.list()?;
        let pos = records
            .iter()
            .position(|r| r.id == id)
            .ok_or_else(|| format!("Quarantine record '{}' not found", id))?;
        let record = records.remove(pos);
        let _ = fs::remove_file(self.root.join(&record.vault_file));
        self.save_index(&records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarantine_and_restore_preserves_bytes_and_masks_on_disk() {
        let tmp = std::env::temp_dir().join(format!("maut_vault_test_{}", next_nonce_hex()));
        let src = tmp.join("suspect.bin");
        fs::create_dir_all(&tmp).unwrap();
        let payload = b"MZ-test-payload";
        fs::write(&src, payload).unwrap();

        let vault = QuarantineVault::new(tmp.join("vault"));
        let rec = vault.quarantine(&src, vec!["SIG-TEST".into()], "2026-12-30T00:00:00Z").unwrap();
        assert!(!src.exists());
        let on_disk = fs::read(tmp.join("vault").join(&rec.vault_file)).unwrap();
        assert_ne!(on_disk, payload);

        let restored_path = vault.restore(&rec.id, None).unwrap();
        assert_eq!(fs::read(restored_path).unwrap(), payload);
        assert!(vault.list().unwrap().is_empty());
        let _ = fs::remove_dir_all(&tmp);
    }
}
