# `rust-graph` — Full Engineering & Implementation Plan

> **Goal:** Build a fast, pure-Rust, bug-proof desktop application using `egui` / `eframe` that turns any Rust crate or Cargo workspace into an interactive visual architecture graph, paired with a built-in syntax-highlighted code editor, one-click external IDE launching (**Open With**), per-file Git time-travel history & diffing, live Cargo diagnostics, and deep Rust code-audit overlays.
>
> **Visual Reference:** All 14 target screens (Dark & Light themes) live in [`mock-design/`](./mock-design/README.md) (browse interactively via [`mock-design/index.html`](./mock-design/index.html)).

---

## 1. Architecture & Core Principles

1. **100% Pure Rust, Native Performance:** Built on `eframe` + `egui` (GPU-accelerated immediate-mode UI) with zero webview/Electron overhead.
2. **Never Block the UI Thread:** All heavy work (AST parsing, `cargo_metadata`, Git history/blame, `cargo check`/`clippy`, layout relaxation, diagram export) runs on background worker threads communicating via `crossbeam-channel` with cancellation tokens when switching projects.
3. **Resilient to Incomplete / Broken Rust Code:** Developers use `rust-graph` *while* coding. If a `.rs` file has syntax errors and `syn::parse_file` fails, the parser records the parse error gracefully and falls back to a lightweight token/line scanner so the graph stays usable instead of crashing.
4. **Zero-Panic Policy:** No `.unwrap()` or `.expect()` in runtime UI, parser, Git, or file I/O paths. All failures surface cleanly as non-intrusive toast notifications or inline diagnostic badges.
5. **Self-Hosting Dogfood Test:** `rust-graph` must cleanly parse, graph, edit, diff, and audit its own codebase at every milestone.

---

## 2. Technology Stack (`Cargo.toml` Crates)

| Concern | Crate(s) | Purpose |
| :--- | :--- | :--- |
| **Desktop UI** | `eframe`, `egui`, `egui_extras` | Native windowing, immediate-mode panels, custom canvas painter, tables |
| **Rust AST & Cargo** | `syn` (`full`, `visit`, `extra-traits`), `proc-macro2` (`span-locations`), `cargo_metadata`, `toml`, `walkdir` | Parse crates, modules, `use` imports, structs, enums, traits, `impl` blocks, functions, variables, `unsafe` blocks, and exact line/column spans |
| **Graph Engine** | `petgraph` | Directed project graph, Tarjan SCC cycle detection, BFS/DFS call-chain & blast-radius traversal |
| **Git Engine & Diff** | `git2`, `similar` | Commit timeline, file content at any revision, branch/working-tree status, line blame, Myers/Patience side-by-side & unified diffs |
| **Syntax Highlighting** | `syntect` (or custom fast Rust lexer with `egui::text::LayoutJob`) | Crisp Dark/Light Rust syntax highlighting in editor and diff views |
| **Live File Watching** | `notify`, `notify-debouncer-mini` | Auto-refresh graph & external-edit detection on file save |
| **Native OS Dialogs & Config** | `rfd`, `directories`, `serde`, `serde_json` | Folder/file pickers, persistent settings & recent projects storage |
| **Concurrency & Errors** | `crossbeam-channel`, `thiserror`, `anyhow` | Lock-free background job messaging and structured error handling |
| **Fuzzy Search** | `nucleo-matcher` (or lightweight subsequence scorer) | Sub-millisecond `Ctrl+K` Command Palette fuzzy matching |
| **Export** | Pure Rust SVG/Mermaid emitter + `resvg` / `tiny-skia` (for 2x PNG) | Export diagrams to `.svg`, `.png`, and `.md` (Mermaid) |

---

## 3. Project Directory Structure

