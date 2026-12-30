use audit0::pipeline::consensus::{
    default_weights, evaluate_consensus, ConsensusResult, ConsensusStrategy, EngineVerdict,
};
use audit0::pipeline::hash_cache::sha256_file;
use audit0::pipeline::heuristics::{inspect_bytes, HeuristicReport};
use audit0::pipeline::quarantine::{QuarantineRecord, QuarantineVault};
use audit0::pipeline::rules::{builtin_rules, scan_bytes_with_rules, RuleMatch, StaticRule};
use chrono::Utc;
use serde::Serialize;
use std::fs;
use std::path::Path;

const MAX_INLINE_TRIAGE_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB cap for in-memory heuristic/IOC triage

#[derive(Debug, Clone, Serialize)]
pub struct OfflineTriageReport {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub heuristics: HeuristicReport,
    pub rule_matches: Vec<RuleMatch>,
}

#[tauri::command]
pub fn compute_file_sha256(path: String) -> Result<String, String> {
    sha256_file(Path::new(&path))
}

#[tauri::command]
pub fn list_static_rules() -> Vec<StaticRule> {
    builtin_rules()
}

#[tauri::command]
pub fn inspect_file_offline(path: String) -> Result<OfflineTriageReport, String> {
    let target = Path::new(&path);
    let meta = fs::metadata(target)
        .map_err(|e| format!("Failed to stat {}: {}", target.display(), e))?;
    if !meta.is_file() {
        return Err(format!("Path is not a regular file: {}", target.display()));
    }
    if meta.len() > MAX_INLINE_TRIAGE_BYTES {
        return Err(format!(
            "File exceeds inline triage limit ({} > {} bytes)",
            meta.len(),
            MAX_INLINE_TRIAGE_BYTES
        ));
    }

    let bytes = fs::read(target)
        .map_err(|e| format!("Failed to read {}: {}", target.display(), e))?;
    let sha256 = sha256_file(target)?;
    let filename = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&path);
    let heuristics = inspect_bytes(filename, &bytes);
    let rules = builtin_rules();
    let rule_matches = scan_bytes_with_rules(&bytes, &rules);

    Ok(OfflineTriageReport {
        path,
        sha256,
        size_bytes: meta.len(),
        heuristics,
        rule_matches,
    })
}

#[tauri::command]
pub fn evaluate_scan_consensus(
    verdicts: Vec<EngineVerdict>,
    strategy: Option<String>,
    required_malicious: Option<usize>,
) -> ConsensusResult {
    let chosen = match strategy.as_deref().unwrap_or("weighted") {
        "unanimous" => ConsensusStrategy::Unanimous,
        "majority" => ConsensusStrategy::MajorityMOfN(required_malicious.unwrap_or(2)),
        _ => ConsensusStrategy::WeightedRisk {
            weights: default_weights(),
            suspicious_threshold: 0.3,
            malicious_threshold: 0.7,
        },
    };
    evaluate_consensus(&verdicts, &chosen)
}

#[tauri::command]
pub fn quarantine_list(vault_dir: String) -> Result<Vec<QuarantineRecord>, String> {
    QuarantineVault::new(vault_dir).list()
}

#[tauri::command]
pub fn quarantine_file(
    vault_dir: String,
    source_path: String,
    triggers: Vec<String>,
) -> Result<QuarantineRecord, String> {
    let ts = Utc::now().to_rfc3339();
    QuarantineVault::new(vault_dir).quarantine(Path::new(&source_path), triggers, ts)
}

#[tauri::command]
pub fn quarantine_restore(
    vault_dir: String,
    id: String,
    dest_override: Option<String>,
) -> Result<String, String> {
    let dest = dest_override.as_deref().map(Path::new);
    let restored = QuarantineVault::new(vault_dir).restore(&id, dest)?;
    Ok(restored.to_string_lossy().to_string())
}

#[tauri::command]
pub fn quarantine_purge(vault_dir: String, id: String) -> Result<(), String> {
    QuarantineVault::new(vault_dir).purge(&id)
}
