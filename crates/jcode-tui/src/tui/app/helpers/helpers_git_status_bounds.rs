//! Bounded `git status --porcelain` scanning for the TUI startup probe.

use crate::tui::info_widget::{DirtyFile, GitInfo};

/// Work bounds for the startup `git status` probe.
///
/// `git status --porcelain --untracked-files=all` in a pathological work tree
/// (an unignored build tree, a checked-in dependency cache) can emit gigabytes
/// and take seconds. This probe runs on the startup path, so it stops reading
/// once any bound is reached and kills the child. For ordinary repositories
/// (fewer than [`GitStatusLimits::max_detailed`] dirty paths) nothing changes:
/// counts, newest-first ordering, and line totals are exact. Between
/// `max_detailed` and `max_entries` the counts stay exact while per-file
/// detail covers only the retained window.
///
/// Once truncated, the counts, `dirty_total`, and the line totals are lower
/// bounds rather than exact totals. They are still consistent with each other
/// and with the retained files, so the widget never reports a count above what
/// it has seen.
#[derive(Debug, Clone, Copy)]
pub(super) struct GitStatusLimits {
    /// Bytes of porcelain output read before giving up.
    pub(super) max_bytes: usize,
    /// Porcelain entries counted (and therefore the maximum `dirty_total`).
    pub(super) max_entries: usize,
    /// Entries that get a retained path and an mtime probe.
    pub(super) max_detailed: usize,
}

