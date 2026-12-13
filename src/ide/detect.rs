use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::ExternalIdeEntry;

fn find_in_path(names: &[&str]) -> Option<PathBuf> {
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn first_existing(paths: &[PathBuf]) -> Option<PathBuf> {
    paths.iter().find(|p| p.is_file()).cloned()
}

#[cfg(target_os = "windows")]
fn detect_visual_studio() -> Option<PathBuf> {
    let vswhere = Path::new(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe");
    if vswhere.is_file() {
        if let Ok(output) = Command::new(vswhere)
            .args(["-latest", "-products", "*", "-property", "productPath"])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
                if !text.is_empty() {
                    let p = PathBuf::from(text);
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

#[cfg(not(target_os = "windows"))]
fn detect_visual_studio() -> Option<PathBuf> {
    None
}

pub fn detect_installed_ides() -> Vec<ExternalIdeEntry> {
    let mut found = Vec::new();
    let local_app = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_default();
    let prog_files = env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));

    // 1. Visual Studio Code
    let vscode_path = first_existing(&[
        local_app.join(r"Programs\Microsoft VS Code\Code.exe"),
        prog_files.join(r"Microsoft VS Code\Code.exe"),
    ])
    .or_else(|| find_in_path(&["code.cmd", "code.exe", "code"]));
    if let Some(exe) = vscode_path {
        found.push(ExternalIdeEntry {
            id: "vscode".to_owned(),
            name: "Visual Studio Code".to_owned(),
            executable: exe,
            args_template: vec!["-g".to_owned(), "{file}:{line}".to_owned()],
            is_default: true,
            detected: true,
        });
    }

    // 2. Visual Studio
    if let Some(exe) = detect_visual_studio() {
        found.push(ExternalIdeEntry {
            id: "visual_studio".to_owned(),
            name: "Visual Studio".to_owned(),
            executable: exe,
            args_template: vec!["/Edit".to_owned(), "{file}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    // 3. RustRover
    let rustrover = find_in_path(&["rustrover64.exe", "rustrover.cmd", "rustrover"]);
    if let Some(exe) = rustrover {
        found.push(ExternalIdeEntry {
            id: "rustrover".to_owned(),
            name: "RustRover".to_owned(),
            executable: exe,
            args_template: vec!["--line".to_owned(), "{line}".to_owned(), "{file}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    // 4. Zed
    let zed = first_existing(&[local_app.join(r"Programs\Zed\Zed.exe")])
        .or_else(|| find_in_path(&["zed.exe", "zed"]));
    if let Some(exe) = zed {
        found.push(ExternalIdeEntry {
            id: "zed".to_owned(),
            name: "Zed Editor".to_owned(),
            executable: exe,
            args_template: vec!["{file}:{line}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    // 5. Cursor
    let cursor = first_existing(&[local_app.join(r"Programs\cursor\Cursor.exe")])
        .or_else(|| find_in_path(&["cursor.cmd", "cursor"]));
    if let Some(exe) = cursor {
        found.push(ExternalIdeEntry {
            id: "cursor".to_owned(),
            name: "Cursor".to_owned(),
            executable: exe,
            args_template: vec!["-g".to_owned(), "{file}:{line}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    // 6. Sublime Text
    let sublime = first_existing(&[prog_files.join(r"Sublime Text\sublime_text.exe")])
        .or_else(|| find_in_path(&["subl.exe", "subl"]));
    if let Some(exe) = sublime {
        found.push(ExternalIdeEntry {
            id: "sublime".to_owned(),
            name: "Sublime Text".to_owned(),
            executable: exe,
            args_template: vec!["{file}:{line}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    // 7. Neovim
    if let Some(exe) = find_in_path(&["nvim.exe", "nvim"]) {
        found.push(ExternalIdeEntry {
            id: "neovim".to_owned(),
            name: "Neovim".to_owned(),
            executable: exe,
            args_template: vec!["+{line}".to_owned(), "{file}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    // 8. Notepad++
    if let Some(exe) = first_existing(&[prog_files.join(r"Notepad++\notepad++.exe")]) {
        found.push(ExternalIdeEntry {
            id: "notepadpp".to_owned(),
            name: "Notepad++".to_owned(),
            executable: exe,
            args_template: vec!["-n{line}".to_owned(), "{file}".to_owned()],
            is_default: false,
            detected: true,
        });
    }

    if !found.is_empty() && !found.iter().any(|i| i.is_default) {
        found[0].is_default = true;
    }

    found
}

pub fn merge_detected_ides(existing: &mut Vec<ExternalIdeEntry>) {
    let detected = detect_installed_ides();
    for item in detected {
        if !existing.iter().any(|e| e.id == item.id) {
            existing.push(item);
        }
    }
    if !existing.is_empty() && !existing.iter().any(|e| e.is_default) {
        existing[0].is_default = true;
    }
}
