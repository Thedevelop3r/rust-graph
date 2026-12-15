use std::collections::HashSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use egui::Color32;

use crate::graph::{EdgeKind, NodeKind, ProjectGraph};
use crate::theme::ThemePalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Svg,
    Png,
    Mermaid,
}

impl ExportFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::Svg => "SVG Vector",
            Self::Png => "PNG Image (2x)",
            Self::Mermaid => "Mermaid .md",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Mermaid => "md",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportOptions {
    pub format: ExportFormat,
    pub use_dark_theme: bool,
    pub focused_only: bool,
    pub include_legend: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            format: ExportFormat::Svg,
            use_dark_theme: true,
            focused_only: false,
            include_legend: true,
        }
    }
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[allow(dead_code)]
pub fn generate_svg(
    graph: &ProjectGraph,
    options: &ExportOptions,
    focus_ids: Option<&HashSet<usize>>,
) -> String {
    generate_svg_with_palette(graph, options, focus_ids, None)
}

pub fn generate_svg_with_palette(
    graph: &ProjectGraph,
    options: &ExportOptions,
    focus_ids: Option<&HashSet<usize>>,
    active_palette: Option<&ThemePalette>,
) -> String {
    let palette = if let Some(p) = active_palette
        && p.is_dark == options.use_dark_theme
    {
        *p
    } else if options.use_dark_theme {
        ThemePalette::dark()
    } else {
        ThemePalette::light()
    };

    let visible_nodes: Vec<_> = graph
        .nodes
        .iter()
        .filter(|n| {
            if options.focused_only {
                focus_ids.map(|s| s.contains(&n.id)).unwrap_or(true)
            } else {
                true
            }
        })
        .collect();

    if visible_nodes.is_empty() {
        return format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"800\" height=\"400\"><rect width=\"100%\" height=\"100%\" fill=\"{}\"/></svg>",
            hex(palette.canvas_bg)
        );
    }

    let card_w = 260.0f32;
    let card_h = 110.0f32;
    let pad = 80.0f32;

    let min_x = visible_nodes
        .iter()
        .map(|n| n.pos.x)
        .fold(f32::INFINITY, f32::min)
        - pad;
    let min_y = visible_nodes
        .iter()
        .map(|n| n.pos.y)
        .fold(f32::INFINITY, f32::min)
        - pad;
    let max_x = visible_nodes
        .iter()
        .map(|n| n.pos.x + card_w)
        .fold(f32::NEG_INFINITY, f32::max)
        + pad;
    let max_y = visible_nodes
        .iter()
        .map(|n| n.pos.y + card_h)
        .fold(f32::NEG_INFINITY, f32::max)
        + pad;

    let width = (max_x - min_x).max(800.0);
    let height = (max_y - min_y).max(500.0);

    let visible_set: HashSet<usize> = visible_nodes.iter().map(|n| n.id).collect();
    let mut svg = String::new();
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width:.0} {height:.0}\" width=\"{width:.0}\" height=\"{height:.0}\">"
    );
    let _ = writeln!(
        svg,
        "  <rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
        hex(palette.canvas_bg)
    );

    // Edges
    for edge in &graph.edges {
        if !visible_set.contains(&edge.from) || !visible_set.contains(&edge.to) {
            continue;
        }
        let Some(from_n) = graph.node_by_id(edge.from) else {
            continue;
        };
        let Some(to_n) = graph.node_by_id(edge.to) else {
            continue;
        };
        let x1 = from_n.pos.x - min_x + card_w;
        let y1 = from_n.pos.y - min_y + card_h * 0.5;
        let x2 = to_n.pos.x - min_x;
        let y2 = to_n.pos.y - min_y + card_h * 0.5;
        let cx = (x1 + x2) * 0.5;
        let edge_col = match edge.kind {
            EdgeKind::ModuleDecl => palette.accent,
            EdgeKind::Import => palette.crate_color,
            EdgeKind::Call => palette.fn_color,
            EdgeKind::TraitImpl => palette.trait_color,
            EdgeKind::FfiBinding => palette.var_color,
            EdgeKind::Symlink => palette.symlink_color,
            EdgeKind::PrDiff => palette.pr_changed,
        };
        let dash_attr = if matches!(
            edge.kind,
            EdgeKind::TraitImpl | EdgeKind::FfiBinding | EdgeKind::Symlink
        ) {
            " stroke-dasharray=\"6,4\""
        } else {
            ""
        };
        let _ = writeln!(
            svg,
            "  <path d=\"M {x1:.1} {y1:.1} C {cx:.1} {y1:.1}, {cx:.1} {y2:.1}, {x2:.1} {y2:.1}\" fill=\"none\" stroke=\"{}\" stroke-width=\"2\"{dash_attr} opacity=\"0.82\"/>",
            hex(edge_col)
        );
    }

    // Nodes
    for node in &visible_nodes {
        let x = node.pos.x - min_x;
        let y = node.pos.y - min_y;
        let accent = if node.symlink_target.is_some() {
            palette.symlink_color
        } else {
            match node.kind {
                NodeKind::Entry => palette.entry_color,
                NodeKind::Crate => palette.crate_color,
                NodeKind::Module => palette.module_color,
                NodeKind::File => palette.border_strong,
            }
        };
        let _ = writeln!(
            svg,
            "  <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{card_w}\" height=\"{card_h}\" rx=\"10\" fill=\"{}\" stroke=\"{}\" stroke-width=\"1.6\"/>",
            hex(palette.card_bg),
            hex(accent)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"{}\" font-family=\"sans-serif\" font-size=\"13\" font-weight=\"bold\">{}</text>",
            x + 14.0,
            y + 28.0,
            hex(palette.text_primary),
            escape_xml(&node.title)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"{}\" font-family=\"monospace\" font-size=\"11\">{}</text>",
            x + 14.0,
            y + 50.0,
            hex(palette.text_secondary),
            escape_xml(&node.module_path)
        );
        let _ = writeln!(
            svg,
            "  <text x=\"{:.1}\" y=\"{:.1}\" fill=\"{}\" font-family=\"monospace\" font-size=\"11\">{} LOC • {} symbols</text>",
            x + 14.0,
            y + 74.0,
            hex(palette.text_muted),
            node.loc,
            node.symbols.len()
        );
    }

    if options.include_legend {
        let _ = writeln!(
            svg,
            "  <text x=\"24\" y=\"{:.1}\" fill=\"{}\" font-family=\"sans-serif\" font-size=\"12\">rust-graph • {} ({} nodes, {} edges)</text>",
            height - 20.0,
            hex(palette.text_muted),
            escape_xml(&graph.name),
            visible_nodes.len(),
            graph.edges.len()
        );
    }

    svg.push_str("</svg>\n");
    svg
}

