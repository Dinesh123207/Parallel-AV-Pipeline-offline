/**
 * Client-side TypeScript SDK mirroring the Rust `src-tauri/src/pipeline/*` modules.
 * Provides shared types and pure helpers for SARIF/CSV/JSON export, majority consensus,
 * and Shannon entropy inspection without adding runtime dependencies.
 */

export type VerdictLevel = "Clean" | "Suspicious" | "Malicious" | "Error";

export interface EngineVerdict {
  engine: string;
  level: VerdictLevel;
  signature?: string | null;
  elapsed_ms: number;
}

export interface ConsensusResult {
  disposition: VerdictLevel;
  score: number;
  engines_queried: number;
  engines_malicious: number;
  engines_suspicious: number;
  signatures: string[];
}

export interface HeuristicReport {
  entropy_bits: number;
  high_entropy_packed: boolean;
  double_extension: boolean;
  detected_magic: string;
  extension_mismatch: boolean;
  risk_score: number;
  findings: string[];
}

export interface RuleMatch {
  rule_id: string;
  severity: string;
  description: string;
}

export interface QuarantineRecord {
  id: string;
  sha256: string;
  original_path: string;
  vault_file: string;
  triggers: string[];
  size_bytes: number;
  quarantined_at: string;
}

export interface AuditEvent {
  index: number;
  timestamp_iso: string;
  event_type: string;
  target: string;
  disposition: string;
  details: string;
  prev_hash: string;
  entry_hash: string;
}

export interface SarifFinding {
  file_path: string;
  sha256: string;
  rule_id: string;
  message: string;
  consensus: ConsensusResult;
}

export interface BundleVerification {
  valid: boolean;
  stale: boolean;
  age_days: number;
  missing_files: string[];
  hash_mismatches: string[];
  size_mismatches: string[];
  path_rejections: string[];
  errors: string[];
}

export const SARIF_SCHEMA_URL = "https://json.schemastore.org/sarif-2.1.0.json";

export function computeShannonEntropy(bytes: Uint8Array): number {
  if (bytes.length === 0) return 0;
  const freq = new Uint32Array(256);
  for (let i = 0; i < bytes.length; i += 1) {
    freq[bytes[i]] += 1;
  }
  let entropy = 0;
  for (let i = 0; i < 256; i += 1) {
    const count = freq[i];
    if (count > 0) {
      const p = count / bytes.length;
      entropy -= p * Math.log2(p);
    }
  }
  return Math.round(entropy * 1000) / 1000;
}

export function evaluateMajorityVote(
  verdicts: EngineVerdict[],
  requiredMalicious = 2
): ConsensusResult {
  const active = verdicts.filter((v) => v.level !== "Error");
  const engines_malicious = active.filter((v) => v.level === "Malicious").length;
  const engines_suspicious = active.filter((v) => v.level === "Suspicious").length;
  const signatures = active
    .map((v) => v.signature)
    .filter((s): s is string => typeof s === "string" && s.length > 0);

  if (active.length === 0) {
    return {
      disposition: "Error",
      score: 0,
      engines_queried: 0,
      engines_malicious: 0,
      engines_suspicious: 0,
      signatures,
    };
  }

  const ratio = (engines_malicious + 0.5 * engines_suspicious) / active.length;
  let disposition: VerdictLevel = "Clean";
  let score = ratio;
  if (engines_malicious >= requiredMalicious) {
    disposition = "Malicious";
    score = Math.max(ratio, 0.75);
  } else if (engines_malicious > 0 || engines_suspicious >= requiredMalicious) {
    disposition = "Suspicious";
  }

  return {
    disposition,
    score: Math.round(score * 1000) / 1000,
    engines_queried: active.length,
    engines_malicious,
    engines_suspicious,
    signatures,
  };
}

function verdictToSarifLevel(level: VerdictLevel): "error" | "warning" | "note" {
  if (level === "Malicious") return "error";
  if (level === "Suspicious") return "warning";
  return "note";
}

export function buildSarifDocument(
  toolVersion: string,
  findings: SarifFinding[],
  includeClean = false
): Record<string, unknown> {
  const seen = new Set<string>();
  const rules: Array<Record<string, unknown>> = [];
  const results: Array<Record<string, unknown>> = [];

  for (const finding of findings) {
    if (!includeClean && finding.consensus.disposition === "Clean") continue;
    const level = verdictToSarifLevel(finding.consensus.disposition);
    if (!seen.has(finding.rule_id)) {
      seen.add(finding.rule_id);
      rules.push({
        id: finding.rule_id,
        shortDescription: { text: `MAUT offline pipeline finding (${finding.rule_id})` },
        defaultConfiguration: { level },
      });
    }
    results.push({
      ruleId: finding.rule_id,
      level,
      message: { text: finding.message },
      locations: [
        {
          physicalLocation: {
            artifactLocation: { uri: finding.file_path.replace(/\\/g, "/") },
          },
        },
      ],
      fingerprints: { sha256: finding.sha256.toLowerCase() },
      properties: {
        score: finding.consensus.score,
        enginesQueried: finding.consensus.engines_queried,
        enginesMalicious: finding.consensus.engines_malicious,
        enginesSuspicious: finding.consensus.engines_suspicious,
        signatures: finding.consensus.signatures,
      },
    });
  }

  return {
    $schema: SARIF_SCHEMA_URL,
    version: "2.1.0",
    runs: [
      {
        tool: {
          driver: {
            name: "MAUT Parallel AV Pipeline",
            version: toolVersion,
            informationUri: "https://github.com/Dinesh123207/Parallel-AV-Pipeline-offline",
            rules,
          },
        },
        results,
      },
    ],
  };
}

function escapeCsvCell(value: string | number): string {
  const raw = String(value);
  // Mitigate spreadsheet formula injection when CSV reports are opened in Excel/Sheets.
  const safe = /^[=+\-@\t\r]/.test(raw) ? `'${raw}` : raw;
  return `"${safe.replace(/"/g, '""')}"`;
}

export function exportFindingsToCsv(findings: SarifFinding[]): string {
  const header = [
    "file_path",
    "sha256",
    "rule_id",
    "disposition",
    "score",
    "engines_queried",
    "engines_malicious",
    "engines_suspicious",
    "signatures",
    "message",
  ].join(",");

  const rows = findings.map((f) =>
    [
      escapeCsvCell(f.file_path),
      escapeCsvCell(f.sha256.toLowerCase()),
      escapeCsvCell(f.rule_id),
      escapeCsvCell(f.consensus.disposition),
      escapeCsvCell(f.consensus.score),
      escapeCsvCell(f.consensus.engines_queried),
      escapeCsvCell(f.consensus.engines_malicious),
      escapeCsvCell(f.consensus.engines_suspicious),
      escapeCsvCell(f.consensus.signatures.join("; ")),
      escapeCsvCell(f.message),
    ].join(",")
  );

  return [header, ...rows].join("\n");
}

export function exportFindingsToJson(findings: SarifFinding[]): string {
  return JSON.stringify(findings, null, 2);
}
