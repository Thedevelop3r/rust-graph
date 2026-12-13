use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use similar::{ChangeTag, TextDiff};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git_cmd(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root).args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum GitFileStatus {
    Added,
    Modified,
    Removed,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileDiffStats {
    pub status: GitFileStatus,
    pub added: usize,
    pub deleted: usize,
}

#[derive(Debug, Clone)]
pub struct GitCommit {
    pub oid: String,
    pub short_oid: String,
    pub message: String,
    pub author: String,
    pub relative_time: String,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct BlameLine {
    pub short_oid: String,
    pub author: String,
    pub relative_time: String,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffRowKind {
    Equal,
    Added,
    Deleted,
    Modified,
}

#[derive(Debug, Clone)]
pub struct DiffRow {
    pub old_line: Option<usize>,
    pub new_line: Option<usize>,
    pub old_text: String,
    pub new_text: String,
    pub kind: DiffRowKind,
}

pub fn is_git_repo(root: &Path) -> bool {
    git_cmd(root, &["rev-parse", "--is-inside-work-tree"])
        .map(|s| s.trim() == "true")
        .unwrap_or(false)
}

pub fn current_branch(root: &Path) -> Option<String> {
    let out = git_cmd(root, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

pub fn list_branches(root: &Path) -> Vec<String> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let Some(out) = git_cmd(root, &["branch", "--format=%(refname:short)"]) else {
        return Vec::new();
    };
    out.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

pub fn load_git_heatmap_against(root: &Path, base_ref: Option<&str>) -> HashMap<String, FileDiffStats> {
    if let Some(base) = base_ref {
        let mut map = HashMap::new();
        if !is_git_repo(root) {
            return map;
        }
        let range = format!("{base}...HEAD");
        let diff_out = git_cmd(root, &["diff", "--numstat", &range])
            .or_else(|| git_cmd(root, &["diff", "--numstat", base]));
        if let Some(out) = diff_out {
            for line in out.lines() {
                let parts: Vec<&str> = line.split('\t').collect();
                if parts.len() >= 3 {
                    let added = parts[0].parse::<usize>().unwrap_or(0);
                    let deleted = parts[1].parse::<usize>().unwrap_or(0);
                    let path = parts[2].trim().replace('\\', "/");
                    let status = if deleted == 0 && added > 0 {
                        GitFileStatus::Added
                    } else if added == 0 && deleted > 0 {
                        GitFileStatus::Removed
                    } else {
                        GitFileStatus::Modified
                    };
                    map.insert(
                        path,
                        FileDiffStats {
                            status,
                            added,
                            deleted,
                        },
                    );
                }
            }
        }
        return map;
    }
    load_git_heatmap(root)
}

pub fn load_git_heatmap(root: &Path) -> HashMap<String, FileDiffStats> {
    let mut map: HashMap<String, FileDiffStats> = HashMap::new();
    if !is_git_repo(root) {
        return map;
    }

    // Check working tree status first
    if let Some(status_out) = git_cmd(root, &["status", "--porcelain"]) {
        for line in status_out.lines() {
            if line.len() < 4 {
                continue;
            }
            let code = &line[..2];
            let path = line[3..].trim().trim_matches('"').replace('\\', "/");
            let status = if code.contains('?') || code.contains('A') {
                GitFileStatus::Added
            } else if code.contains('D') {
                GitFileStatus::Removed
            } else {
                GitFileStatus::Modified
            };
            map.insert(
                path,
                FileDiffStats {
                    status,
                    added: 0,
                    deleted: 0,
                },
            );
        }
    }

    // Enrich with working-tree numstat (or HEAD~1..HEAD if working tree is clean)
    let diff_out = git_cmd(root, &["diff", "HEAD", "--numstat"]).filter(|s| !s.trim().is_empty())
        .or_else(|| git_cmd(root, &["diff", "HEAD~1", "HEAD", "--numstat"]));

    if let Some(out) = diff_out {
        for line in out.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 {
                let added = parts[0].parse::<usize>().unwrap_or(0);
                let deleted = parts[1].parse::<usize>().unwrap_or(0);
                let path = parts[2].trim().replace('\\', "/");
                let entry = map.entry(path).or_insert(FileDiffStats {
                    status: if deleted == 0 && added > 0 {
                        GitFileStatus::Added
                    } else if added == 0 && deleted > 0 {
                        GitFileStatus::Removed
                    } else {
                        GitFileStatus::Modified
                    },
                    added: 0,
                    deleted: 0,
                });
                entry.added = added;
                entry.deleted = deleted;
            }
        }
    }

    map
}

#[derive(Debug, Clone)]
pub struct CommitFileChange {
    pub path: String,
    pub added: usize,
    pub deleted: usize,
}

pub fn load_repo_history(root: &Path, max_count: usize) -> Vec<GitCommit> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let count_arg = format!("-n{}", max_count.clamp(1, 200));
    let Some(out) = git_cmd(
        root,
        &[
            "log",
            &count_arg,
            "--pretty=format:%H%x1f%h%x1f%s%x1f%an%x1f%ar",
        ],
    ) else {
        return Vec::new();
    };

    out.lines()
        .filter_map(|line| {
            let mut parts = line.split('\x1f');
            let oid = parts.next()?.to_owned();
            let short_oid = parts.next()?.to_owned();
            let message = parts.next()?.to_owned();
            let author = parts.next()?.to_owned();
            let relative_time = parts.next()?.to_owned();
            Some(GitCommit {
                oid,
                short_oid,
                message,
                author,
                relative_time,
            })
        })
        .collect()
}

pub fn load_commit_changed_files(root: &Path, oid: &str) -> Vec<CommitFileChange> {
    let Some(out) = git_cmd(root, &["show", "--numstat", "--pretty=format:", oid]) else {
        return Vec::new();
    };
    out.lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() >= 3 {
                let added = parts[0].parse::<usize>().unwrap_or(0);
                let deleted = parts[1].parse::<usize>().unwrap_or(0);
                let path = parts[2].trim().replace('\\', "/");
                if !path.is_empty() {
                    return Some(CommitFileChange {
                        path,
                        added,
                        deleted,
                    });
                }
            }
            None
        })
        .collect()
}

pub fn load_commit_patch(root: &Path, oid: &str) -> String {
    git_cmd(root, &["show", "--stat", "--patch", "--no-color", oid]).unwrap_or_default()
}

pub fn load_file_history(root: &Path, rel_path: &str, max_count: usize) -> Vec<GitCommit> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let count_arg = format!("-n{}", max_count.clamp(1, 200));
    let Some(out) = git_cmd(
        root,
        &[
            "log",
            "--follow",
            &count_arg,
            "--pretty=format:%H%x1f%h%x1f%s%x1f%an%x1f%ar",
            "--",
            rel_path,
        ],
    ) else {
        return Vec::new();
    };

    out.lines()
        .filter_map(|line| {
            let mut parts = line.split('\x1f');
            let oid = parts.next()?.to_owned();
            let short_oid = parts.next()?.to_owned();
            let message = parts.next()?.to_owned();
            let author = parts.next()?.to_owned();
            let relative_time = parts.next()?.to_owned();
            Some(GitCommit {
                oid,
                short_oid,
                message,
                author,
                relative_time,
            })
        })
        .collect()
}

