use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HeuristicReport {
    pub entropy_bits: f64,
    pub high_entropy_packed: bool,
    pub double_extension: bool,
    pub detected_magic: String,
    pub extension_mismatch: bool,
    pub risk_score: f64,
    pub findings: Vec<String>,
}

/// Computes Shannon entropy in bits/byte (0.0..=8.0). Values >= 7.2 often indicate packed/encrypted payloads.
pub fn shannon_entropy(data: &[u8]) -> f64 {
    if data.is_empty() {
        return 0.0;
    }
    let mut freq = [0usize; 256];
    for &b in data {
        freq[b as usize] += 1;
    }
    let len = data.len() as f64;
    let mut ent = 0.0;
    for &count in &freq {
        if count > 0 {
            let p = (count as f64) / len;
            ent -= p * p.log2();
        }
    }
    (ent * 1000.0).round() / 1000.0
}

pub fn detect_magic(data: &[u8]) -> &'static str {
    if data.len() >= 2 && data[0] == b'M' && data[1] == b'Z' {
        "pe_executable"
    } else if data.len() >= 4 && &data[0..4] == b"\x7fELF" {
        "elf_executable"
    } else if data.len() >= 4 && &data[0..4] == b"%PDF" {
        "pdf_document"
    } else if data.len() >= 4 && &data[0..4] == b"PK\x03\x04" {
        "zip_archive"
    } else {
        "unknown"
    }
}

pub fn has_double_extension(filename: &str) -> bool {
    let lower = filename.to_ascii_lowercase();
    let exec_exts = [".exe", ".scr", ".bat", ".cmd", ".ps1", ".vbs", ".js", ".hta", ".dll"];
    let decoy_exts = [".pdf", ".doc", ".docx", ".xls", ".xlsx", ".jpg", ".jpeg", ".png", ".txt"];
    for exec in exec_exts {
        if let Some(stem) = lower.strip_suffix(exec) {
            if decoy_exts.iter().any(|d| stem.ends_with(d)) {
                return true;
            }
        }
    }
    false
}

pub fn inspect_bytes(filename: &str, data: &[u8]) -> HeuristicReport {
    let entropy_bits = shannon_entropy(data);
    let high_entropy_packed = data.len() >= 256 && entropy_bits >= 7.2;
    let double_extension = has_double_extension(filename);
    let detected_magic = detect_magic(data).to_string();

    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let is_exec_magic = matches!(detected_magic.as_str(), "pe_executable" | "elf_executable");
    let claims_doc = matches!(ext.as_str(), "pdf" | "txt" | "jpg" | "jpeg" | "png" | "doc" | "docx" | "csv");
    let extension_mismatch = is_exec_magic && claims_doc;

    let mut findings = Vec::new();
    let mut risk: f64 = 0.0;
    if high_entropy_packed {
        findings.push(format!("High Shannon entropy ({:.2} bits/byte): possible packed/encrypted payload", entropy_bits));
        risk += 0.35;
    }
    if double_extension {
        findings.push(format!("Suspicious double extension detected: {}", filename));
        risk += 0.45;
    }
    if extension_mismatch {
        findings.push(format!("Magic-byte mismatch: {} masquerading as .{}", detected_magic, ext));
        risk += 0.65;
    }

    HeuristicReport {
        entropy_bits,
        high_entropy_packed,
        double_extension,
        detected_magic,
        extension_mismatch,
        risk_score: risk.clamp(0.0, 1.0),
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entropy_bounds_are_accurate() {
        assert_eq!(shannon_entropy(&[0u8; 128]), 0.0);
        let uniform: Vec<u8> = (0u8..=255).collect();
        assert!((shannon_entropy(&uniform) - 8.0).abs() < 0.001);
    }

    #[test]
    fn flags_double_ext_and_pe_spoofing() {
        let rep = inspect_bytes("invoice.pdf.exe", b"MZ\x90\x00test");
        assert!(rep.double_extension);
        assert_eq!(rep.detected_magic, "pe_executable");

        let spoof = inspect_bytes("report.pdf", b"MZ\x90\x00hidden");
        assert!(spoof.extension_mismatch);
        assert!(spoof.risk_score >= 0.65);
    }
}