```text
rust-graph/
├── Cargo.toml
├── Pland.md
├── mock-design/                   # 14 Dark & Light UI mockups + HTML gallery
├── assets/
│   └── fonts/                     # Bundled Inter (UI) & JetBrains Mono (Code) TTFs
└── src/
    ├── main.rs                    # Entry point, eframe native options, font bootstrap
    ├── app.rs                     # Root AppState, top-level tabs, worker channels, toasts
    ├── config/
    │   ├── mod.rs
    │   ├── settings.rs            # Persistent AppSettings (theme, fonts, scales, IDEs, editor)
    │   └── workspace_state.rs     # Per-project saved camera, pinned nodes, bookmarks
    ├── theme/
    │   ├── mod.rs
    │   ├── palette.rs             # Exact Dark & Light color tokens + semantic node colors
    │   ├── fonts.rs               # Bundled font loading, UI/code/graph font families & sizes
    │   └── style.rs               # Applies egui::Visuals, rounding, spacing, global UI scale
    ├── parser/
    │   ├── mod.rs
    │   ├── workspace.rs           # Cargo.toml / cargo_metadata workspace & crate discovery
    │   ├── rust_ast.rs            # syn AST visitor: mods, uses, fns, structs, traits, impls, vars, unsafe
    │   ├── metrics.rs             # LOC, cyclomatic complexity, fan-in/fan-out, dead-code heuristics
    │   └── fallback.rs            # Syntax-error resilient line scanner when syn fails
    ├── graph/
    │   ├── mod.rs
    │   ├── model.rs               # ProjectGraph, Node, Edge, NodeKind, EdgeKind, SymbolSpan
    │   ├── builder.rs             # Resolves crates -> files -> modules -> symbols -> call/impl edges
    │   ├── layout.rs              # Hierarchical, Layered Crate, & Force-Directed layout algorithms
    │   ├── analysis.rs            # Blast-radius (N-hop BFS), cycle detection (Tarjan), orphan detection
    │   └── search.rs              # Fuzzy index for Ctrl+K Command Palette
    ├── git/
    │   ├── mod.rs
    │   ├── repo.rs                # Branch info, working tree & branch diff status (for Heatmap)
    │   ├── history.rs             # Per-file commit log, blob retrieval at any OID, restore version
    │   ├── blame.rs               # Per-line Git blame cache for built-in editor
    │   └── diff.rs                # Side-by-side & unified diff computation via `similar`
    ├── ide/
    │   ├── mod.rs
    │   ├── detect.rs              # Auto-detect installed IDEs (Windows Registry/PATH/AppData + macOS/Linux)
    │   └── launcher.rs            # Spawn IDE with file + exact line number (`code -g file:line`, etc.)
    ├── cargo_diag/
    │   ├── mod.rs
    │   └── runner.rs              # Background `cargo check/clippy/test --message-format=json` parser
    ├── watcher/
    │   └── mod.rs                 # Debounced file watcher (`notify`) emitting incremental refresh events
    ├── export/
    │   ├── mod.rs
    │   ├── svg.rs                 # Crisp themed SVG vector exporter
    │   ├── png.rs                 # 2x High-DPI PNG rasterizer
    │   └── mermaid.rs             # GitHub-ready Mermaid flowchart exporter
    └── ui/
        ├── mod.rs
        ├── top_bar.rs             # Brand, project switcher, view tabs, search trigger, theme toggle
        ├── sidebar.rs             # Project file tree, crate filter, trait hierarchy
        ├── welcome_hub.rs         # Drag-and-drop Cargo.toml/folder, recent projects, quick prefs
        ├── graph_canvas.rs        # Infinite dot-grid canvas, pan/zoom, bezier edges, minimap, culling
        ├── context_menu.rs        # Left/right-click menu with "Open With -> IDEs" as #1 option
        ├── inspector.rs           # Right panel: Node details, Blast Radius, Audit Summary, Git Diff Summary
        ├── code_editor.rs         # Multi-tab syntax-highlighted editor, line numbers, blame, Save, rustfmt, split mini-graph
        ├── git_history_view.rs    # Commit timeline, branch dots, revision scrubber, Side-by-Side/Unified/Full diff
        ├── crates_view.rs         # Layered Cargo workspace & external crate dependency graph
        ├── command_palette.rs     # Centered Ctrl+K fuzzy search modal with filter chips
        ├── diagnostics_drawer.rs  # Collapsible Cargo check/clippy/test output & clickable file:line list
        ├── export_modal.rs        # Format picker (SVG/PNG/Mermaid), options, live preview
        └── settings_modal.rs      # Full Settings dialog (Appearance, Fonts, Sizes/Scales, Graph, Editor, IDEs, Git)
```