pub fn load_file_at_commit(root: &Path, oid: &str, rel_path: &str) -> Option<String> {
    let spec = format!("{oid}:{rel_path}");
    git_cmd(root, &["show", &spec])
}

pub fn load_file_blame(root: &Path, rel_path: &str) -> HashMap<usize, BlameLine> {
    let mut result = HashMap::new();
    if !is_git_repo(root) {
        return result;
    }
    let Some(out) = git_cmd(root, &["blame", "--line-porcelain", "--", rel_path]) else {
        return result;
    };

    let mut cur_oid = String::new();
    let mut cur_line: usize = 0;
    let mut cur_author = String::new();
    let mut cur_summary = String::new();
    let mut cur_time: i64 = 0;

    for line in out.lines() {
        if let Some(rest) = line.strip_prefix("author ") {
            cur_author = rest.to_owned();
        } else if let Some(rest) = line.strip_prefix("author-time ") {
            cur_time = rest.parse::<i64>().unwrap_or(0);
        } else if let Some(rest) = line.strip_prefix("summary ") {
            cur_summary = rest.to_owned();
        } else if line.starts_with('\t') {
            if cur_line > 0 {
                let short_oid = cur_oid.chars().take(7).collect::<String>();
                result.insert(
                    cur_line,
                    BlameLine {
                        short_oid,
                        author: cur_author.clone(),
                        relative_time: format_relative_unix(cur_time),
                        summary: cur_summary.clone(),
                    },
                );
            }
        } else {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 && parts[0].len() == 40 && parts[0].chars().all(|c| c.is_ascii_hexdigit()) {
                cur_oid = parts[0].to_owned();
                cur_line = parts[2].parse::<usize>().unwrap_or(0);
            }
        }
    }

    result
}

