use std::collections::HashMap;
use std::path::Path;
use std::process::Command;

use similar::{ChangeTag, TextDiff};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git_cmd(root: &Path, args: &[&str]) -> Option<String> {
    git_cmd_result(root, args).ok()
}

pub fn git_cmd_result(root: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(root)
        .args(["-c", "core.quotepath=false"])
        .args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Failed to invoke git: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if output.status.success() {
        if stdout.trim().is_empty() && !stderr.trim().is_empty() {
            Ok(stderr)
        } else {
            Ok(stdout)
        }
    } else {
        let msg = if !stderr.trim().is_empty() {
            stderr.trim().to_owned()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            format!("git {:?} exited with {}", args, output.status)
        };
        Err(msg)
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
                    let raw_path = parts[2].trim().replace('\\', "/");
                    let path = normalize_numstat_rename_path(&raw_path);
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

fn parse_porcelain_path(raw: &str) -> String {
    let trimmed = raw.trim();
    // Renamed entries look like `old/path.rs -> new/path.rs`
    let dest = trimmed
        .rsplit_once(" -> ")
        .map(|(_, new_p)| new_p)
        .unwrap_or(trimmed);
    dest.trim().trim_matches('"').replace('\\', "/")
}

pub fn load_git_heatmap(root: &Path) -> HashMap<String, FileDiffStats> {
    let mut map: HashMap<String, FileDiffStats> = HashMap::new();
    if !is_git_repo(root) {
        return map;
    }

    // Check working tree status first
    if let Some(status_out) = git_cmd(root, &["status", "--porcelain"]) {
        for line in status_out.lines() {
            if line.len() < 4 || !line.is_char_boundary(2) || !line.is_char_boundary(3) {
                continue;
            }
            let code = &line[..2];
            let path = parse_porcelain_path(&line[3..]);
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrTarget {
    /// Standard Pull Request by numeric ID (GitHub `pull/<id>/head`, works for internal & fork PRs)
    PullRequest {
        remote_or_url: Option<String>,
        number: u64,
        is_gitlab_mr: bool,
    },
    /// Direct fork repository + branch (e.g. `https://github.com/user/repo/tree/my-branch`)
    ForkBranch {
        repo_url: String,
        owner: String,
        branch: String,
    },
}

/// Parses a PR `#id`, GitHub PR URL, GitLab MR URL, or Fork branch URL into a structured `PrTarget`.
pub fn parse_pr_input(raw: &str) -> Result<PrTarget, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Enter a PR #ID, GitHub/GitLab PR URL, or fork branch URL.".to_owned());
    }

    // 1. Plain PR number: "123" or "#123" or "PR-123" / "pr/123"
    let stripped_num = s
        .trim_start_matches('#')
        .trim_start_matches("PR-")
        .trim_start_matches("pr-")
        .trim_start_matches("PR#")
        .trim_start_matches("pr#")
        .trim_start_matches("pull/");
    if !stripped_num.is_empty() && stripped_num.chars().all(|c| c.is_ascii_digit()) {
        let num = stripped_num
            .parse::<u64>()
            .map_err(|_| format!("Invalid PR number: {s}"))?;
        return Ok(PrTarget::PullRequest {
            remote_or_url: None,
            number: num,
            is_gitlab_mr: false,
        });
    }

    // 2. URL forms (GitHub PR, GitLab MR, or Fork /tree/<branch>)
    if s.starts_with("http://") || s.starts_with("https://") {
        let clean = s.split(['?', '#']).next().unwrap_or(s).trim_end_matches('/');

        // GitHub PR: https://github.com/owner/repo/pull/123[/files]
        if let Some((repo_part, tail)) = clean.split_once("/pull/") {
            let num_str = tail.split('/').next().unwrap_or("");
            if let Ok(num) = num_str.parse::<u64>() {
                let repo_url = if repo_part.ends_with(".git") {
                    repo_part.to_owned()
                } else {
                    format!("{repo_part}.git")
                };
                return Ok(PrTarget::PullRequest {
                    remote_or_url: Some(repo_url),
                    number: num,
                    is_gitlab_mr: false,
                });
            }
        }

        // GitLab MR: https://gitlab.com/group/repo/-/merge_requests/45
        if let Some((repo_part, tail)) = clean.split_once("/-/merge_requests/") {
            let num_str = tail.split('/').next().unwrap_or("");
            if let Ok(num) = num_str.parse::<u64>() {
                let repo_url = if repo_part.ends_with(".git") {
                    repo_part.to_owned()
                } else {
                    format!("{repo_part}.git")
                };
                return Ok(PrTarget::PullRequest {
                    remote_or_url: Some(repo_url),
                    number: num,
                    is_gitlab_mr: true,
                });
            }
        }

        // Fork branch URL: https://github.com/forkuser/repo/tree/feature/my-branch
        if let Some((repo_part, branch)) = clean.split_once("/tree/")
            && !branch.is_empty()
        {
            let parts: Vec<&str> = repo_part.split('/').collect();
            let owner = parts
                .len()
                .checked_sub(2)
                .and_then(|i| parts.get(i))
                .copied()
                .unwrap_or("fork")
                .to_owned();
            let repo_url = if repo_part.ends_with(".git") {
                repo_part.to_owned()
            } else {
                format!("{repo_part}.git")
            };
            return Ok(PrTarget::ForkBranch {
                repo_url,
                owner,
                branch: branch.to_owned(),
            });
        }
    }

    Err(format!(
        "Unrecognized PR/fork format: '{s}'. Use #123, a GitHub/GitLab PR URL, or a fork /tree/<branch> URL."
    ))
}

pub fn list_remote_branches(root: &Path) -> Vec<String> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let Some(out) = git_cmd(root, &["branch", "-r", "--format=%(refname:short)"]) else {
        return Vec::new();
    };
    out.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.ends_with("/HEAD") && !s.contains(" -> "))
        .map(ToOwned::to_owned)
        .collect()
}

pub fn list_remotes(root: &Path) -> Vec<(String, String)> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let Some(out) = git_cmd(root, &["remote", "-v"]) else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    for line in out.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(url)) = (parts.next(), parts.next())
            && !seen.iter().any(|(n, _)| n == name)
        {
            seen.push((name.to_owned(), url.to_owned()));
        }
    }
    seen
}

