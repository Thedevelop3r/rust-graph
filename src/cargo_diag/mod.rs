use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagLevel {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CargoRunKind {
    Check,
    Clippy,
    Test,
}

impl CargoRunKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Check => "cargo check",
            Self::Clippy => "cargo clippy",
            Self::Test => "cargo test",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct CargoDiagnostic {
    pub level: DiagLevel,
    pub code: Option<String>,
    pub message: String,
    pub file_rel: Option<String>,
    pub line: Option<usize>,
    pub col: Option<usize>,
    pub rendered: String,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct CargoRunResult {
    pub diagnostics: Vec<CargoDiagnostic>,
    pub diag_counts_by_rel: HashMap<String, (usize, usize)>,
    pub raw_output: String,
    pub success: bool,
    pub command_label: String,
}

impl CargoRunResult {
    pub fn rebuild_index(&mut self) {
        self.diag_counts_by_rel.clear();
        for d in &self.diagnostics {
            if let Some(rel) = d.file_rel.as_deref() {
                let entry = self
                    .diag_counts_by_rel
                    .entry(rel.to_owned())
                    .or_insert((0, 0));
                match d.level {
                    DiagLevel::Error => entry.0 += 1,
                    DiagLevel::Warning => entry.1 += 1,
                    DiagLevel::Note => {}
                }
            }
        }
    }

    pub fn counts_for(&self, rel: &str) -> Option<(usize, usize)> {
        self.diag_counts_by_rel.get(rel).copied()
    }
}

pub enum CargoStreamEvent {
    Diagnostic(CargoDiagnostic),
    Finished(CargoRunResult),
}

fn parse_compiler_message_line(line: &str) -> Option<CargoDiagnostic> {
    let val = serde_json::from_str::<serde_json::Value>(line).ok()?;
    if val.get("reason").and_then(|r| r.as_str()) != Some("compiler-message") {
        return None;
    }
    let msg = val.get("message")?;
    let level = match msg.get("level").and_then(|l| l.as_str()) {
        Some("error") => DiagLevel::Error,
        Some("warning") => DiagLevel::Warning,
        _ => DiagLevel::Note,
    };
    if level == DiagLevel::Note {
        return None;
    }
    let text = msg
        .get("message")
        .and_then(|m| m.as_str())
        .unwrap_or("")
        .to_owned();
    let code = msg
        .get("code")
        .and_then(|c| c.get("code"))
        .and_then(|c| c.as_str())
        .map(ToOwned::to_owned);
    let rendered = msg
        .get("rendered")
        .and_then(|r| r.as_str())
        .unwrap_or("")
        .to_owned();
    let spans = msg.get("spans").and_then(|s| s.as_array());
    let primary_span = spans.and_then(|arr| {
        arr.iter()
            .find(|sp| sp.get("is_primary").and_then(|b| b.as_bool()) == Some(true))
            .or_else(|| arr.first())
    });
    let file_rel = primary_span
        .and_then(|sp| sp.get("file_name"))
        .and_then(|s| s.as_str())
        .map(|s| s.replace('\\', "/"));
    let line_no = primary_span
        .and_then(|sp| sp.get("line_start"))
        .and_then(|n| n.as_u64())
        .map(|n| n as usize);
    let col_no = primary_span
        .and_then(|sp| sp.get("column_start"))
        .and_then(|n| n.as_u64())
        .map(|n| n as usize);
    Some(CargoDiagnostic {
        level,
        code,
        message: text,
        file_rel,
        line: line_no,
        col: col_no,
        rendered,
    })
}

/// Runs `cargo check`/`clippy`/`test` with live JSON diagnostic streaming and cancellation support.
pub fn run_cargo_diagnostics_streaming(
    root: &Path,
    kind: CargoRunKind,
    package: Option<&str>,
    cancel: Arc<AtomicBool>,
    mut on_event: impl FnMut(CargoStreamEvent),
) {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    match kind {
        CargoRunKind::Check => {
            cmd.args(["check", "--message-format=json"]);
        }
        CargoRunKind::Clippy => {
            cmd.args(["clippy", "--message-format=json"]);
        }
        CargoRunKind::Test => {
            cmd.args(["test", "--no-fail-fast", "--message-format=json"]);
        }
    }
    if let Some(pkg) = package {
        cmd.args(["-p", pkg]);
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let cmd_label = match package {
        Some(pkg) => format!("{} -p {pkg}", kind.label()),
        None => kind.label().to_owned(),
    };

    let Ok(mut child) = cmd.spawn() else {
        on_event(CargoStreamEvent::Finished(CargoRunResult {
            diagnostics: Vec::new(),
            diag_counts_by_rel: HashMap::new(),
            raw_output: format!("Failed to spawn `{cmd_label}`"),
            success: false,
            command_label: cmd_label,
        }));
        return;
    };

    let mut diagnostics = Vec::new();
    let mut raw_lines = Vec::new();
    let mut was_cancelled = false;

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().map_while(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                was_cancelled = true;
                let _ = child.kill();
                break;
            }
            if let Some(diag) = parse_compiler_message_line(&line) {
                if !diag.rendered.is_empty() {
                    raw_lines.push(diag.rendered.clone());
                }
                diagnostics.push(diag.clone());
                on_event(CargoStreamEvent::Diagnostic(diag));
            } else if !line.trim_start().starts_with('{') {
                raw_lines.push(line);
            }
        }
    }

    let success = !was_cancelled && child.wait().map(|s| s.success()).unwrap_or(false);
    let final_label = if was_cancelled {
        format!("{cmd_label} (cancelled)")
    } else {
        cmd_label
    };
    let mut res = CargoRunResult {
        diagnostics,
        diag_counts_by_rel: HashMap::new(),
        raw_output: raw_lines.join("\n"),
        success,
        command_label: final_label,
    };
    res.rebuild_index();
    on_event(CargoStreamEvent::Finished(res));
}

#[allow(dead_code)]
pub fn run_cargo_diagnostics(
    root: &Path,
    kind: CargoRunKind,
    package: Option<&str>,
) -> CargoRunResult {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root);
    match kind {
        CargoRunKind::Check => {
            cmd.args(["check", "--message-format=json"]);
        }
        CargoRunKind::Clippy => {
            cmd.args(["clippy", "--message-format=json"]);
        }
        CargoRunKind::Test => {
            cmd.args(["test", "--no-fail-fast", "--message-format=json"]);
        }
    }
    if let Some(pkg) = package {
        cmd.args(["-p", pkg]);
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let cmd_label = match package {
        Some(pkg) => format!("{} -p {pkg}", kind.label()),
        None => kind.label().to_owned(),
    };

    let Ok(output) = cmd.output() else {
        return CargoRunResult {
            diagnostics: Vec::new(),
            diag_counts_by_rel: HashMap::new(),
            raw_output: format!("Failed to spawn `{cmd_label}`"),
            success: false,
            command_label: cmd_label,
        };
    };

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut diagnostics = Vec::new();
    let mut raw_lines = Vec::new();

    for line in stdout.lines() {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            raw_lines.push(line.to_owned());
            continue;
        };
        if val.get("reason").and_then(|r| r.as_str()) != Some("compiler-message") {
            continue;
        }
        let Some(msg) = val.get("message") else {
            continue;
        };
        let level = match msg.get("level").and_then(|l| l.as_str()) {
            Some("error") => DiagLevel::Error,
            Some("warning") => DiagLevel::Warning,
            _ => DiagLevel::Note,
        };
        if level == DiagLevel::Note {
            continue;
        }
        let text = msg
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("")
            .to_owned();
        let code = msg
            .get("code")
            .and_then(|c| c.get("code"))
            .and_then(|c| c.as_str())
            .map(ToOwned::to_owned);
        let rendered = msg
            .get("rendered")
            .and_then(|r| r.as_str())
            .unwrap_or("")
            .to_owned();

        let primary_span = msg
            .get("spans")
            .and_then(|s| s.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|sp| sp.get("is_primary").and_then(|b| b.as_bool()) == Some(true))
                    .or_else(|| arr.first())
            });

        let file_rel = primary_span
            .and_then(|sp| sp.get("file_name"))
            .and_then(|f| f.as_str())
            .map(|s| s.replace('\\', "/"));
        let line_no = primary_span
            .and_then(|sp| sp.get("line_start"))
            .and_then(|n| n.as_u64())
            .map(|n| n as usize);
        let col_no = primary_span
            .and_then(|sp| sp.get("column_start"))
            .and_then(|n| n.as_u64())
            .map(|n| n as usize);

        if !rendered.is_empty() {
            raw_lines.push(rendered.clone());
        }

        diagnostics.push(CargoDiagnostic {
            level,
            code,
            message: text,
            file_rel,
            line: line_no,
            col: col_no,
            rendered,
        });
    }

    if !stderr.trim().is_empty() {
        raw_lines.push(stderr.into_owned());
    }

    let mut res = CargoRunResult {
        diagnostics,
        diag_counts_by_rel: HashMap::new(),
        raw_output: raw_lines.join("\n"),
        success: output.status.success(),
        command_label: cmd_label,
    };
    res.rebuild_index();
    res
}
