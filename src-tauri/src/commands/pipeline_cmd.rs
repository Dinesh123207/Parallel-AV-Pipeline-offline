use audit0::pipeline::audit_chain::{AuditChain, AuditEvent};
use audit0::pipeline::bundle::{load_manifest_json, verify_bundle, BundleVerification};
use audit0::pipeline::consensus::{
    default_weights, evaluate_consensus, ConsensusResult, ConsensusStrategy, EngineVerdict,
};
use audit0::pipeline::guardrails::{evaluate_file_policy, GuardrailPolicy, PolicyDecision};
use audit0::pipeline::hash_cache::sha256_file;
use audit0::pipeline::heuristics::{inspect_bytes, HeuristicReport};
use audit0::pipeline::quarantine::{QuarantineRecord, QuarantineVault};
use audit0::pipeline::rules::{builtin_rules, scan_bytes_with_rules, RuleMatch, StaticRule};
use audit0::pipeline::sarif::{build_sarif_report_with_options, SarifFinding};
use chrono::Utc;
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_INLINE_TRIAGE_BYTES: u64 = 50 * 1024 * 1024; // 50 MiB cap for in-memory heuristic/IOC triage

#[derive(Debug, Clone, Serialize)]
pub struct OfflineTriageReport {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub heuristics: HeuristicReport,
    pub rule_matches: Vec<RuleMatch>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditVerifyResult {
    pub valid: bool,
    pub verified_events: usize,
    pub error: Option<String>,
}

fn load_or_new_chain(chain_path: &Path) -> Result<AuditChain, String> {
    if !chain_path.exists() {
        return Ok(AuditChain::new());
    }
    AuditChain::load_json(chain_path)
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

#[tauri::command]
pub fn audit_list(chain_path: String) -> Result<Vec<AuditEvent>, String> {
    Ok(load_or_new_chain(Path::new(&chain_path))?.events)
}

#[tauri::command]
pub fn audit_append(
    chain_path: String,
    event_type: String,
    target: String,
    disposition: String,
    details: String,
) -> Result<AuditEvent, String> {
    let path = Path::new(&chain_path);
    let mut chain = load_or_new_chain(path)?;
    let event = chain
        .append(Utc::now().to_rfc3339(), event_type, target, disposition, details)
        .clone();
    chain.save_json(path)?;
    Ok(event)
}

#[tauri::command]
pub fn audit_verify(chain_path: String) -> Result<AuditVerifyResult, String> {
    let chain = load_or_new_chain(Path::new(&chain_path))?;
    match chain.verify_chain() {
        Ok(count) => Ok(AuditVerifyResult {
            valid: true,
            verified_events: count,
            error: None,
        }),
        Err(err) => Ok(AuditVerifyResult {
            valid: false,
            verified_events: 0,
            error: Some(err),
        }),
    }
}

#[tauri::command]
pub fn export_sarif_report(
    tool_version: String,
    findings: Vec<SarifFinding>,
    include_clean: Option<bool>,
) -> serde_json::Value {
    build_sarif_report_with_options(&tool_version, &findings, include_clean.unwrap_or(false))
}

#[tauri::command]
pub fn get_default_guardrails() -> GuardrailPolicy {
    GuardrailPolicy::default()
}

#[tauri::command]
pub fn evaluate_guardrails(
    filename: String,
    size_bytes: u64,
    archive_depth: u32,
    policy: Option<GuardrailPolicy>,
) -> PolicyDecision {
    let active_policy = policy.unwrap_or_default();
    evaluate_file_policy(&filename, size_bytes, archive_depth, &active_policy)
}

#[tauri::command]
pub fn verify_offline_bundle(
    bundle_root: String,
    manifest_path: String,
    max_age_days: Option<u64>,
) -> Result<BundleVerification, String> {
    let manifest = load_manifest_json(Path::new(&manifest_path))?;
    let now_sec = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    Ok(verify_bundle(
        Path::new(&bundle_root),
        &manifest,
        now_sec,
        max_age_days.unwrap_or(30),
    ))
}
