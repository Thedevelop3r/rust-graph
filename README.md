# `rust-graph`

A fast, pure-Rust desktop application built with [`egui`](https://github.com/emilk/egui) / `eframe` for visually exploring, navigating, editing, and auditing Rust codebases of any size.

Open any Cargo crate or multi-crate workspace to generate interactive architecture graphs, jump straight into external IDEs, edit Rust files with syntax highlighting, inspect Git commit timelines and diffs, and run Cargo diagnostics—all in one native binary.

---

## Key Features

### 9 Human-Readable Graph Visualization Modes
Switch instantly via the docked vertical **Graph Tool Rail**:
- **Architecture:** Full file/module node-and-edge canvas with entry-point badges, connection ports, minimap, Hierarchical / Layered Crates / Force-Directed layouts, Blast-Radius focus mode, Git Diff Heatmap, and Rust Code Audit overlays (`unsafe` spotlight, complexity, Tarjan circular dependency detection, unused/orphan detection).
- **Containers (C4 Semantic Zoom):** Collapsible workspace crate boxes with inter-crate dependency arrows—ideal for large multi-crate repositories.
- **Call Story:** Left-to-right execution walkthrough starting from `main.rs` (double-click any node to re-root).
- **Swimlanes:** Layered whiteboard view grouping files into *Entry Points*, *UI / Presentation*, *Core / Engine*, *Data / Parser / IO*, and *Utilities*.
- **Treemap:** Proportional area = Lines of Code, colorable by *Complexity*, *Unsafe*, *Git Diff*, or *Crate*.
- **Data Model:** Auto-generated cards for public Rust `struct`, `enum`, and `trait` definitions with `impl` annotations.
- **Mod Tree:** Clean horizontal `mod` ownership mind-map without `use` cross-link clutter.
- **Radial:** Circular coupling ring highlighting inter-crate / inter-module dependencies on hover.
- **Traits:** Trait ↔ Implementor explorer with dashed `impl` connections.

### Built-in Rust Code Viewer & Editor
- Multi-tab Rust syntax-highlighted editor (Dark & Light themes) with atomic `Ctrl+S` save, `rustfmt` formatting, and external-edit conflict detection.
- **`Ctrl + Scroll` Code Zoom** (`8pt`–`32pt`) with exact line-number gutter sync (both unwrapped and wrapped).
- **In-File Find & Replace** (`Ctrl+F` / `Ctrl+H`), **Go-to-Line** (`Ctrl+G`), **Read-Only / Edit** toggle, and **Revert** unsaved changes.
- **Clickable File Mini-Graph & Symbol Outline:** Click any caller/callee box to jump to that file; click any symbol to scroll cleanly to its exact line and highlight it in the editor.

### External IDE Integration ("Open With ▶")
- Left-click or right-click any file node or crate card to launch **Visual Studio Code**, **Visual Studio**, **RustRover**, **Zed**, **Cursor**, **Sublime Text**, **Neovim**, **Notepad++**, or any custom configured editor—directly at the clicked symbol's line number.

### Git Commit History & Time-Travel Diff
- Browse **All Repository Commits** or **Single-File History** with a visual branch timeline, revision scrubber slider, changed-file pills, and **Side-by-Side / Unified / Full File** diff views.
- Includes `Ctrl+Scroll` zoom, `Ctrl+F` search, `Ctrl+G` go-to-line, **Only Changes** hunk filter, inline Git Blame in the editor, and version restore.

### Crates Explorer & Live Cargo Diagnostics
- Full-width layered workspace vs. external crate dependency graph with directional arrows, feature-flag pills, and reverse-dependency (*Used By*) inspector.
- Left-click any crate for targeted **`cargo check -p`**, **`cargo clippy -p`**, **`cargo test -p`**, `Cargo.toml` editing, Git history, or direct `crates.io` / `docs.rs` links.

### Engineered for Large Codebases
- Parallel multi-core AST parsing with 16 MB worker stacks and automatic linear-scanner fallback for huge generated `.rs` files.
- Zero per-frame graph cloning (`Arc<ProjectGraph>`), precomputed O(1) adjacency lists, cached sidebar & Treemap layouts, viewport-first culling, and configurable `tests/`/`examples/` filtering.

### Appearance, Fonts & Scaling
- Synchronized **Dark** and **Light** themes with customizable UI scale (`0.75x`–`2.0x`), independent UI/code/graph font sizes, custom `.ttf`/`.otf` font overrides, corner radius, grid/edge styles, and per-project saved layouts & camera bookmarks.
- Export any architecture view as **SVG**, **2× High-DPI PNG**, or **Mermaid `.md`**.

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
