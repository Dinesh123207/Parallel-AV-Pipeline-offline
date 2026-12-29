use crate::pipeline::hash_cache::sha256_hex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const GENESIS_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditEvent {
    pub index: u64,
    pub timestamp_iso: String,
    pub event_type: String,
    pub target: String,
    pub disposition: String,
    pub details: String,
    pub prev_hash: String,
    pub entry_hash: String,
}

fn compute_entry_hash(
    index: u64,
    timestamp_iso: &str,
    event_type: &str,
    target: &str,
    disposition: &str,
    details: &str,
    prev_hash: &str,
) -> String {
    // Length-prefixed canonical framing prevents delimiter collision across free-text fields.
    let canonical = format!(
        "idx:{}|ts:{}:{}|type:{}:{}|target:{}:{}|disp:{}:{}|details:{}:{}|prev:{}:{}",
        index,
        timestamp_iso.len(),
        timestamp_iso,
        event_type.len(),
        event_type,
        target.len(),
        target,
        disposition.len(),
        disposition,
        details.len(),
        details,
        prev_hash.len(),
        prev_hash,
    );
    sha256_hex(canonical.as_bytes())
}

/// Append-only, tamper-evident SHA-256 hash-chained audit ledger for offline scans & vault actions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AuditChain {
    pub events: Vec<AuditEvent>,
}

impl AuditChain {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn append(
        &mut self,
        timestamp_iso: impl Into<String>,
        event_type: impl Into<String>,
        target: impl Into<String>,
        disposition: impl Into<String>,
        details: impl Into<String>,
    ) -> &AuditEvent {
        let index = self.events.len() as u64;
        let prev_hash = self
            .events
            .last()
            .map(|e| e.entry_hash.clone())
            .unwrap_or_else(|| GENESIS_HASH.to_string());
        let timestamp_iso = timestamp_iso.into();
        let event_type = event_type.into();
        let target = target.into();
        let disposition = disposition.into();
        let details = details.into();

        let entry_hash = compute_entry_hash(
            index,
            &timestamp_iso,
            &event_type,
            &target,
            &disposition,
            &details,
            &prev_hash,
        );

        self.events.push(AuditEvent {
            index,
            timestamp_iso,
            event_type,
            target,
            disposition,
            details,
            prev_hash,
            entry_hash,
        });
        self.events.last().expect("just pushed event")
    }

    /// Recomputes every link in the chain. Returns the verified event count on success.
    pub fn verify_chain(&self) -> Result<usize, String> {
        let mut expected_prev = GENESIS_HASH.to_string();
        for (expected_idx, event) in self.events.iter().enumerate() {
            if event.index != expected_idx as u64 {
                return Err(format!(
                    "Chain index gap at position {}: found index {}",
                    expected_idx, event.index
                ));
            }
            if event.prev_hash != expected_prev {
                return Err(format!(
                    "Chain link broken at event {}: prev_hash mismatch",
                    expected_idx
                ));
            }
            let recomputed = compute_entry_hash(
                event.index,
                &event.timestamp_iso,
                &event.event_type,
                &event.target,
                &event.disposition,
                &event.details,
                &event.prev_hash,
            );
            if event.entry_hash != recomputed {
                return Err(format!(
                    "Event {} failed SHA-256 digest verification",
                    expected_idx
                ));
            }
            expected_prev = event.entry_hash.clone();
        }
        Ok(self.events.len())
    }

    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, body).map_err(|e| e.to_string())
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_intact_chain_and_detects_tampering_or_deletion() {
        let mut chain = AuditChain::new();
        chain.append("2026-12-30T00:00:00Z", "SCAN", "a.exe", "Clean", "0 hits");
        chain.append("2026-12-30T00:01:00Z", "QUARANTINE", "b.exe", "Malicious", "SIG-EICAR");
        chain.append("2026-12-30T00:02:00Z", "RESTORE", "b.exe", "Restored", "Verified");
        assert_eq!(chain.verify_chain().unwrap(), 3);

        let mut mutated = chain.clone();
        mutated.events[1].disposition = "Clean".to_string();
        assert!(mutated.verify_chain().is_err());

        let mut deleted = chain.clone();
        deleted.events.remove(0);
        assert!(deleted.verify_chain().is_err());
    }

    #[test]
    fn persists_and_reloads_json_chain() {
        let tmp = std::env::temp_dir().join(format!("maut_audit_test_{}.json", std::process::id()));
        let mut chain = AuditChain::new();
        chain.append("2026-12-30T00:00:00Z", "BUNDLE_VERIFY", "sig-v1", "Valid", "fresh");
        chain.save_json(&tmp).unwrap();
        let reloaded = AuditChain::load_json(&tmp).unwrap();
        assert_eq!(reloaded.verify_chain().unwrap(), 1);
        assert_eq!(reloaded.events, chain.events);
        let _ = fs::remove_file(&tmp);
    }
}
