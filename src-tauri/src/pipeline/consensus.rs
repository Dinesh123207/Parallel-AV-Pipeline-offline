use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum VerdictLevel {
    Clean,
    Suspicious,
    Malicious,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineVerdict {
    pub engine: String,
    pub level: VerdictLevel,
    pub signature: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ConsensusStrategy {
    Unanimous,
    MajorityMOfN(usize),
    WeightedRisk {
        weights: HashMap<String, f64>,
        suspicious_threshold: f64,
        malicious_threshold: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsensusResult {
    pub disposition: VerdictLevel,
    pub score: f64,
    pub engines_queried: usize,
    pub engines_malicious: usize,
    pub engines_suspicious: usize,
    pub signatures: Vec<String>,
}

pub fn default_weights() -> HashMap<String, f64> {
    let mut w = HashMap::new();
    w.insert("Windows Defender".to_string(), 0.30);
    w.insert("ESET".to_string(), 0.30);
    w.insert("ClamAV".to_string(), 0.20);
    w.insert("Kaspersky".to_string(), 0.35);
    w.insert("StaticRules".to_string(), 0.45);
    w.insert("Heuristics".to_string(), 0.20);
    w
}

/// Aggregates verdicts from parallel AV engines into one final disposition.
pub fn evaluate_consensus(verdicts: &[EngineVerdict], strategy: &ConsensusStrategy) -> ConsensusResult {
    let active: Vec<&EngineVerdict> = verdicts
        .iter()
        .filter(|v| v.level != VerdictLevel::Error)
        .collect();
    let engines_malicious = active.iter().filter(|v| v.level == VerdictLevel::Malicious).count();
    let engines_suspicious = active.iter().filter(|v| v.level == VerdictLevel::Suspicious).count();
    let signatures: Vec<String> = active
        .iter()
        .filter_map(|v| v.signature.clone())
        .collect();

    if active.is_empty() {
        return ConsensusResult {
            disposition: VerdictLevel::Error,
            score: 0.0,
            engines_queried: 0,
            engines_malicious: 0,
            engines_suspicious: 0,
            signatures,
        };
    }

    let (disposition, score) = match strategy {
        ConsensusStrategy::Unanimous => {
            if engines_malicious == active.len() {
                (VerdictLevel::Malicious, 1.0)
            } else if engines_malicious > 0 || engines_suspicious > 0 {
                (
                    VerdictLevel::Suspicious,
                    (engines_malicious as f64 + 0.5 * engines_suspicious as f64) / active.len() as f64,
                )
            } else {
                (VerdictLevel::Clean, 0.0)
            }
        }
        ConsensusStrategy::MajorityMOfN(required) => {
            let ratio = (engines_malicious as f64 + 0.5 * engines_suspicious as f64) / active.len() as f64;
            if engines_malicious >= *required {
                (VerdictLevel::Malicious, ratio.max(0.75))
            } else if engines_malicious > 0 || engines_suspicious >= *required {
                (VerdictLevel::Suspicious, ratio)
            } else {
                (VerdictLevel::Clean, ratio)
            }
        }
        ConsensusStrategy::WeightedRisk {
            weights,
            suspicious_threshold,
            malicious_threshold,
        } => {
            let mut total_weight = 0.0;
            let mut risk_weight = 0.0;
            for v in &active {
                let w = *weights.get(&v.engine).unwrap_or(&0.25);
                total_weight += w;
                match v.level {
                    VerdictLevel::Malicious => risk_weight += w,
                    VerdictLevel::Suspicious => risk_weight += w * 0.5,
                    _ => {}
                }
            }
            let normalized = if total_weight > 0.0 {
                (risk_weight / total_weight).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let level = if normalized >= *malicious_threshold {
                VerdictLevel::Malicious
            } else if normalized >= *suspicious_threshold {
                VerdictLevel::Suspicious
            } else {
                VerdictLevel::Clean
            };
            (level, (normalized * 1000.0).round() / 1000.0)
        }
    };

    ConsensusResult {
        disposition,
        score,
        engines_queried: active.len(),
        engines_malicious,
        engines_suspicious,
        signatures,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(engine: &str, level: VerdictLevel) -> EngineVerdict {
        let signature = if matches!(level, VerdictLevel::Malicious) {
            Some(format!("{}.Sig", engine))
        } else {
            None
        };
        EngineVerdict {
            engine: engine.to_string(),
            level,
            signature,
            elapsed_ms: 10,
        }
    }

    #[test]
    fn majority_and_weighted_strategies_work() {
        let verdicts = vec![
            mk("Windows Defender", VerdictLevel::Malicious),
            mk("ESET", VerdictLevel::Malicious),
            mk("ClamAV", VerdictLevel::Clean),
        ];
        let maj = evaluate_consensus(&verdicts, &ConsensusStrategy::MajorityMOfN(2));
        assert_eq!(maj.disposition, VerdictLevel::Malicious);
        assert_eq!(maj.signatures.len(), 2);

        let weighted = evaluate_consensus(
            &verdicts,
            &ConsensusStrategy::WeightedRisk {
                weights: default_weights(),
                suspicious_threshold: 0.3,
                malicious_threshold: 0.7,
            },
        );
        assert_eq!(weighted.disposition, VerdictLevel::Malicious);
        assert!(weighted.score >= 0.7);
    }

    #[test]
    fn ignores_errored_engines_and_handles_all_errors() {
        let v = vec![mk("Defender", VerdictLevel::Error)];
        assert_eq!(evaluate_consensus(&v, &ConsensusStrategy::Unanimous).disposition, VerdictLevel::Error);
    }
}
