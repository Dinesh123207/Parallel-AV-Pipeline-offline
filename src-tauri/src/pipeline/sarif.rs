use crate::pipeline::consensus::{ConsensusResult, VerdictLevel};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

pub const SARIF_SCHEMA_URL: &str = "https://json.schemastore.org/sarif-2.1.0.json";
pub const SARIF_VERSION: &str = "2.1.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifFinding {
    pub file_path: String,
    pub sha256: String,
    pub rule_id: String,
    pub message: String,
    pub consensus: ConsensusResult,
}

pub fn verdict_to_sarif_level(level: &VerdictLevel) -> &'static str {
    match level {
        VerdictLevel::Malicious => "error",
        VerdictLevel::Suspicious => "warning",
        VerdictLevel::Clean | VerdictLevel::Error => "note",
    }
}

fn normalize_artifact_uri(path: &str) -> String {
    path.replace('\\', "/")
}

/// Converts multi-engine consensus findings into a SARIF v2.1.0 JSON report for SIEM/SOC ingestion.
pub fn build_sarif_report(tool_version: &str, findings: &[SarifFinding]) -> Value {
    build_sarif_report_with_options(tool_version, findings, false)
}

pub fn build_sarif_report_with_options(
    tool_version: &str,
    findings: &[SarifFinding],
    include_clean: bool,
) -> Value {
    let mut seen_rules = HashSet::new();
    let mut rules: Vec<Value> = Vec::new();
    let mut results: Vec<Value> = Vec::new();

    for finding in findings {
        if !include_clean && finding.consensus.disposition == VerdictLevel::Clean {
            continue;
        }

        if seen_rules.insert(finding.rule_id.clone()) {
            rules.push(json!({
                "id": finding.rule_id,
                "shortDescription": {
                    "text": format!("MAUT offline pipeline finding ({})", finding.rule_id)
                },
                "defaultConfiguration": {
                    "level": verdict_to_sarif_level(&finding.consensus.disposition)
                }
            }));
        }

        results.push(json!({
            "ruleId": finding.rule_id,
            "level": verdict_to_sarif_level(&finding.consensus.disposition),
            "message": {
                "text": finding.message
            },
            "locations": [{
                "physicalLocation": {
                    "artifactLocation": {
                        "uri": normalize_artifact_uri(&finding.file_path)
                    }
                }
            }],
            "fingerprints": {
                "sha256": finding.sha256.to_ascii_lowercase()
            },
            "properties": {
                "score": finding.consensus.score,
                "enginesQueried": finding.consensus.engines_queried,
                "enginesMalicious": finding.consensus.engines_malicious,
                "enginesSuspicious": finding.consensus.engines_suspicious,
                "signatures": finding.consensus.signatures
            }
        }));
    }

    json!({
        "$schema": SARIF_SCHEMA_URL,
        "version": SARIF_VERSION,
        "runs": [{
            "tool": {
                "driver": {
                    "name": "MAUT Parallel AV Pipeline",
                    "version": tool_version,
                    "informationUri": "https://github.com/Dinesh123207/Parallel-AV-Pipeline-offline",
                    "rules": rules
                }
            },
            "results": results
        }]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_consensus(disposition: VerdictLevel, score: f64) -> ConsensusResult {
        ConsensusResult {
            disposition,
            score,
            engines_queried: 3,
            engines_malicious: if score >= 0.7 { 2 } else { 0 },
            engines_suspicious: if score > 0.0 && score < 0.7 { 1 } else { 0 },
            signatures: vec!["SIG-EICAR-TEST-001".to_string()],
        }
    }

    #[test]
    fn emits_valid_sarif_2_1_0_with_deduped_rules_and_normalized_uri() {
        let findings = vec![
            SarifFinding {
                file_path: r"C:\samples\eicar.com".to_string(),
                sha256: "ABCD".repeat(16),
                rule_id: "SIG-EICAR-TEST-001".to_string(),
                message: "EICAR detected by consensus".to_string(),
                consensus: sample_consensus(VerdictLevel::Malicious, 0.9),
            },
            SarifFinding {
                file_path: r"C:\samples\copy.com".to_string(),
                sha256: "1234".repeat(16),
                rule_id: "SIG-EICAR-TEST-001".to_string(),
                message: "Duplicate rule hit".to_string(),
                consensus: sample_consensus(VerdictLevel::Suspicious, 0.4),
            },
            SarifFinding {
                file_path: r"C:\samples\readme.txt".to_string(),
                sha256: "0000".repeat(16),
                rule_id: "CLEAN".to_string(),
                message: "Clean file".to_string(),
                consensus: sample_consensus(VerdictLevel::Clean, 0.0),
            },
        ];

        let report = build_sarif_report("0.1.0", &findings);
        assert_eq!(report["version"], "2.1.0");
        assert_eq!(report["$schema"], SARIF_SCHEMA_URL);
        let rules = report["runs"][0]["tool"]["driver"]["rules"].as_array().unwrap();
        assert_eq!(rules.len(), 1);
        let results = report["runs"][0]["results"].as_array().unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0]["level"], "error");
        assert_eq!(
            results[0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"],
            "C:/samples/eicar.com"
        );
        assert_eq!(results[0]["fingerprints"]["sha256"], "abcd".repeat(16));

        let with_clean = build_sarif_report_with_options("0.1.0", &findings, true);
        assert_eq!(with_clean["runs"][0]["results"].as_array().unwrap().len(), 3);
    }
}
