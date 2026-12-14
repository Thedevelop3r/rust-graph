use std::path::{Path, PathBuf};
use std::time::Duration;

use crossbeam_channel::Sender;
use notify::RecursiveMode;
use notify_debouncer_mini::{DebouncedEvent, Debouncer, new_debouncer};

pub struct ProjectWatcher {
    _debouncer: Debouncer<notify::RecommendedWatcher>,
}

impl ProjectWatcher {
    pub fn start(
        root: &Path,
        debounce_ms: u64,
        tx: Sender<Vec<PathBuf>>,
    ) -> anyhow::Result<Self> {
        let mut debouncer = new_debouncer(
            Duration::from_millis(debounce_ms.clamp(100, 3000)),
            move |res: Result<Vec<DebouncedEvent>, notify::Error>| {
                if let Ok(events) = res {
                    let changed: Vec<PathBuf> = events
                        .into_iter()
                        .map(|e| e.path)
                        .filter(|p| {
                            let s = p.to_string_lossy();
                            if s.contains("\\target\\")
                                || s.contains("/target/")
                                || s.contains("\\.git\\")
                                || s.contains("/.git/")
                                || s.contains("\\node_modules\\")
                                || s.contains("/node_modules/")
                                || s.contains("\\__pycache__\\")
                                || s.contains("/__pycache__/")
                            {
                                return false;
                            }
                            let is_src = crate::parser::SourceLanguage::from_path(p).is_some();
                            let is_manifest = matches!(
                                p.file_name().and_then(|n| n.to_str()),
                                Some("Cargo.toml" | "package.json" | "go.mod" | "pyproject.toml" | "CMakeLists.txt")
                            );
                            is_src || is_manifest
                        })
                        .collect();
                    if !changed.is_empty() {
                        let _ = tx.send(changed);
                    }
                }
            },
        )?;

        debouncer
            .watcher()
            .watch(root, RecursiveMode::Recursive)?;

        Ok(Self {
            _debouncer: debouncer,
        })
    }
}