---

## 4. Settings, Fonts, Styles, Sizes & Scales Specification

All user preferences are stored in a versioned `AppSettings` struct serialized to JSON in the OS config directory (`directories::ProjectDirs::from("dev", "rust-graph", "rust-graph")`), with instant live preview and a **"Reset to Defaults"** button per section.

### 4.1 Appearance & Theme Engine
- **Theme Mode:** `Dark` (default) | `Light` | `Follow System`
- **Dark Palette Tokens:**
  - Canvas: `#0E1117` (dot grid `#1F2633`)
  - Panel/Card Surface: `#161B22` | Elevated/Menu: `#1E242E` | Border: `#28303D`
  - Primary Accent (Entry/Active): `#F74C00` (Rust Orange)
  - Semantic Badges: `ENTRY #F74C00`, `CRATE/MOD #38BDF8`, `FN #34D399`, `STRUCT/TRAIT/VAR #A78BFA`, `ERROR/UNSAFE #EF4444`, `WARN/MODIFIED #F59E0B`
- **Light Palette Tokens:**
  - Canvas: `#F6F8FA` (dot grid `#DCE2EA`)
  - Panel/Card Surface: `#FFFFFF` | Elevated/Menu: `#F1F5F9` | Border: `#D8DEE6`
  - Primary Text: `#0F172A` | Secondary: `#475569`
  - Primary Accent: `#EA580C` (Rust Terracotta)
  - Semantic Badges: `ENTRY #EA580C`, `CRATE/MOD #2563EB`, `FN #0D9488`, `STRUCT/TRAIT/VAR #7C3AED`
- **Custom Style Controls:**
  - Card Corner Radius (`4px` – `14px`, default `10px`)
  - Canvas Background Style (`Dot Grid` | `Line Grid` | `Solid`)
  - Edge Style (`Smooth Bezier` | `Orthogonal` | `Straight`) & Edge Thickness (`1.0px` – `3.5px`)
  - Glow / Shadow Effects Toggle & Reduced Motion Toggle

### 4.2 Embedded Fonts & Typography Controls
- **Bundled Fonts (compiled into binary via `include_bytes!` so UI looks identical on every machine):**
  - Proportional UI Font: `Inter` (Regular, Medium, SemiBold, Bold)
  - Monospace Code Font: `JetBrains Mono` (Regular, Medium, Bold)
  - Optional Custom Font Override: User can point to any local `.ttf`/`.otf` font file.
- **Independent Font Size Controls:**
  - `ui_font_size`: `11.0` – `20.0 px` (default `13.5`)
  - `code_font_size`: `10.0` – `24.0 px` (default `13.5`)
  - `graph_node_title_size`: `11.0` – `20.0 px` (default `14.0`)
  - `graph_node_body_size`: `9.5` – `16.0 px` (default `11.5`)
  - `code_line_height`: `1.15x` – `1.8x` (default `1.4`)

### 4.3 Scaling & Density Controls
- **Global UI Scale (`pixels_per_point` multiplier):** `0.75x` to `2.0x` (with `Ctrl +` / `Ctrl -` / `Ctrl 0` shortcuts)
- **Node Card Density Preset:** `Compact` (220px wide) | `Comfortable` (270px wide, default) | `Expanded` (330px wide, shows function signatures)
- **Graph Zoom Limits:** `0.15x` min to `3.0x` max, configurable mouse-wheel zoom sensitivity
- **Sidebar / Inspector Widths:** Resizable splitters remembered across sessions