pub fn working_tree_changes(root: &Path) -> Vec<(String, String)> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let Some(out) = git_cmd(root, &["status", "--porcelain"]) else {
        return Vec::new();
    };
    out.lines()
        .filter(|l| l.len() >= 4 && l.is_char_boundary(2) && l.is_char_boundary(3))
        .map(|l| {
            let code = l[..2].trim().to_owned();
            let path = parse_porcelain_path(&l[3..]);
            (if code.is_empty() { "M".to_owned() } else { code }, path)
        })
        .collect()
}

pub fn checkout_branch(root: &Path, branch: &str, is_remote: bool) -> Result<String, String> {
    if is_remote {
        // If a matching local branch already exists, switch to it; otherwise create tracking branch
        let local_name = branch
            .split_once('/')
            .map(|(_, rest)| rest)
            .unwrap_or(branch);
        if git_cmd(root, &["show-ref", "--verify", &format!("refs/heads/{local_name}")]).is_some() {
            git_cmd_result(root, &["checkout", local_name])
        } else {
            git_cmd_result(root, &["checkout", "-b", local_name, "--track", branch])
        }
    } else {
        git_cmd_result(root, &["checkout", branch])
    }
}

pub fn create_and_checkout_branch(
    root: &Path,
    new_branch: &str,
    start_point: Option<&str>,
) -> Result<String, String> {
    let trimmed = new_branch.trim();
    if trimmed.is_empty() {
        return Err("Branch name cannot be empty.".to_owned());
    }
    if let Some(sp) = start_point.filter(|s| !s.trim().is_empty()) {
        git_cmd_result(root, &["checkout", "-b", trimmed, sp.trim()])
    } else {
        git_cmd_result(root, &["checkout", "-b", trimmed])
    }
}

pub fn delete_local_branch(root: &Path, branch: &str, force: bool) -> Result<String, String> {
    let flag = if force { "-D" } else { "-d" };
    git_cmd_result(root, &["branch", flag, branch])
}

pub fn git_fetch_all(root: &Path) -> Result<String, String> {
    git_cmd_result(root, &["fetch", "--all", "--prune"])
}

pub fn git_pull_current(root: &Path) -> Result<String, String> {
    git_cmd_result(root, &["pull", "--ff-only"])
}

pub fn git_stash_push(root: &Path, message: &str) -> Result<String, String> {
    let msg = message.trim();
    if msg.is_empty() {
        git_cmd_result(root, &["stash", "push", "-u"])
    } else {
        git_cmd_result(root, &["stash", "push", "-u", "-m", msg])
    }
}

pub fn git_stash_pop(root: &Path) -> Result<String, String> {
    git_cmd_result(root, &["stash", "pop"])
}

pub fn git_stage_all_and_commit(root: &Path, message: &str) -> Result<String, String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Commit message cannot be empty.".to_owned());
    }
    git_cmd_result(root, &["add", "-A"])?;
    git_cmd_result(root, &["commit", "-m", msg])
}

