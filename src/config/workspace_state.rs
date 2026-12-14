use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use egui::{Pos2, Vec2};
use serde::{Deserialize, Serialize};

use crate::graph::ProjectGraph;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraBookmark {
    pub name: String,
    pub pan: [f32; 2],
    pub zoom: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceState {
    pub camera_pan: Option<[f32; 2]>,
    pub camera_zoom: Option<f32>,
    pub pinned_nodes: HashMap<String, [f32; 2]>,
    pub pinned_files: Vec<String>,
    pub bookmarks: Vec<CameraBookmark>,
}

impl WorkspaceState {
    fn state_path_for(project_root: &Path) -> Option<PathBuf> {
        let dirs = ProjectDirs::from("dev", "rust-graph", "rust-graph")?;
        let mut hasher = DefaultHasher::new();
        project_root
            .to_string_lossy()
            .to_lowercase()
            .hash(&mut hasher);
        let key = format!("{:016x}.json", hasher.finish());
        Some(dirs.config_dir().join("workspaces").join(key))
    }

    pub fn load(project_root: &Path) -> Self {
        let Some(path) = Self::state_path_for(project_root) else {
            return Self::default();
        };
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, project_root: &Path) -> std::io::Result<()> {
        let Some(path) = Self::state_path_for(project_root) else {
            return Ok(());
        };
        self.save_to_path(&path)
    }

    pub fn save_to_path(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        if let Err(err) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(err);
        }
        Ok(())
    }

    pub fn apply_pinned_to_graph(&self, graph: &mut ProjectGraph) {
        for node in &mut graph.nodes {
            if let Some(&[x, y]) = self.pinned_nodes.get(&node.rel_path)
                && x.is_finite() && y.is_finite() {
                    node.pos = Pos2::new(x, y);
                    node.pinned = true;
                }
        }
    }

    pub fn capture_pinned_from_graph(&mut self, graph: &ProjectGraph) {
        self.pinned_nodes.clear();
        for node in &graph.nodes {
            if node.pinned {
                self.pinned_nodes
                    .insert(node.rel_path.clone(), [node.pos.x, node.pos.y]);
            }
        }
    }

    pub fn add_bookmark(&mut self, name: String, pan: Vec2, zoom: f32) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        self.bookmarks.retain(|b| b.name != trimmed);
        self.bookmarks.push(CameraBookmark {
            name: trimmed.to_owned(),
            pan: [pan.x, pan.y],
            zoom,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_state_roundtrip() {
        let dir = std::env::temp_dir().join("rust_graph_test_ws_state");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("ws.json");

        let mut ws = WorkspaceState {
            camera_pan: Some([120.0, -40.0]),
            camera_zoom: Some(1.15),
            ..WorkspaceState::default()
        };
        ws.pinned_nodes
            .insert("src/main.rs".into(), [10.0, 20.0]);
        ws.add_bookmark("Startup Flow".into(), Vec2::new(50.0, 60.0), 0.9);
        ws.save_to_path(&path).expect("save ws");

        let loaded = WorkspaceState::load_from_path(&path);
        assert_eq!(loaded.camera_pan, Some([120.0, -40.0]));
        assert_eq!(loaded.bookmarks.len(), 1);
        assert_eq!(loaded.bookmarks[0].name, "Startup Flow");
        assert_eq!(loaded.pinned_nodes.get("src/main.rs"), Some(&[10.0, 20.0]));

        let _ = fs::remove_dir_all(&dir);
    }
}