### 4.4 Editor, IDE & Watcher Preferences
- **Editor:** Tab size (`2` or `4`), insert spaces, word wrap toggle, show line numbers, show inline Git blame, format with `rustfmt` on save, auto-save delay (optional).
- **External IDEs:** Auto-detected list + user-editable custom IDE entries (`name`, `executable_path`, `args_template` e.g. `["-g", "{file}:{line}"]`, `is_default`).
- **Graph & Watcher:** Auto-reload graph on file save (`ON`), debounce interval (`300ms`), show private (`pub(crate)` / private) items (`ON`), default layout algorithm, max blast-radius hops (`1`–`4`).

---

## 5. Complete Feature Specification (All 14 Screens)

### 5.1 Welcome & Project Hub (`mock-design/08`)
- Drag-and-drop a Rust workspace folder or `Cargo.toml` directly onto the window, or click **Browse Folder...** (`rfd`).
- Recent Projects list showing path, crate count, `.rs` file count, active Git branch badge, and quick remove/pin actions.
- Quick Preferences card right on the hub (Dark/Light toggle, Default External IDE dropdown, Auto-reload / Private symbols / Git indexing toggles).

### 5.2 Rust Codebase Parser & Full Architecture Graph (`mock-design/01`, `02`)
- **Entry Point Detection:** Automatically highlights `src/main.rs`, `src/lib.rs`, `src/bin/*.rs`, and `build.rs` with prominent `ENTRY` badges.
- **Full Structural Extraction (`syn`):**
  - Workspace crates & Cargo dependencies
  - File/module tree (`mod foo;`, inline `mod bar {}`)
  - Imports & cross-file edges (`use crate::...`, `super::...`, external crate calls)
  - Functions (`fn`), Methods (`impl`), Structs, Enums, Traits, Type Aliases, Constants (`const`), Statics (`static`), and top-level/key variables
  - Function call-site heuristic edges for call-chain tracing
- **Interactive Infinite Canvas:**
  - Smooth pan (middle-drag or space+drag or background drag) and zoom-to-cursor (scroll wheel)
  - Drag individual nodes to rearrange manually; pin/unpin node positions
  - Layout modes: **Hierarchical Entry-to-Leaf**, **Layered by Crate**, and **Force-Directed**
  - Floating bottom-right **Minimap** (click/drag to pan) + Zoom controls (`-`, `100%`, `+`, `Fit All`)
  - Right-hand **Node Inspector** showing file path, module, incoming/outgoing connections, symbols list, LOC/complexity stats, and quick actions (`Open With...`, `View Code`, `Git History`, `Focus Blast Radius`).

### 5.3 Left-Click / Context Menu & "Open With" External IDEs (`mock-design/03`)
- Clicking a file node (or right-clicking in Project Explorer / Graph) opens a crisp floating menu where **`Open With ▶`** is the **very first option**.
- **Auto-Detection (Windows-first + cross-platform):**
  - Detects installed **Visual Studio Code** (`code` / `%LOCALAPPDATA%\Programs\Microsoft VS Code`), **Visual Studio** (`vswhere.exe` -> `devenv.exe`), **RustRover** (`rustrover64.exe` / JetBrains Toolbox), **Zed**, **Neovim / Windows Terminal**, **Sublime Text**, and **Notepad++**.
  - Supports **Jump-to-Line** when clicking a specific function/struct/variable (`code -g file:line`, `rustrover --line line file`, `devenv /Edit file`, etc.).
  - Includes *"Choose another app..."* to add any custom editor.
- Remaining menu actions: *Open in Built-in Editor*, *Focus Blast Radius*, *View Git History*, *Copy Relative/Full Path*, *Reveal in File Explorer*.

### 5.4 Built-in Code Viewer & Editor + Split Live Mini-Graph (`mock-design/04`, `05`)
- Multi-file tab bar with unsaved indicator dot (`builder.rs •`) and close confirmation if dirty.
- Clean monospace editor with line numbers, Rust syntax highlighting (Dark & Light palettes), bracket awareness, breadcrumb bar (`project > src > graph > builder.rs`), and status bar (`UTF-8 | Rust | Ln X, Col Y | Saved / Unsaved`).
- **Save (`Ctrl+S`):** Atomic write (write temp file -> rename) with external-change conflict detection so edits made in VS Code / Visual Studio aren't accidentally clobbered.
- **Format (`rustfmt`):** Runs `rustfmt` on the active file and reloads cleanly without losing cursor position.
- **Collapsible Split Live Mini-Graph & Symbol Outline:** Right pane renders a focused graph of just the active file's functions/structs/variables and direct neighbors, plus a clickable symbol jump list.