#[derive(Debug, Clone, Default)]
pub struct PrDiffSummary {
    pub pr_label: String,
    pub base_ref: String,
    pub head_branch: String,
    pub merge_base: String,
    pub is_fork: bool,
    pub changed_files: HashMap<String, FileDiffStats>,
}

fn git_ref_exists(root: &Path, git_ref: &str) -> bool {
    git_cmd(root, &["rev-parse", "--verify", "--quiet", git_ref]).is_some()
}

/// Detects the most appropriate base branch/ref to compare a PR or fork branch against.
pub fn detect_base_ref(root: &Path, preferred_base: Option<&str>, head_branch: &str) -> String {
    if let Some(pref) = preferred_base.map(str::trim).filter(|s| !s.is_empty())
        && pref != head_branch
        && git_ref_exists(root, pref)
    {
        return pref.to_owned();
    }
    if let Some(sym) = git_cmd(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
        let s = sym.trim();
        if !s.is_empty() && s != head_branch && git_ref_exists(root, s) {
            return s.to_owned();
        }
    }
    for cand in [
        "main",
        "master",
        "origin/main",
        "origin/master",
        "develop",
        "origin/develop",
    ] {
        if cand != head_branch && git_ref_exists(root, cand) {
            return cand.to_owned();
        }
    }
    if git_ref_exists(root, "HEAD~1") {
        "HEAD~1".to_owned()
    } else {
        "HEAD".to_owned()
    }
}

/// Computes the exact set of PR-changed / PR-added files between `base_ref` and `head_ref`
/// using `git merge-base` so unrelated commits on the base branch are excluded.
pub fn compute_pr_diff_against_base(
    root: &Path,
    base_ref: &str,
    head_ref: &str,
    pr_label: String,
    is_fork: bool,
) -> PrDiffSummary {
    let merge_base_full = git_cmd(root, &["merge-base", base_ref, head_ref])
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| base_ref.to_owned());
    let merge_base_short = merge_base_full.chars().take(8).collect::<String>();

    let mut changed_files: HashMap<String, FileDiffStats> = HashMap::new();

    if let Some(status_out) =
        git_cmd(root, &["diff", "--name-status", &merge_base_full, head_ref])
    {
        for line in status_out.lines() {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 2 {
                continue;
            }
            let code = cols[0].trim();
            // For renames (R100\told\tnew) or copies (C100\told\tnew), track the destination path
            let rel = if (code.starts_with('R') || code.starts_with('C')) && cols.len() >= 3 {
                cols[2].trim().replace('\\', "/")
            } else {
                cols[1].trim().replace('\\', "/")
            };
            let status = if code.starts_with('A') {
                GitFileStatus::Added
            } else if code.starts_with('D') {
                GitFileStatus::Removed
            } else {
                GitFileStatus::Modified
            };
            changed_files.insert(
                rel,
                FileDiffStats {
                    status,
                    added: 0,
                    deleted: 0,
                },
            );
        }
    }

    if let Some(numstat) = git_cmd(root, &["diff", "--numstat", &merge_base_full, head_ref]) {
        for line in numstat.lines() {
            let parts: Vec<&str> = line.split('\t').collect();
            if parts.len() < 3 {
                continue;
            }
            let added = parts[0].parse::<usize>().unwrap_or(0);
            let deleted = parts[1].parse::<usize>().unwrap_or(0);
            let raw_path = parts[2].trim().replace('\\', "/");
            let rel = normalize_numstat_rename_path(&raw_path);
            let entry = changed_files.entry(rel).or_insert(FileDiffStats {
                status: GitFileStatus::Modified,
                added: 0,
                deleted: 0,
            });
            entry.added = added;
            entry.deleted = deleted;
        }
    }

    PrDiffSummary {
        pr_label,
        base_ref: base_ref.to_owned(),
        head_branch: head_ref.to_owned(),
        merge_base: merge_base_short,
        is_fork,
        changed_files,
    }
}

fn normalize_numstat_rename_path(raw: &str) -> String {
    // Handle `dir/{old.rs => new.rs}` or `old.rs => new.rs`
    if let (Some(lbrace), Some(rbrace)) = (raw.find('{'), raw.find('}'))
        && lbrace < rbrace
    {
        let inside = &raw[lbrace + 1..rbrace];
        if let Some((_, new_part)) = inside.split_once(" => ") {
            let prefix = &raw[..lbrace];
            let suffix = &raw[rbrace + 1..];
            return format!("{prefix}{new_part}{suffix}").replace("//", "/");
        }
    }
    if let Some((_, new_part)) = raw.split_once(" => ") {
        return new_part.trim().to_owned();
    }
    raw.to_owned()
}

