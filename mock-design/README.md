# `rust-graph` — UI/UX Mock Designs (Dark & Light Themes)

This folder contains **14 high-resolution UI mockups** representing the core and advanced screens, tabs, and workflows of **`rust-graph`**, a pure Rust desktop application built with `egui` / `eframe`.

> Tip: Open [`index.html`](./index.html) in any browser for an interactive gallery with theme filtering and full-screen zoom.

---

## Screen Index

| # | File | Theme | Feature / Tab |
| :-: | :--- | :---: | :--- |
| 01 | [`01-project-graph-dark.jpg`](./01-project-graph-dark.jpg) | Dark | **Main Architecture Graph** — Entry point (`src/main.rs`), crates, modules, functions, variables, bezier connections, minimap & right node inspector |
| 02 | [`02-project-graph-light.jpg`](./02-project-graph-light.jpg) | Light | **Main Architecture Graph (Light Mode)** — Clean daylight theme with high-contrast cards and semantic color-coded edges |
| 03 | [`03-context-menu-open-with-dark.jpg`](./03-context-menu-open-with-dark.jpg) | Dark | **File Click Menu & "Open With" IDE Submenu** — First menu option detects and launches Visual Studio Code, Visual Studio, RustRover, Zed, Neovim, etc. |
| 04 | [`04-code-editor-split-dark.jpg`](./04-code-editor-split-dark.jpg) | Dark | **Built-in Code Viewer & Editor (Split Graph)** — Syntax-highlighted Rust editor, unsaved indicator, Save (`Ctrl+S`), Format, and live file-level mini-graph |
| 05 | [`05-code-editor-light.jpg`](./05-code-editor-light.jpg) | Light | **Built-in Code Viewer & Editor (Light Mode)** — Daylight syntax highlighting, multi-file tabs, symbol outline & dependency summary |
| 06 | [`06-git-history-diff-dark.jpg`](./06-git-history-diff-dark.jpg) | Dark | **Git Commit History & Time-Travel Diff** — Visual file commit timeline, revision scrubber slider, side-by-side / unified / full-file diff, restore version |
| 07 | [`07-crate-dependencies-light.jpg`](./07-crate-dependencies-light.jpg) | Light | **Crate & Cargo Dependency Explorer** — Workspace crates vs. direct/transitive dependencies, version pills, feature flags & reverse-dependency inspector |
| 08 | [`08-welcome-project-hub-dark.jpg`](./08-welcome-project-hub-dark.jpg) | Dark | **Welcome / Add Rust Project Hub** — Drag-and-drop `Cargo.toml` / folder loader, recent projects with git branch & crate stats, theme & default IDE settings |
| 09 | [`09-call-chain-blast-radius-dark.jpg`](./09-call-chain-blast-radius-dark.jpg) | Dark | **Call-Chain & Blast-Radius Tracing** — 2-hop focus isolation showing upstream callers (cyan), downstream callees (emerald), and dimmed background nodes |
| 10 | [`10-git-diff-heatmap-graph-light.jpg`](./10-git-diff-heatmap-graph-light.jpg) | Light | **Git Diff Heatmap & Branch Architecture Diff** — Nodes tinted by branch diff status (added/modified/removed) with line counts and impacted module summary |
| 11 | [`11-unsafe-complexity-heatmap-dark.jpg`](./11-unsafe-complexity-heatmap-dark.jpg) | Dark | **Rust Code Audit Overlay** — `unsafe` spotlight badges, LOC/complexity heatmap, circular dependency detection, and unused/orphan module dimming |
| 12 | [`12-command-palette-search-dark.jpg`](./12-command-palette-search-dark.jpg) | Dark | **Fuzzy Command Palette (`Ctrl+K`)** — Instant symbol/file search with category filters and keyboard shortcuts to jump on graph, open code, or launch IDE |
| 13 | [`13-cargo-diagnostics-blame-light.jpg`](./13-cargo-diagnostics-blame-light.jpg) | Light | **Live `cargo check` / Clippy Badges & Inline Git Blame** — Compiler error/warning badges on graph nodes, inline `E0382` callouts, inline blame, and diagnostics drawer |
| 14 | [`14-trait-impl-export-dark.svg`](./14-trait-impl-export-dark.svg) | Dark | **Trait ↔ Impl Explorer & Diagram Export** — Visualizing trait implementors via dashed `impl` edges alongside the SVG / PNG / Mermaid export modal |