### 5.5 Git Commit History & File Time-Travel Diff (`mock-design/06`)
- Per-file commit timeline with visual branch graph dots, short commit hashes, messages, authors, and relative timestamps.
- **Revision Scrubber Slider** ("Revision 12 of 12 — `a4f92c1`") to smoothly scrub through a file's entire history.
- View modes: **Side-by-Side Diff**, **Unified Diff**, and **Full File at Commit** — all syntax-highlighted with crisp green additions and crimson deletions.
- Actions: **Restore Version** (with confirmation dialog), **Copy Commit Hash**, and **Open in External IDE**.

### 5.6 Crate & Cargo Dependency Explorer (`mock-design/07`)
- Dedicated `Crates` tab showing layered workspace crates on top flowing down to direct and dev external dependencies (`eframe`, `egui`, `syn`, `git2`, `petgraph`, etc.).
- Filter checkboxes (`Workspace Crates`, `Direct Dependencies`, `Dev Dependencies`, `Build Dependencies`), version pills, feature flag tags, license info, and a right-hand **Reverse Dependencies ("Used By")** inspector.

### 5.7 Call-Chain & Blast-Radius Tracing (`mock-design/09`)
- Select any file or function and toggle **Focus Mode (1 / 2 / 3 Hops)**.
- Upstream callers glow **cyan**, downstream callees glow **emerald**, focused node glows **Rust orange**, and unrelated nodes dim softly.
- Right panel lists exact Callers, Callees, and Affected Files count.

### 5.8 Git Diff Heatmap & Branch Architecture Diff (`mock-design/10`)
- Toggle **Git Heatmap** on the main graph (Working Tree vs. `HEAD`, or Current Branch vs. `main`).
- Nodes tint by Git status: **Green** (`Added`), **Amber** (`Modified`), **Red Dashed** (`Removed`), with `+add -del` line badges.
- Right inspector summarizes changed files and highlights **Impacted Downstream Modules**.

### 5.9 Rust Code Audit Overlay (`mock-design/11`)
- Toggleable overlay pills on the canvas:
  - **`unsafe` Spotlight:** Highlights files/functions containing `unsafe` blocks/functions with crimson warning badges (`⚠ N unsafe`).
  - **LOC / Complexity Heatmap:** Colors node borders/bars by lines of code and cyclomatic complexity.
  - **Cycle Detector:** Uses Tarjan's SCC (`petgraph::algo::tarjan_scc`) to highlight circular module dependencies with red dashed arrows.
  - **Unused / Orphan Detector:** Softly dims unreachable modules/files with an `Unused` badge.

### 5.10 Fuzzy Command Palette (`Ctrl+K`) (`mock-design/12`)
- Global shortcut `Ctrl+K` opens a centered modal with category filter chips (`All`, `Files`, `Functions`, `Structs`, `Crates`, `Traits`).
- Keyboard-first: `↑`/`↓` navigate, `Enter` smoothly flies the graph camera to the node, `Shift+Enter` opens in Built-in Code Editor, `Ctrl+O` opens at exact line in Default External IDE, `Esc` closes.

### 5.11 Live `cargo check` / Clippy Badges & Inline Git Blame (`mock-design/13`)
- Toolbar buttons (`▶ cargo check`, `clippy`, `test`) run Cargo in the background with `--message-format=json`.
- Compiler errors & warnings appear live as red/amber badges directly on affected graph nodes, inline diagnostic callout boxes inside the Code Editor, and in a collapsible bottom **Cargo Diagnostics Drawer** with clickable `file:line` jumps.
- Toggleable **Inline Git Blame** annotations next to code lines (`Author • time • commit summary`).