/// Fetches and checks out an internal PR, fork PR, GitLab MR, or direct fork branch,
/// returning `(local_branch, git_output, PrDiffSummary)`.
pub fn fetch_and_checkout_pr(
    root: &Path,
    input: &str,
    default_remote: &str,
    custom_local_branch: Option<&str>,
) -> Result<(String, String, PrDiffSummary), String> {
    let prev_branch = current_branch(root);
    let target = parse_pr_input(input)?;
    let remote_fallback = if default_remote.trim().is_empty() {
        "origin"
    } else {
        default_remote.trim()
    };

    let (source, remote_ref, default_branch_name, pr_label, is_fork) = match target {
        PrTarget::PullRequest {
            remote_or_url,
            number,
            is_gitlab_mr,
        } => {
            let is_external_url = remote_or_url.is_some();
            let src = remote_or_url.unwrap_or_else(|| remote_fallback.to_owned());
            if is_gitlab_mr {
                (
                    src,
                    format!("refs/merge-requests/{number}/head"),
                    format!("mr-{number}"),
                    format!("MR #{number}"),
                    is_external_url,
                )
            } else {
                (
                    src,
                    format!("pull/{number}/head"),
                    format!("pr-{number}"),
                    format!("PR #{number}"),
                    is_external_url,
                )
            }
        }
        PrTarget::ForkBranch {
            repo_url,
            owner,
            branch,
        } => {
            let safe_branch = branch.replace('/', "-");
            let label = format!("Fork {owner}/{branch}");
            (
                repo_url,
                format!("refs/heads/{branch}"),
                format!("fork/{owner}-{safe_branch}"),
                label,
                true,
            )
        }
    };

    let local_branch = custom_local_branch
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or(default_branch_name);

    // Fetch into FETCH_HEAD first and then reset/create local branch via `checkout -B`
    // so force-pushed PR heads succeed even when `local_branch` is currently checked out.
    let fetch_out = git_cmd_result(root, &["fetch", &source, &remote_ref])?;
    let co_out = git_cmd_result(root, &["checkout", "-B", &local_branch, "FETCH_HEAD"])?;
    let base_ref = detect_base_ref(root, prev_branch.as_deref(), &local_branch);
    let mut pr_diff =
        compute_pr_diff_against_base(root, &base_ref, &local_branch, pr_label, is_fork);
    pr_diff.head_branch = local_branch.clone();

    Ok((
        local_branch,
        format!("{}\n{}", fetch_out.trim(), co_out.trim()).trim().to_owned(),
        pr_diff,
    ))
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

    #[test]
    fn parses_pr_ids_urls_and_fork_branches() {
        assert_eq!(
            parse_pr_input("#42").unwrap(),
            PrTarget::PullRequest {
                remote_or_url: None,
                number: 42,
                is_gitlab_mr: false,
            }
        );
        assert_eq!(
            parse_pr_input("108").unwrap(),
            PrTarget::PullRequest {
                remote_or_url: None,
                number: 108,
                is_gitlab_mr: false,
            }
        );
        assert_eq!(
            parse_pr_input("https://github.com/rust-lang/rust/pull/12345/files").unwrap(),
            PrTarget::PullRequest {
                remote_or_url: Some("https://github.com/rust-lang/rust.git".to_owned()),
                number: 12345,
                is_gitlab_mr: false,
            }
        );
        assert_eq!(
            parse_pr_input("https://gitlab.com/org/proj/-/merge_requests/77").unwrap(),
            PrTarget::PullRequest {
                remote_or_url: Some("https://gitlab.com/org/proj.git".to_owned()),
                number: 77,
                is_gitlab_mr: true,
            }
        );
        assert_eq!(
            parse_pr_input("https://github.com/alice/my-repo/tree/fix/parser").unwrap(),
            PrTarget::ForkBranch {
                repo_url: "https://github.com/alice/my-repo.git".to_owned(),
                owner: "alice".to_owned(),
                branch: "fix/parser".to_owned(),
            }
        );
        assert_eq!(
            parse_porcelain_path("src/old.rs -> src/new.rs"),
            "src/new.rs"
        );
        assert_eq!(
            normalize_numstat_rename_path("src/{old.rs => new.rs}"),
            "src/new.rs"
        );
        assert_eq!(
            normalize_numstat_rename_path("a/old.rs => b/new.rs"),
            "b/new.rs"
        );
    }
}
