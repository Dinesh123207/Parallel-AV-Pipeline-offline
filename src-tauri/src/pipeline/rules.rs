use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticRule {
    pub id: String,
    pub severity: String,
    pub description: String,
    pub pattern: String,
    pub case_insensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleMatch {
    pub rule_id: String,
    pub severity: String,
    pub description: String,
}

pub fn builtin_rules() -> Vec<StaticRule> {
    vec![
        StaticRule {
            id: "SIG-EICAR-TEST-001".to_string(),
            severity: "high".to_string(),
            description: "Standard EICAR antivirus test string".to_string(),
            pattern: r"X5O!P%@AP\[4\\PZX54\(P\^\)7CC\)7\}\$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!\$H\+H\*".to_string(),
            case_insensitive: false,
        },
        StaticRule {
            id: "IOC-PS-CRADLE-002".to_string(),
            severity: "high".to_string(),
            description: "Encoded PowerShell download/execution cradle".to_string(),
            pattern: r"powershell(?:\.exe)?\s+.*(?:-enc|-encodedcommand|downloadstring|iex)".to_string(),
            case_insensitive: true,
        },
        StaticRule {
            id: "IOC-LOLBIN-CERTUTIL-003".to_string(),
            severity: "medium".to_string(),
            description: "Certutil / Bitsadmin remote payload fetch pattern".to_string(),
            pattern: r"(certutil\s+.*-urlcache|bitsadmin\s+.*/transfer)".to_string(),
            case_insensitive: true,
        },
        StaticRule {
            id: "IOC-SCRIPT-DROPPER-004".to_string(),
            severity: "medium".to_string(),
            description: "Suspicious WScript/Shell execution token in script or macro".to_string(),
            pattern: r"(WScript\.Shell|CreateObject\(|AutoOpen\()".to_string(),
            case_insensitive: true,
        },
        StaticRule {
            id: "IOC-REVSHELL-005".to_string(),
            severity: "high".to_string(),
            description: "Common interactive reverse-shell command pattern".to_string(),
            pattern: r"(/bin/(?:sh|bash)\s+-i\s+>&\s*/dev/tcp/|nc\s+-e\s+/bin/)".to_string(),
            case_insensitive: true,
        },
    ]
}

pub fn load_rules_json(path: &Path) -> Result<Vec<StaticRule>, String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&raw).map_err(|e| e.to_string())
}

pub fn scan_bytes_with_rules(data: &[u8], rules: &[StaticRule]) -> Vec<RuleMatch> {
    let text = String::from_utf8_lossy(data);
    let mut matches = Vec::new();
    for rule in rules {
        let pat = if rule.case_insensitive {
            format!("(?i){}", rule.pattern)
        } else {
            rule.pattern.clone()
        };
        if let Ok(re) = Regex::new(&pat) {
            if re.is_match(&text) {
                matches.push(RuleMatch {
                    rule_id: rule.id.clone(),
                    severity: rule.severity.clone(),
                    description: rule.description.clone(),
                });
            }
        }
    }
    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_eicar_and_lolbin_patterns() {
        let rules = builtin_rules();
        let eicar = b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*";
        let hits = scan_bytes_with_rules(eicar, &rules);
        assert!(hits.iter().any(|m| m.rule_id == "SIG-EICAR-TEST-001"));

        let ps = b"powershell.exe -EncodedCommand ZQBjAGgAbwA=";
        let hits_ps = scan_bytes_with_rules(ps, &rules);
        assert!(hits_ps.iter().any(|m| m.rule_id == "IOC-PS-CRADLE-002"));

        assert!(scan_bytes_with_rules(b"hello clean world", &rules).is_empty());
    }
}