### 5.12 Trait ↔ Impl Explorer & Architecture Diagram Export (`mock-design/14`)
- Dedicated **Traits View** mode displaying `trait` nodes connected via violet dashed `impl` edges to all implementing structs/enums, showing method implementation coverage.
- **Export Modal** supporting:
  - **SVG Vector** (infinitely scalable, preserves current Dark or Light theme)
  - **PNG Image (2x High-DPI)**
  - **Mermaid `.md`** (ready to paste into GitHub READMEs and PRs)
  - Options: *Use Current Theme*, *Export Focused Subgraph Only*, *Include Legend & Minimap*.

---

## 6. Bug-Proofing, Performance & Edge-Case Hardening

| Risk / Edge Case | Engineering Safeguard |
| :--- | :--- |
| **Huge Rust workspaces (500+ files, 10k+ symbols)** | Viewport frustum culling (only paint visible nodes/edges), Level-of-Detail rendering (collapse function lists when zoom `< 0.45x`), spatial hash/grid hit-testing, lazy symbol expansion |
| **UI freeze during parse / Git / Cargo** | Dedicated background worker pool + `crossbeam-channel` + `Arc<AtomicBool>` cancellation token whenever a new project or refresh starts |
| **Syntax errors in `.rs` file being edited** | Catch `syn::Error`, attach error diagnostic to the file node, and run fallback regex/line parser so the node stays visible and editable |
| **File saved externally while open in built-in editor** | Track file mtime + content hash; if unchanged in editor -> auto-reload silently; if dirty -> show clear banner (*Reload from Disk* vs. *Keep My Changes*) |
| **Corrupt or non-Git project folders** | Gracefully disable Git History / Blame / Heatmap tabs with a clear "Not a Git repository" empty state rather than failing |
| **Missing external IDEs or weird Windows paths** | Check existence of detected binaries before showing them; quote all path arguments safely via `std::process::Command::arg()` (never shell-interpolated!) |
| **Corrupt `settings.json` on disk** | Deserialize with `#[serde(default)]` on every field; on parse failure, back up broken file to `settings.json.bak` and cleanly load defaults |
| **Data loss on unsaved code edits** | Atomic temp-file write on Save; warn before closing dirty tabs or restoring an older Git revision |
| **HiDPI / Multi-monitor scaling glitches** | Respect OS `pixels_per_point` cleanly multiplied by user UI scale factor; clamp all window/panel sizes to viewport bounds |

---

## 7. Phased Implementation Roadmap & Verification Plan

### Milestone 1 — Foundation, Settings, Fonts & Theme Engine
- Configure `Cargo.toml` dependencies and clean module skeleton.
- Bundle Inter + JetBrains Mono fonts and build `theme/` (exact Dark & Light tokens, semantic colors, global UI scale, font sizes, density presets).
- Implement persistent `AppSettings` (`settings.json`) + full **Settings Modal** (`Appearance`, `Typography`, `Scaling`, `Graph`, `Editor`, `External IDEs`).
- Build Top Toolbar, Welcome / Project Hub (`mock-design/08`), drag-and-drop folder/`Cargo.toml` picker, and Recent Projects list.
- **Verify:** App launches cleanly, Dark/Light themes and font/scale sliders update live, settings persist across restarts.

### Milestone 2 — Rust Workspace Parser, Graph Model & Infinite Canvas
- Implement `parser/` (`cargo_metadata` + `syn` AST visitor + syntax-error fallback + LOC/complexity/`unsafe` metrics).
- Implement `graph/` (`ProjectGraph`, entry-point detection, crate/module/function/struct/variable edges, Hierarchical & Force-Directed layouts).
- Build `ui/graph_canvas.rs` (dot-grid canvas, smooth pan/zoom-to-cursor, bezier arrows, node cards, drag nodes, minimap, zoom controls, viewport culling) + Left Project Explorer + Right Node Inspector (`mock-design/01`, `02`).
- **Verify:** Open `rust-graph` itself and a multi-crate workspace; verify entry point, crates, files, functions, and edges render smoothly at 60fps; unit tests pass for parser & fallback.