impl Default for GitStatusLimits {
    fn default() -> Self {
        Self {
            // ~4 MiB is tens of thousands of porcelain lines for normal path
            // lengths, far beyond the handful a widget can use.
            max_bytes: 4 * 1024 * 1024,
            max_entries: 2048,
            max_detailed: 256,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct GitStatusScan {
    pub(super) modified: usize,
    pub(super) staged: usize,
    pub(super) untracked: usize,
    /// Entries counted, including ones beyond `max_detailed`.
    pub(super) total: usize,
    /// The first `max_detailed` entries, in git's output order.
    pub(super) files: Vec<DirtyFile>,
    /// True when a limit stopped the scan before git's output ended.
    pub(super) truncated: bool,
}

/// Count porcelain entries with bounded work.
///
/// Parsing mirrors the whole-output loop exactly (including skipping short
/// lines and treating `??` as untracked), but stops at the limits instead of
/// materializing every path. Kept as a free function so the bounds can be
/// exercised without building a pathological repository.
pub(super) fn scan_git_status(
    mut reader: impl std::io::BufRead,
    limits: GitStatusLimits,
) -> GitStatusScan {
    let mut scan = GitStatusScan::default();
    let mut line = Vec::new();
    let mut bytes = 0usize;
    loop {
        if scan.total >= limits.max_entries || bytes >= limits.max_bytes {
            // Distinguish "output ended exactly at the cap" from a real
            // truncation without consuming the next entry. At EOF this is
            // empty; otherwise the child still has output pending.
            scan.truncated = reader.fill_buf().map(|buf| !buf.is_empty()).unwrap_or(true);
            break;
        }
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => break,
            Ok(read) => bytes += read,
            Err(_) => break,
        }
        if line.len() < 3 {
            continue;
        }
        let index_status = line[0];
        let worktree_status = line[1];
        let raw_path = String::from_utf8_lossy(&line[3..]);
        let file_path = raw_path.trim_end_matches(['\n', '\r']).to_string();

        if index_status == b'?' {
            scan.untracked += 1;
        } else {
            if index_status != b' ' && index_status != b'?' {
                scan.staged += 1;
            }
            if worktree_status != b' ' && worktree_status != b'?' {
                scan.modified += 1;
            }
        }
        scan.total += 1;
        if scan.files.len() < limits.max_detailed {
            scan.files.push(DirtyFile::new(
                porcelain_status_letter(index_status, worktree_status),
                file_path,
            ));
        }
    }
    scan
}

/// Git status for `dir` (or the process working directory when `None`).
pub(crate) fn gather_git_info_in(dir: Option<&std::path::Path>) -> Option<GitInfo> {
    gather_git_info_with_limits(dir, GitStatusLimits::default())
}

pub(super) fn gather_git_info_with_limits(
    dir: Option<&std::path::Path>,
    limits: GitStatusLimits,
) -> Option<GitInfo> {
    let git = || {
        let mut cmd = std::process::Command::new("git");
        if let Some(dir) = dir {
            cmd.current_dir(dir);
        }
        cmd
    };

    let in_repo = git()
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !in_repo {
        return None;
    }

    let branch = git()
        .args(["branch", "--show-current"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                let b = String::from_utf8_lossy(&o.stdout).trim().to_string();
                if b.is_empty() { None } else { Some(b) }
            } else {
                None
            }
        })
        .unwrap_or_else(|| "HEAD".to_string());

    let repo_root = git()
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| std::path::PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));

    // Stream the status instead of buffering it: the old `.output()` held every
    // byte of a pathological work tree in memory before parsing a line. Spawn
    // with a piped stdout, read through the bounded scanner, and kill git if a
    // limit stopped the scan so it does not produce output nobody reads.
    let mut scan = match git()
        .args(["status", "--porcelain", "--untracked-files=all"])
        .stdout(std::process::Stdio::piped())
        .spawn()
    {
        Ok(mut child) => {
            let scan = match child.stdout.take() {
                Some(stdout) => scan_git_status(std::io::BufReader::new(stdout), limits),
                None => GitStatusScan::default(),
            };
            if scan.truncated
                && let Err(error) = child.kill()
            {
                crate::logging::debug(&format!("Failed to kill git status probe: {error}"));
            }
            if let Err(error) = child.wait() {
                crate::logging::debug(&format!("Failed to reap git status probe: {error}"));
            }
            scan
        }
        Err(_) => GitStatusScan::default(),
    };
    if scan.truncated {
        crate::logging::debug(&format!(
            "git status probe truncated after {} entries; dirty counts are lower bounds",
            scan.total
        ));
    }
    let (modified, staged, untracked) = (scan.modified, scan.staged, scan.untracked);
    let mut all_files = std::mem::take(&mut scan.files);

    // Line counts: tracked files from one numstat against HEAD (staged plus
    // unstaged), untracked files by counting their lines.
    let numstat = git()
        .args(["diff", "--numstat", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_numstat(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default();
    let mut added_total = 0usize;
    let mut removed_total = 0usize;
    for file in &mut all_files {
        let key = file
            .path
            .rsplit(" -> ")
            .next()
            .unwrap_or(&file.path)
            .trim_matches('"');
        let abs = repo_root.as_ref().map(|root| root.join(key));
        if file.status == '?' {
            file.added = abs.as_deref().and_then(count_text_lines);
            file.removed = file.added.map(|_| 0);
        } else if let Some(&(a, r)) = numstat.get(key) {
            file.added = a;
            file.removed = r;
        }
        added_total += file.added.unwrap_or(0);
        removed_total += file.removed.unwrap_or(0);
        file.modified_at = abs
            .as_deref()
            .and_then(|p| std::fs::symlink_metadata(p).ok())
            .and_then(|m| m.modified().ok());
    }
    // Newest first, so the file being worked on stays visible under the cap.
    // Deleted files have no mtime and sort last.
    all_files.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    // Beyond `max_detailed` entries we only counted, so the newest-first order
    // and per-file line totals describe the retained window (a lower bound in
    // pathological trees), never a fabricated full-repo total.
    let dirty_total = scan.total;
    all_files.truncate(10);
    let dirty_files = all_files;

    let (ahead, behind) = git()
        .args(["rev-list", "--left-right", "--count", "HEAD...@{upstream}"])
        .output()
        .ok()
        .and_then(|o| {
            if o.status.success() {
                let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let parts: Vec<&str> = text.split('\t').collect();
                if parts.len() == 2 {
                    let a = parts[0].parse::<usize>().unwrap_or(0);
                    let b = parts[1].parse::<usize>().unwrap_or(0);
                    Some((a, b))
                } else {
                    None
                }
            } else {
                None
            }
        })
        .unwrap_or((0, 0));

    let recent_commits = git()
        .args([
            "log",
            "-n",
            "8",
            "--shortstat",
            "--format=%x1e%h%x1f%ct%x1f%s",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_recent_commits(&String::from_utf8_lossy(&o.stdout), ahead))
        .unwrap_or_default();

    Some(GitInfo {
        branch,
        modified,
        staged,
        untracked,
        ahead,
        behind,
        dirty_files,
        dirty_total,
        added_total,
        removed_total,
        repo_root,
        recent_commits,
    })
}

/// Parse `git log --shortstat --format=%x1e%h%x1f%ct%x1f%s`. The first
/// `ahead` commits are the ones not yet on the upstream.
pub(crate) fn parse_recent_commits(
    text: &str,
    ahead: usize,
) -> Vec<crate::tui::info_widget::RecentCommit> {
    text.split('\x1e')
        .filter(|record| !record.trim().is_empty())
        .enumerate()
        .filter_map(|(index, record)| {
            let mut lines = record.lines();
            let mut fields = lines.next()?.splitn(3, '\x1f');
            let hash = fields.next()?.trim().to_string();
            let timestamp = fields.next()?.trim().parse().ok()?;
            let subject = fields.next().unwrap_or("").trim().to_string();
            let (mut added, mut removed) = (None, None);
            // " 3 files changed, 12 insertions(+), 4 deletions(-)"
            for part in lines.flat_map(|l| l.split(',')) {
                let part = part.trim();
                let n = part.split_whitespace().next().and_then(|n| n.parse().ok());
                if part.contains("insertion") {
                    added = n;
                } else if part.contains("deletion") {
                    removed = n;
                } else if part.contains("changed") {
                    added = added.or(Some(0));
                    removed = removed.or(Some(0));
                }
            }
            Some(crate::tui::info_widget::RecentCommit {
                hash,
                subject,
                timestamp,
                unpushed: index < ahead,
                added,
                removed,
            })
        })
        .collect()
}

/// Parse `git diff --numstat` into path -> (added, removed). Binary files
/// report `-` and map to `None` counts.
pub(crate) fn parse_numstat(
    text: &str,
) -> std::collections::HashMap<String, (Option<usize>, Option<usize>)> {
    let mut out = std::collections::HashMap::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(a), Some(r), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        // Renames: `old => new` or `dir/{old => new}/file`.
        let path = if let (Some(open), Some(close)) = (path.find('{'), path.find('}')) {
            let inner = &path[open + 1..close];
            let new = inner.rsplit(" => ").next().unwrap_or(inner);
            format!("{}{}{}", &path[..open], new, &path[close + 1..]).replace("//", "/")
        } else {
            path.rsplit(" => ").next().unwrap_or(path).to_string()
        };
        out.insert(path, (a.parse().ok(), r.parse().ok()));
    }
    out
}

/// Line count of a small text file, for untracked files. Large or binary
/// files return `None` so the widget shows no count rather than a bogus one.
pub(super) fn count_text_lines(path: &std::path::Path) -> Option<usize> {
    const MAX_BYTES: u64 = 2 * 1024 * 1024;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    let lines = bytes.iter().filter(|&&b| b == b'\n').count();
    Some(if bytes.last().is_some_and(|&b| b != b'\n') {
        lines + 1
    } else {
        lines
    })
}

/// Collapse a porcelain `XY` pair into the single letter the Changes widget
/// shows. Conflicts win, then the worktree side (what the user is editing),
/// then the index side.
pub(crate) fn porcelain_status_letter(index: u8, worktree: u8) -> char {
    if index == b'?' {
        return '?';
    }
    if index == b'U' || worktree == b'U' || (index == b'A' && worktree == b'A') {
        return 'U';
    }
    let pick = if worktree != b' ' { worktree } else { index };
    match pick {
        b'M' | b'T' => 'M',
        b'A' => 'A',
        b'D' => 'D',
        b'R' | b'C' => 'R',
        _ => 'M',
    }
}

#[cfg(test)]
mod git_status_bounds_tests {
    use super::{GitStatusLimits, gather_git_info_with_limits, scan_git_status};

    fn limits(max_bytes: usize, max_entries: usize, max_detailed: usize) -> GitStatusLimits {
        GitStatusLimits {
            max_bytes,
            max_entries,
            max_detailed,
        }
    }

    #[test]
    fn status_scan_stops_at_entry_cap() {
        let mut input = String::new();
        for index in 0..50 {
            input.push_str(&format!("?? file{index:03}.txt\n"));
        }
        let scan = scan_git_status(std::io::Cursor::new(input), limits(usize::MAX, 7, 3));
        assert!(scan.truncated);
        assert_eq!(
            (scan.untracked, scan.total, scan.files.len()),
            (7, 7, 3),
            "entry and detailed caps bound the scan"
        );
    }

    #[test]
    fn status_scan_stops_at_byte_cap() {
        let mut input = String::new();
        for index in 0..50 {
            input.push_str(&format!(" M file{index:03}.txt\n"));
        }
        let scan = scan_git_status(std::io::Cursor::new(input), limits(64, 1000, 100));
        assert!(scan.truncated);
        assert!(
            scan.total > 0 && scan.total < 50,
            "byte cap stopped the scan early: {}",
            scan.total
        );
        assert_eq!(scan.modified, scan.total);
    }

    #[test]
    fn status_scan_does_not_flag_truncation_at_exact_eof() {
        let scan = scan_git_status(
            std::io::Cursor::new("?? a\n?? b\n"),
            limits(usize::MAX, 2, 10),
        );
        assert_eq!((scan.total, scan.files.len()), (2, 2));
        assert!(
            !scan.truncated,
            "a cap reached exactly at EOF is not truncation"
        );
    }

    #[test]
    fn many_untracked_files_keep_exact_counts_and_bounded_retention() {
        let dir = tempfile::tempdir().unwrap();
        let status = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success());
        for index in 0..20 {
            std::fs::write(
                dir.path().join(format!("untracked-{index:02}.txt")),
                "one\ntwo\n",
            )
            .unwrap();
        }

        let info = gather_git_info_with_limits(Some(dir.path()), GitStatusLimits::default())
            .expect("git probe");
        assert_eq!((info.untracked, info.dirty_total), (20, 20));
        assert_eq!(info.dirty_files.len(), 10, "display keeps the newest ten");

        let bounded = gather_git_info_with_limits(Some(dir.path()), limits(usize::MAX, 7, 3))
            .expect("bounded git probe");
        assert_eq!((bounded.untracked, bounded.dirty_total), (7, 7));
        assert!(
            bounded.dirty_files.len() <= 3,
            "detailed retention respects its cap: {}",
            bounded.dirty_files.len()
        );
        assert!(bounded.dirty_files.len() <= bounded.dirty_total);
    }
}
