<p align="center">
  <img src="./assets/readme-hero.svg" width="100%" alt="Parallel-AV-Pipeline-offline — Project Banner" />
</p>

# Parallel AV Pipeline (Offline)

## Detailed Summary

Offline desktop antivirus pipeline application prototype built with **Tauri**, **Rust**, **React**, **TypeScript**, and **Tailwind CSS**. Pairs a native Rust desktop shell (`src-tauri/`) with a Radix UI / shadcn-style React dashboard (`src/`) for offline scanning workflows, accompanied by the architectural specification PDF (`OFFLINE AV PIPELINE ANTIVIRUS.pdf`).

## Architecture / Flow Diagram

```mermaid
flowchart LR
  UI["React + TypeScript + Radix UI (src/)"] <-->|"@tauri-apps/api IPC"| SHELL["Tauri Rust Shell (src-tauri/)"]
  SHELL --> CACHE["1. SHA-256 Hash Cache & Allow/Deny"]
  CACHE --> PRE["2. Guardrails, Heuristics & IOC Rules"]
  PRE --> PIPE["3. Parallel Multi-Engine Scan"]
  PIPE --> CONS["4. Consensus Engine"]
  CONS --> OUT["5. Quarantine Vault, Audit Chain & SARIF 2.1.0"]
  BUNDLE["Offline Bundle Verifier"] -.-> PRE
  DOCS["Design PDF (OFFLINE AV PIPELINE ANTIVIRUS.pdf)"] -.-> SHELL
```

## Process Flow

```mermaid
flowchart TD
  A["1. User selects scan target or workflow in React UI"] --> B["2. Frontend invokes Tauri IPC command"]
  B --> C["3. Guardrails & SHA-256 cache triage files offline"]
  C --> D["4. Static IOC rules, entropy/magic heuristics & parallel engines run"]
  D --> E["5. Consensus engine aggregates verdicts & exports SARIF/CSV/JSON"]
  E --> F["6. Quarantine vault & SHA-256 audit chain record flagged items"]
```

## Offline Pipeline Modules (`src-tauri/src/pipeline/` & `src/utils/`)

| # | Module | Purpose |
| :--- | :--- | :--- |
| 1 | `src-tauri/src/pipeline/hash_cache.rs` | Pure-Rust FIPS 180-4 SHA-256 + TTL allowlist/denylist cache (denylist priority) |
| 2 | `src-tauri/src/pipeline/consensus.rs` | Multi-engine verdict aggregator (`Unanimous`, `MajorityMOfN`, `WeightedRisk`) |
| 3 | `src-tauri/src/pipeline/heuristics.rs` | Shannon entropy packed-payload check, magic-byte inspection (`MZ`/`ELF`/`%PDF`/`PK`), double-extension & spoofing detection |
| 4 | `src-tauri/src/pipeline/rules.rs` | YARA-style static IOC rules scanner (EICAR, PowerShell cradles, LOLBins, droppers, reverse shells) |
| 5 | `src-tauri/src/pipeline/quarantine.rs` | Isolated vault with `vault_index.json`, reversible `0x5A` XOR header neutralization *(obfuscation, not cryptographic encryption)*, SHA-256-verified restore, and purge |
| 6 | `src-tauri/src/pipeline/sarif.rs` | Schema-valid SARIF v2.1.0 JSON exporter for SIEM/SOC ingestion with deduplicated rules and SHA-256 fingerprints |
| 7 | `src-tauri/src/pipeline/audit_chain.rs` | Tamper-evident length-prefixed SHA-256 hash-chained audit ledger with chain verification and JSON persistence |
| 8 | `src-tauri/src/pipeline/guardrails.rs` | Pre-filter policy enforcing max file size, archive nesting depth, zip-bomb compression ratio, extension policies, and engine timeouts |
| 9 | `src-tauri/src/pipeline/bundle.rs` | Air-gapped offline signature bundle manifest verifier (SHA-256, size, schema v1, staleness warnings, path-traversal blocking) |
| 10 | `src/utils/pipelineFeatures.ts` | Zero-dependency TypeScript SDK mirroring pipeline types with entropy, majority voting, SARIF builder, JSON export, and formula-safe CSV export |

> **Status note:** All 9 Rust modules compile under `pub mod pipeline;` in `src-tauri/src/lib.rs` and are unit-tested via `cargo test --manifest-path src-tauri/Cargo.toml` in GitHub Actions CI. They are ready to be wired directly into Tauri IPC commands and dashboard views.

## Tech Stack

| Layer | Technology |
| :--- | :--- |
| **Desktop Shell** | Tauri, Rust (`Cargo.toml`, `src-tauri/`) |
| **Frontend** | React, TypeScript, Vite, Tailwind CSS |
| **UI Components** | Radix UI primitives, class-variance-authority |
| **IPC Bridge** | `@tauri-apps/api` |
| **CI Verification** | GitHub Actions (`pnpm typecheck` + `vite build`, `cargo test` on `windows-latest`) |

## Getting Started

```bash
npm install
npm run dev       # frontend dev server
npm run tauri dev # native desktop app (requires Rust & Tauri CLI)
cargo test --manifest-path src-tauri/Cargo.toml # run Rust pipeline unit tests
```