### Milestone 3 — External IDE Auto-Detection & "Open With" Context Menu
- Implement `ide/detect.rs` (VS Code, Visual Studio via `vswhere`, RustRover, Zed, Neovim, custom) and `ide/launcher.rs` (jump-to-line support).
- Build `ui/context_menu.rs` with **Open With ▶** as the first item on node click / file tree click (`mock-design/03`).
- **Verify:** Clicking any file or function node launches the chosen installed IDE at the exact line; unit tests verify argument formatting and safe path escaping.

### Milestone 4 — Built-in Code Editor, Save, `rustfmt` & Live File Watcher
- Implement `ui/code_editor.rs` with multi-file tabs, Rust syntax highlighting (Dark & Light), line numbers, unsaved dot, atomic Save (`Ctrl+S`), `rustfmt`, and collapsible right-hand live file mini-graph & symbol outline (`mock-design/04`, `05`).
- Implement `watcher/` (`notify` debounced watcher) for real-time graph updates and external-edit conflict handling.
- **Verify:** Edit and save a `.rs` file inside `rust-graph`, confirm disk persistence and live graph refresh; edit externally and confirm conflict/auto-reload handling.

### Milestone 5 — Git Commit History, Time-Travel Diff, Blame & Diff Heatmap
- Implement `git/` (`git2` repo/history/blame + `similar` side-by-side & unified diffs).
- Build `ui/git_history_view.rs` with commit timeline, revision scrubber slider, Side-by-Side / Unified / Full File modes, and Restore Version (`mock-design/06`).
- Add Inline Git Blame in the code editor and **Git Diff Heatmap** overlay on the graph (`mock-design/10`).
- **Verify:** Scrub through `rust-graph`'s own Git commits, verify side-by-side diff accuracy, test non-Git folder fallback cleanly.

### Milestone 6 — Crates Explorer, Blast Radius, Code Audit, `Ctrl+K` & Cargo Diagnostics
- Build `ui/crates_view.rs` (`mock-design/07`).
- Implement `graph/analysis.rs` + overlays for **Call-Chain / Blast Radius** (`mock-design/09`) and **Code Audit (`unsafe`, Complexity, Tarjan Cycles, Unused)** (`mock-design/11`).
- Implement `ui/command_palette.rs` (`Ctrl+K` fuzzy search + camera fly-to) (`mock-design/12`).
- Implement `cargo_diag/runner.rs` + `ui/diagnostics_drawer.rs` + node error/warning badges (`mock-design/13`).
- **Verify:** Introduce a deliberate compile error, cycle, and `unsafe` block in a test fixture workspace and confirm every badge, overlay, and `Ctrl+K` jump works accurately.

### Milestone 7 — Trait ↔ Impl View, Diagram Export & Final Hardening
- Build Trait ↔ Impl canvas view and `export/` (`svg.rs`, `png.rs`, `mermaid.rs`) + `ui/export_modal.rs` (`mock-design/14`).
- Run full test suite (`cargo test`), `cargo clippy --all-targets`, memory/FPS stress test on a large Rust workspace, and verify zero panics across edge cases.

---

## 8. Test Suite Checklist
- [ ] `parser::tests`: single crate, multi-crate workspace, `mod` resolution, `unsafe` counting, syntax-error fallback recovery.
- [ ] `graph::tests`: Tarjan cycle detection, N-hop blast-radius BFS, orphan module detection, layout determinism.
- [ ] `git::tests`: commit history ordering, blob extraction, side-by-side diff alignment, non-git repo graceful handling.
- [ ] `ide::tests`: command argument construction for VS Code / Visual Studio / RustRover / Zed / custom templates.
- [ ] `config::tests`: `AppSettings` round-trip serialization, missing-field defaults, corrupt-file recovery.
- [ ] `export::tests`: valid SVG XML output, valid Mermaid flowchart syntax, non-empty PNG bytes.
