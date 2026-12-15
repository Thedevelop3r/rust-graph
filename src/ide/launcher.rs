use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result};

use crate::config::ExternalIdeEntry;

pub fn build_ide_args(ide: &ExternalIdeEntry, file: &Path, line: usize) -> Vec<String> {
    build_ide_args_with_col(ide, file, line, 1)
}

pub fn build_ide_args_with_col(
    ide: &ExternalIdeEntry,
    file: &Path,
    line: usize,
    col: usize,
) -> Vec<String> {
    let file_str = file.to_string_lossy();
    let dir_str = file
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let line_str = line.max(1).to_string();
    let col_str = col.max(1).to_string();

    if ide.args_template.is_empty() {
        return vec![file_str.into_owned()];
    }

    ide.args_template
        .iter()
        .map(|arg| {
            arg.replace("{file}", &file_str)
                .replace("{line}", &line_str)
                .replace("{col}", &col_str)
                .replace("{dir}", &dir_str)
        })
        .collect()
}

pub fn open_in_ide(ide: &ExternalIdeEntry, file: &Path, line: usize) -> Result<()> {
    let args = build_ide_args(ide, file, line);
    let ext = ide
        .executable
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());

    #[cfg(target_os = "windows")]
    {
        if matches!(ext.as_deref(), Some("cmd") | Some("bat")) {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("cmd");
            cmd.creation_flags(0x0800_0000)
                .arg("/C")
                .arg(&ide.executable);
            for a in &args {
                cmd.arg(a);
            }
            cmd.spawn()
                .with_context(|| format!("Failed to launch {}", ide.name))?;
            return Ok(());
        }
    }

    let _ = ext;
    let mut cmd = Command::new(&ide.executable);
    for a in &args {
        cmd.arg(a);
    }
    cmd.spawn()
        .with_context(|| format!("Failed to launch {}", ide.name))?;
    Ok(())
}

pub fn reveal_in_explorer(path: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        let win_path = path.to_string_lossy().replace('/', "\\");
        Command::new("explorer.exe")
            .arg(format!("/select,{win_path}"))
            .spawn()
            .context("Failed to open File Explorer")?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn()
            .context("Failed to reveal in Finder")?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = path.parent().unwrap_or(path);
        Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .context("Failed to open file manager")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn builds_jump_to_line_args() {
        let ide = ExternalIdeEntry {
            id: "vscode".into(),
            name: "VS Code".into(),
            executable: PathBuf::from("code"),
            args_template: vec!["-g".into(), "{file}:{line}".into()],
            is_default: true,
            detected: true,
        };
        let args = build_ide_args(&ide, Path::new("C:/proj/src/main.rs"), 42);
        assert_eq!(args, vec!["-g", "C:/proj/src/main.rs:42"]);
    }
}