pub fn generate_mermaid(
    graph: &ProjectGraph,
    focus_ids: Option<&HashSet<usize>>,
    focused_only: bool,
) -> String {
    let mut out = String::from("```mermaid\nflowchart LR\n");
    let visible_set: HashSet<usize> = graph
        .nodes
        .iter()
        .filter(|n| {
            if focused_only {
                focus_ids.map(|s| s.contains(&n.id)).unwrap_or(true)
            } else {
                true
            }
        })
        .map(|n| n.id)
        .collect();

    for node in &graph.nodes {
        if !visible_set.contains(&node.id) {
            continue;
        }
        let label = node.rel_path.replace('"', "'");
        let _ = writeln!(out, "    n{}[\"{} ({})\"]", node.id, label, node.kind.badge());
    }

    for edge in &graph.edges {
        if visible_set.contains(&edge.from) && visible_set.contains(&edge.to) {
            let _ = writeln!(
                out,
                "    n{} -->|{}| n{}",
                edge.from,
                edge.kind.label(),
                edge.to
            );
        }
    }
    out.push_str("```\n");
    out
}

#[allow(dead_code)]
pub fn export_diagram_to_file(
    graph: &ProjectGraph,
    options: &ExportOptions,
    focus_ids: Option<&HashSet<usize>>,
    dest: &Path,
) -> Result<()> {
    export_diagram_to_file_with_palette(graph, options, focus_ids, None, dest)
}

