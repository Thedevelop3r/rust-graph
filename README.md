# `rust-graph`

A fast, pure-Rust desktop application built with [`egui`](https://github.com/emilk/egui) / `eframe` for visually exploring, navigating, editing, and auditing **Rust**, **C/C++ (including Rust FFI bindings)**, **JavaScript/TypeScript**, **Python**, **Go**, **Java**, **C#**, and **hybrid multi-language** codebases of any size.

Open any single-language or hybrid repository to generate interactive architecture graphs, inspect Rust ↔ C/C++ FFI links, jump straight into external IDEs, edit files with syntax highlighting, inspect Git commit timelines and diffs, switch branches or checkout internal/fork PRs, and run native Cargo diagnostics on Rust workspaces—all in one native binary.

---

## Screenshots

| | |
| :---: | :---: |
| ![Screenshot 19](./screenshots/s19.png) | ![Screenshot 20](./screenshots/s20.png) |
| ![Screenshot 1](./screenshots/s1.png)   | ![Screenshot 2](./screenshots/s2.png)   |
| ![Screenshot 3](./screenshots/s3.png)   | ![Screenshot 4](./screenshots/s6.png)   |
| ![Screenshot 5](./screenshots/s4.png)   | ![Screenshot 6](./screenshots/s7.png)   |
| ![Screenshot 7](./screenshots/s5.png)   | ![Screenshot 8](./screenshots/s8.png)   | 
| ![Screenshot 9](./screenshots/s9.png)   | ![Screenshot 10](./screenshots/s10.png) | 
| ![Screenshot 11](./screenshots/s11.png) | ![Screenshot 12](./screenshots/s12.png) | 
| ![Screenshot 13](./screenshots/s13.png) | ![Screenshot 14](./screenshots/s14.png) | 
| ![Screenshot 15](./screenshots/s15.png) | ![Screenshot 16](./screenshots/s16.png) | 
| ![Screenshot 17](./screenshots/s17.png) | ![Screenshot 18](./screenshots/s18.png) | 

---

## Key Features

### Multi-Language & Hybrid Codebase Support
- **Supported Languages:** Rust (`.rs`), C/C++ (`.c`, `.h`, `.cpp`, `.cc`, `.hpp`), JavaScript/TypeScript (`.js`, `.jsx`, `.ts`, `.tsx`), Python (`.py`), Go (`.go`), Java (`.java`), and C# (`.cs`).
- **Hybrid Projects & Rust ↔ C/C++ FFI Bindings:** Automatically links Rust `extern "C"` declarations and `build.rs` C/C++ source/header references directly to matching C/C++ files with dashed **FFI** edges, and displays project language-mix badges in the Project Explorer.
- **Manifest Discovery:** Automatically reads `Cargo.toml`, `package.json`, `go.mod`, `pyproject.toml`, and `CMakeLists.txt` (native Cargo run commands are enabled specifically for Rust/Cargo workspaces).

### 21 Graph, Spatial, Matrix & Analytics Views
Switch instantly via the docked vertical **Graph Tool Rail**:
- **Graph & Flow Views:**
  - **Architecture:** Full file/module node-and-edge canvas with entry-point badges, connection ports, minimap, Hierarchical / Layered Crates / Force-Directed layouts, Blast-Radius focus mode, Git Diff Heatmap, and Rust Code Audit overlays (`unsafe` spotlight, complexity, Tarjan cycles, unused/orphan detection).
  - **Incremental 1-Layer Exploration:** Right-click any node, crate, or explorer file and select **Go 1 Layer Deep** to isolate it with only its direct callers/callees, then expand `+1 Layer`, **Step Back**, or **Exit Incremental**—ideal for navigating mega-repos without visual overload.
  - **Containers (C4 Semantic Zoom):** Collapsible workspace crate boxes with inter-crate dependency arrows and one-click `1 Layer →` drill-down.
  - **Call Story / Swimlanes / Data Model / Mod Tree / Radial / Traits:** Execution walkthroughs, architectural swimlanes, public struct/enum/trait schemas, `mod` ownership trees, circular coupling rings, and `impl Trait` explorers.
  - **Sankey Flow / PR Diff Impact / Error Flow / Async & Concurrency:** Weighted import ribbons, Git-modified 1-hop PR review graphs, error propagation maps, and async/channel/worker topologies.
- **Non-Graph & Analytics Views:**
  - **Treemap, Sunburst & Flame/Icicle:** Zoomable proportional LOC visualizations across Workspace → Crate → Folder → File.
  - **Dep Matrix (DSM):** Interactive adjacency heatmap highlighting circular dependencies above the diagonal.
  - **Code City 2.5D:** Isometric 2.5D buildings sized by LOC & symbols, colored by crate, `unsafe`, or Git status.
  - **Hotspot Plot, Health Ledger, API Surface & Dossier Brief:** Churn-vs-complexity scatter quadrant, sortable engineering metrics table, live collapsible public API contract, and plain-English file briefs.

### Built-in Rust Code Viewer & Editor
- Multi-tab Rust syntax-highlighted editor (Dark & Light themes) with atomic `Ctrl+S` save, `rustfmt` formatting, and external-edit conflict detection.
- **`Ctrl + Scroll` Code Zoom** (`8pt`–`32pt`) with exact line-number gutter sync (both unwrapped and wrapped).
- **In-File Find & Replace** (`Ctrl+F` / `Ctrl+H`), **Go-to-Line** (`Ctrl+G`), **Read-Only / Edit** toggle, and **Revert** unsaved changes.
- **Clickable File Mini-Graph & Symbol Outline:** Click any caller/callee box to jump to that file; click any symbol to scroll cleanly to its exact line and highlight it in the editor.

### External IDE Integration ("Open With ▶")
- Left-click or right-click any file node or crate card to launch **Visual Studio Code**, **Visual Studio**, **RustRover**, **Zed**, **Cursor**, **Sublime Text**, **Neovim**, **Notepad++**, or any custom configured editor—directly at the clicked symbol's line number.

### Git Operations, Branch Switching, PR Checkout & History
- Click the top-bar **`⎇ <branch>`** pill or **Branches & PRs** to switch local/remote branches, create/delete branches, fetch/pull, stash/pop, stage & commit, and **fetch/checkout internal PRs, fork PRs, GitLab MRs, or external fork branches** via `#ID` or URL.
- Browse **All Repository Commits** or **Single-File History** with a visual branch timeline, revision scrubber slider, changed-file pills, and **Side-by-Side / Unified / Full File** diff views.
- Includes `Ctrl+Scroll` zoom, `Ctrl+F` search, `Ctrl+G` go-to-line, **Only Changes** hunk filter, inline Git Blame in the editor, and version restore.

### Crates Explorer & Live Cargo Diagnostics
- Full-width layered workspace vs. external crate dependency graph with directional arrows, feature-flag pills, and reverse-dependency (*Used By*) inspector.
- Left-click any crate for targeted **`cargo check -p`**, **`cargo clippy -p`**, **`cargo test -p`**, `Cargo.toml` editing, Git history, or direct `crates.io` / `docs.rs` links.

### Engineered for Large Codebases
- Parallel multi-core AST parsing with 16 MB worker stacks (or **Deep Analysis** mode with 32 MB stacks and full `syn` AST parsing up to 4 MB per file) and automatic linear-scanner fallback for huge generated `.rs` files.
- Zero per-frame graph cloning (`Arc<ProjectGraph>`), precomputed O(1) adjacency lists, cached sidebar & Treemap layouts, viewport-first culling, and configurable `tests/`/`examples/` filtering.

### Themes, JSON Theme Builder & Per-Sidebar Customization
- 6 built-in themes (**Dark**, **Light**, **Cyber Dark**, **Cyber Light**, **Space Dark**, **Space Light**) plus a full **Theme Builder** with live preview and **JSON Import / Export**.
- Buffered **Confirm / Cancel** Settings modal with independent **width, font size, and font family** controls for every sidebar (Project Explorer, Graph Tool Rail, Node Inspector), customizable UI scale (`0.75x`–`2.0x`), custom `.ttf`/`.otf` font overrides, and per-project saved layouts & camera bookmarks.
- Export any architecture view (including Incremental subgraphs) as **SVG**, **2× High-DPI PNG**, or **Mermaid `.md`** using the active theme.

---

## Quick Start

### Prerequisites
- Rust toolchain (`rustc` + `cargo`, edition 2024)
- `git` in `PATH` (for Git history, blame, and diff heatmap)
- Optional: `rustfmt` (for in-editor formatting)

### Build & Run
```bash
# Run optimized release build (recommended)
cargo run --release

# Run unit & self-hosting integration tests
cargo test

# Run strict clippy checks
cargo clippy --all-targets -- -D warnings
```

Drop any Rust project folder or `Cargo.toml` onto the window, or click **Browse Folder...** on the Welcome Hub.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl + 1..5` | Switch between **Graph**, **Code**, **Git History**, **Crates**, and **Symbols** |
| `Ctrl + K` | Open Fuzzy Command Palette (`Enter` focus on graph, `Shift+Enter` open code, `Ctrl+O` open in IDE) |
| `Ctrl + F` / `Ctrl + H` | Find / Replace in Code Editor or Git History |
| `Ctrl + G` | Go to Line in Code Editor or Git History |
| `Ctrl + Scroll` | Zoom Code Font Size (`8pt`–`32pt`) |
| `Ctrl + S` | Save active file atomically |
| `Ctrl + Shift + T` | Toggle Dark / Light theme |
| `Ctrl + =` / `Ctrl + -` / `Ctrl + 0` | Scale UI up / down / reset |
| `Ctrl + ,` | Open / Close Settings |
| `Esc` | Close active modal, search bar, or context menu |

---

## Project Structure

```text
rust-graph/
├── Cargo.toml
├── Plan.md                # Full engineering plan
├── mock-design/           # Dark & Light UI mockups + HTML gallery
└── src/
    ├── main.rs            # Native eframe entry point
    ├── app.rs             # Root application state, panels, workers & shortcuts
    ├── config/            # Persistent AppSettings & per-project WorkspaceState
    ├── theme/             # Dark/Light palettes, font management & egui visuals
    ├── parser/            # Parallel Cargo metadata & syn AST parser + fallback scanner
    ├── graph/             # ProjectGraph model, builder, layouts, analysis & fuzzy search
    ├── git/               # Repo/file history, diffs, blame & heatmap
    ├── ide/               # Cross-platform external IDE detection & launcher
    ├── cargo_diag/        # Background cargo check/clippy/test JSON diagnostics
    ├── watcher/           # Debounced file watcher for live refresh
    ├── export/            # SVG, 2x PNG & Mermaid diagram exporters
    └── ui/                # Shared primitives, canvas, 9 graph views, editor, git, crates & modals
```

---

## UI Mockups
Design references and layout explorations are available in [`mock-design/`](./mock-design/README.md) (open [`mock-design/index.html`](./mock-design/index.html) in a browser to preview).

---

## License
Copyright © 2026 **Bilal Amjad**. All rights reserved.

- **Personal Use:** Anyone may use and modify this project for personal, educational, or non-commercial purposes.
- **Commercial Use, Selling & Redistribution:** Selling, redistributing, or using this software commercially requires prior written permission and a commercial license from the author.

See [LICENSE](./LICENSE) for full terms.