fn format_relative_unix(ts: i64) -> String {
    let now = chrono::Utc::now().timestamp();
    let diff = (now - ts).max(0);
    if diff < 60 {
        "just now".to_owned()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 86_400 * 30 {
        format!("{}d ago", diff / 86_400)
    } else {
        format!("{}mo ago", diff / (86_400 * 30))
    }
}

pub fn compute_diff_rows(old: &str, new: &str) -> Vec<DiffRow> {
    let diff = TextDiff::from_lines(old, new);
    let mut rows = Vec::new();
    let mut old_ln = 1usize;
    let mut new_ln = 1usize;

    let mut pending_dels: Vec<(usize, String)> = Vec::new();
    let mut pending_adds: Vec<(usize, String)> = Vec::new();

    let flush_pending = |rows: &mut Vec<DiffRow>,
                         dels: &mut Vec<(usize, String)>,
                         adds: &mut Vec<(usize, String)>| {
        let max_len = dels.len().max(adds.len());
        for i in 0..max_len {
            match (dels.get(i), adds.get(i)) {
                (Some((ol, ot)), Some((nl, nt))) => rows.push(DiffRow {
                    old_line: Some(*ol),
                    new_line: Some(*nl),
                    old_text: ot.clone(),
                    new_text: nt.clone(),
                    kind: DiffRowKind::Modified,
                }),
                (Some((ol, ot)), None) => rows.push(DiffRow {
                    old_line: Some(*ol),
                    new_line: None,
                    old_text: ot.clone(),
                    new_text: String::new(),
                    kind: DiffRowKind::Deleted,
                }),
                (None, Some((nl, nt))) => rows.push(DiffRow {
                    old_line: None,
                    new_line: Some(*nl),
                    old_text: String::new(),
                    new_text: nt.clone(),
                    kind: DiffRowKind::Added,
                }),
                (None, None) => {}
            }
        }
        dels.clear();
        adds.clear();
    };

    for change in diff.iter_all_changes() {
        let text = change
            .value()
            .trim_end_matches('\n')
            .trim_end_matches('\r')
            .to_owned();
        match change.tag() {
            ChangeTag::Equal => {
                flush_pending(&mut rows, &mut pending_dels, &mut pending_adds);
                rows.push(DiffRow {
                    old_line: Some(old_ln),
                    new_line: Some(new_ln),
                    old_text: text.clone(),
                    new_text: text,
                    kind: DiffRowKind::Equal,
                });
                old_ln += 1;
                new_ln += 1;
            }
            ChangeTag::Delete => {
                pending_dels.push((old_ln, text));
                old_ln += 1;
            }
            ChangeTag::Insert => {
                pending_adds.push((new_ln, text));
                new_ln += 1;
            }
        }
    }
    flush_pending(&mut rows, &mut pending_dels, &mut pending_adds);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_side_by_side_diff_rows() {
        let old = "fn main() {\n    let a = 1;\n}\n";
        let new = "fn main() {\n    let a = 2;\n    println!(\"{a}\");\n}\n";
        let rows = compute_diff_rows(old, new);
        assert!(rows.iter().any(|r| r.kind == DiffRowKind::Modified));
        assert!(rows.iter().any(|r| r.kind == DiffRowKind::Added));
        assert!(rows.iter().any(|r| r.kind == DiffRowKind::Equal));
    }
}
