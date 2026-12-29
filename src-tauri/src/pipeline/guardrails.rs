use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardrailPolicy {
    pub max_file_bytes: u64,
    pub max_archive_depth: u32,
    pub max_compression_ratio: f64,
    pub max_extracted_bytes: u64,
    pub engine_timeout_secs: u64,
    pub skip_extensions: Vec<String>,
    pub priority_extensions: Vec<String>,
}

impl Default for GuardrailPolicy {
    fn default() -> Self {
        Self {
            max_file_bytes: 250 * 1024 * 1024, // 250 MiB
            max_archive_depth: 5,
            max_compression_ratio: 100.0,
            max_extracted_bytes: 512 * 1024 * 1024, // 512 MiB
            engine_timeout_secs: 30,
            skip_extensions: vec!["tmp", "swp", "lock"]
                .into_iter()
                .map(String::from)
                .collect(),
            priority_extensions: vec![
                "exe", "dll", "sys", "scr", "ps1", "bat", "cmd", "vbs", "js", "hta", "elf", "sh",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PolicyDecision {
    Scan { priority: bool, timeout_secs: u64 },
    Skip { reason: String },
    FlagSuspicious { reason: String },
}

fn normalized_ext(filename: &str) -> String {
    Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Detects likely zip-bomb entries by compression ratio or absolute expanded size.
pub fn is_potential_zip_bomb(
    compressed_bytes: u64,
    uncompressed_bytes: u64,
    policy: &GuardrailPolicy,
) -> bool {
    if uncompressed_bytes > policy.max_extracted_bytes {
        return true;
    }
    if compressed_bytes == 0 {
        return uncompressed_bytes > 0;
    }
    let ratio = (uncompressed_bytes as f64) / (compressed_bytes as f64);
    ratio > policy.max_compression_ratio
}

/// Pre-filters files before launching heavy parallel AV engines.
pub fn evaluate_file_policy(
    filename: &str,
    size_bytes: u64,
    archive_depth: u32,
    policy: &GuardrailPolicy,
) -> PolicyDecision {
    if archive_depth > policy.max_archive_depth {
        return PolicyDecision::FlagSuspicious {
            reason: format!(
                "Archive nesting depth {} exceeds limit {}",
                archive_depth, policy.max_archive_depth
            ),
        };
    }

    if size_bytes > policy.max_file_bytes {
        return PolicyDecision::Skip {
            reason: format!(
                "File size {} bytes exceeds max guardrail {} bytes",
                size_bytes, policy.max_file_bytes
            ),
        };
    }

    let ext = normalized_ext(filename);
    if !ext.is_empty() && policy.skip_extensions.iter().any(|s| s.eq_ignore_ascii_case(&ext)) {
        return PolicyDecision::Skip {
            reason: format!("Extension .{} is excluded by policy", ext),
        };
    }

    let priority = !ext.is_empty()
        && policy
            .priority_extensions
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&ext));

    PolicyDecision::Scan {
        priority,
        timeout_secs: policy.engine_timeout_secs,
    }
}

pub fn evaluate_archive_entry(
    compressed_bytes: u64,
    uncompressed_bytes: u64,
    depth: u32,
    policy: &GuardrailPolicy,
) -> PolicyDecision {
    if depth > policy.max_archive_depth {
        return PolicyDecision::FlagSuspicious {
            reason: format!(
                "Archive recursion depth {} exceeds guardrail {}",
                depth, policy.max_archive_depth
            ),
        };
    }
    if is_potential_zip_bomb(compressed_bytes, uncompressed_bytes, policy) {
        return PolicyDecision::FlagSuspicious {
            reason: format!(
                "Potential zip-bomb ({} -> {} bytes)",
                compressed_bytes, uncompressed_bytes
            ),
        };
    }
    PolicyDecision::Scan {
        priority: false,
        timeout_secs: policy.engine_timeout_secs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_size_extension_and_priority_rules() {
        let policy = GuardrailPolicy::default();

        assert_eq!(
            evaluate_file_policy("dropper.EXE", 4096, 0, &policy),
            PolicyDecision::Scan {
                priority: true,
                timeout_secs: 30
            }
        );
        assert!(matches!(
            evaluate_file_policy("cache.TMP", 128, 0, &policy),
            PolicyDecision::Skip { .. }
        ));
        assert!(matches!(
            evaluate_file_policy("disk.iso", policy.max_file_bytes + 1, 0, &policy),
            PolicyDecision::Skip { .. }
        ));
        assert!(matches!(
            evaluate_file_policy("nested.zip", 1024, 6, &policy),
            PolicyDecision::FlagSuspicious { .. }
        ));
    }

    #[test]
    fn detects_zip_bomb_ratios_and_zero_compressed_edge_case() {
        let policy = GuardrailPolicy::default();
        assert!(is_potential_zip_bomb(1024, 200 * 1024, &policy));
        assert!(is_potential_zip_bomb(0, 64, &policy));
        assert!(!is_potential_zip_bomb(1024, 4096, &policy));
        assert!(matches!(
            evaluate_archive_entry(100, 50_000, 1, &policy),
            PolicyDecision::FlagSuspicious { .. }
        ));
    }
}
