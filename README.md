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
  SHELL --> PIPE["Offline Scan & File Pipeline"]
  SHELL --> LOGS["Local Logs & Reports"]
  DOCS["Design PDF (OFFLINE AV PIPELINE ANTIVIRUS.pdf)"] -.-> SHELL
```

## Process Flow

```mermaid
flowchart TD
  A["1. User selects scan target or workflow in React UI"] --> B["2. Frontend invokes Tauri IPC command"]
  B --> C["3. Rust backend runs offline file / pipeline checks"]
  C --> D["4. Results & progress events stream back to UI"]
  D --> E["5. Radix / Tailwind views display status, alerts & logs"]
```

## Tech Stack

| Layer | Technology |
| :--- | :--- |
| **Desktop Shell** | Tauri, Rust (`Cargo.toml`, `src-tauri/`) |
| **Frontend** | React, TypeScript, Vite, Tailwind CSS |
| **UI Components** | Radix UI primitives, class-variance-authority |
| **IPC Bridge** | `@tauri-apps/api` |

## Getting Started

```bash
npm install
npm run dev       # frontend dev server
npm run tauri dev # native desktop app (requires Rust & Tauri CLI)
```