---

## Design System Tokens (Target `egui` Theme)

### Dark Theme
- **Canvas Background:** `#0E1117` (dot-grid `#1F2633`)
- **Panel / Card Surface:** `#161B22`
- **Elevated / Context Menu:** `#1E242E`
- **Borders:** `#28303D`
- **Primary Accent (Entry / Active):** `#F74C00` (Rust Orange)
- **Semantic Node Colors:**
  - `ENTRY`: `#F74C00`
  - `CRATE` / `MOD`: `#38BDF8`
  - `FN`: `#34D399`
  - `STRUCT` / `VAR`: `#A78BFA`

### Light Theme
- **Canvas Background:** `#F6F8FA` (dot-grid `#DCE2EA`)
- **Panel / Card Surface:** `#FFFFFF`
- **Borders:** `#D8DEE6`
- **Primary Text:** `#0F172A` / Secondary: `#475569`
- **Primary Accent (Entry / Active):** `#EA580C` (Rust Terracotta)
- **Semantic Node Colors:**
  - `ENTRY`: `#EA580C`
  - `CRATE` / `MOD`: `#2563EB`
  - `FN`: `#0D9488`
  - `STRUCT` / `VAR`: `#7C3AED`

---

## Previews

### 01. Main Architecture Graph (Dark)
![Project Graph Dark](./01-project-graph-dark.jpg)

### 02. Main Architecture Graph (Light)
![Project Graph Light](./02-project-graph-light.jpg)

### 03. File Context Menu — "Open With" External IDEs (Dark)
![Context Menu Open With](./03-context-menu-open-with-dark.jpg)

### 04. Built-in Code Editor & Live Split Mini-Graph (Dark)
![Code Editor Split Dark](./04-code-editor-split-dark.jpg)

### 05. Built-in Code Editor (Light)
![Code Editor Light](./05-code-editor-light.jpg)

### 06. Git Commit History & Time-Travel Diff (Dark)
![Git History Diff Dark](./06-git-history-diff-dark.jpg)

### 07. Crate & Cargo Dependency Explorer (Light)
![Crate Dependencies Light](./07-crate-dependencies-light.jpg)

### 08. Welcome & Add Rust Project Hub (Dark)
![Welcome Project Hub Dark](./08-welcome-project-hub-dark.jpg)

### 09. Call-Chain & Blast-Radius Subgraph Tracing (Dark)
![Call-Chain Blast Radius Dark](./09-call-chain-blast-radius-dark.jpg)

### 10. Git Diff Heatmap & Branch Architecture Diff (Light)
![Git Diff Heatmap Light](./10-git-diff-heatmap-graph-light.jpg)

### 11. Rust Code Audit Overlay — `unsafe`, Complexity & Cycles (Dark)
![Unsafe Complexity Heatmap Dark](./11-unsafe-complexity-heatmap-dark.jpg)

### 12. Fuzzy Command Palette `Ctrl+K` (Dark)
![Command Palette Dark](./12-command-palette-search-dark.jpg)

### 13. Live `cargo check` Badges & Inline Git Blame (Light)
![Cargo Diagnostics Blame Light](./13-cargo-diagnostics-blame-light.jpg)

### 14. Trait ↔ Impl Explorer & Export Architecture Diagram (Dark)
![Trait Impl Export Dark](./14-trait-impl-export-dark.svg)