pub fn export_diagram_to_file_with_palette(
    graph: &ProjectGraph,
    options: &ExportOptions,
    focus_ids: Option<&HashSet<usize>>,
    active_palette: Option<&ThemePalette>,
    dest: &Path,
) -> Result<()> {
    match options.format {
        ExportFormat::Svg => {
            let svg = generate_svg_with_palette(graph, options, focus_ids, active_palette);
            fs::write(dest, svg).with_context(|| format!("Failed to write SVG to {:?}", dest))?;
        }
        ExportFormat::Mermaid => {
            let md = generate_mermaid(graph, focus_ids, options.focused_only);
            fs::write(dest, md)
                .with_context(|| format!("Failed to write Mermaid to {:?}", dest))?;
        }
        ExportFormat::Png => {
            let svg_str = generate_svg_with_palette(graph, options, focus_ids, active_palette);
            let mut opt = resvg::usvg::Options::default();
            opt.fontdb_mut().load_system_fonts();
            let tree = resvg::usvg::Tree::from_str(&svg_str, &opt)
                .context("Failed to parse generated SVG for PNG export")?;
            let size = tree.size().to_int_size();
            let scale = 2.0f32;
            let w = ((size.width() as f32) * scale).clamp(64.0, 8192.0) as u32;
            let h = ((size.height() as f32) * scale).clamp(64.0, 8192.0) as u32;
            let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)
                .context("Failed to allocate PNG pixmap")?;
            let transform = resvg::tiny_skia::Transform::from_scale(
                w as f32 / size.width() as f32,
                h as f32 / size.height() as f32,
            );
            resvg::render(&tree, transform, &mut pixmap.as_mut());
            pixmap
                .save_png(dest)
                .with_context(|| format!("Failed to save PNG to {:?}", dest))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use egui::Pos2;

    use super::*;
    use crate::graph::EdgeKind;
    use crate::graph::model::{GraphEdge, GraphNode};

    #[test]
    fn generates_valid_svg_and_mermaid() {
        let graph = ProjectGraph {
            root: PathBuf::from("."),
            name: "demo".into(),
            has_rust_cargo: true,
            nodes: vec![
                GraphNode {
                    id: 0,
                    title: "src/main.rs".into(),
                    subtitle: "demo".into(),
                    kind: NodeKind::Entry,
                    language: crate::parser::SourceLanguage::Rust,
                    crate_name: "demo".into(),
                    module_path: "crate".into(),
                    file_path: PathBuf::from("src/main.rs"),
                    rel_path: "src/main.rs".into(),
                    loc: 20,
                    complexity: 2,
                    unsafe_count: 0,
                    symbols: Vec::new(),
                    parse_error: None,
                    symlink_target: None,
                    pos: Pos2::new(0.0, 0.0),
                    pinned: false,
                },
                GraphNode {
                    id: 1,
                    title: "src/lib.rs".into(),
                    subtitle: "demo".into(),
                    kind: NodeKind::File,
                    language: crate::parser::SourceLanguage::Rust,
                    crate_name: "demo".into(),
                    module_path: "crate::lib".into(),
                    file_path: PathBuf::from("src/lib.rs"),
                    rel_path: "src/lib.rs".into(),
                    loc: 40,
                    complexity: 3,
                    unsafe_count: 0,
                    symbols: Vec::new(),
                    parse_error: None,
                    symlink_target: None,
                    pos: Pos2::new(350.0, 0.0),
                    pinned: false,
                },
            ],
            edges: vec![GraphEdge {
                from: 0,
                to: 1,
                kind: EdgeKind::Import,
                label: None,
            }],
            incoming_adj: Vec::new(),
            outgoing_adj: Vec::new(),
            crates: Vec::new(),
            trait_impls: Vec::new(),
            path_to_node: HashMap::new(),
            rel_to_node: HashMap::new(),
        };

        let svg = generate_svg(&graph, &ExportOptions::default(), None);
        assert!(svg.starts_with("<svg "));
        assert!(svg.contains("src/main.rs"));

        let md = generate_mermaid(&graph, None, false);
        assert!(md.contains("flowchart LR"));
        assert!(md.contains("n0 -->|use| n1"));
    }
}
