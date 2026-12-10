//! Git view of a ticket's fix branch: where it stands against the default branch, and a local
//! merge. Nothing here pushes or talks to a remote.
use crate::git::{
    detect_main_branch, git_output, list_worktree_records, repo_root, GitCommandOutput,
};
use crate::*;

const MAX_COMMITS: usize = 100;
const MAX_DIFF_BYTES: usize = 200_000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TicketBranchInput {
    workspace_path: String,
    branch: String,
}

#[derive(Debug, Serialize, PartialEq)]
pub(super) struct TicketCommit {
    hash: String,
    subject: String,
    date: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TicketBranchStatus {
    branch: String,
    default_branch: String,
    exists: bool,
    worktree_path: Option<String>,
    /// The branch tip is already part of the default branch.
    merged: bool,
    commits: Vec<TicketCommit>,
    files: usize,
    insertions: usize,
    deletions: usize,
    /// Uncommitted files in the branch's worktree.
    uncommitted: usize,
    /// The checkout of the default branch exists and has no change.
    main_clean: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TicketBranchDiff {
    diff: String,
    truncated: bool,
}

/// Cheap syntax check before git sees the name; `check-ref-format` does the rest.
fn plausible_branch(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('-')
        && !name.chars().any(|c| c.is_control() || c.is_whitespace())
}

fn checked_branch(repo: &Path, name: &str) -> Result<String> {
    let name = name.trim();
    if !plausible_branch(name)
        || !git_output(repo, &["check-ref-format", "--branch", name])?.success
    {
        anyhow::bail!("invalid branch name '{name}'");
    }
    Ok(name.to_string())
}

fn parse_log(raw: &str) -> Vec<TicketCommit> {
    raw.split('\x1e')
        .filter_map(|record| {
            let mut fields = record.trim_start_matches('\n').split('\x1f');
            let hash = fields.next().filter(|hash| !hash.is_empty())?;
            Some(TicketCommit {
                hash: hash.into(),
                subject: fields.next().unwrap_or("").into(),
                date: fields.next().unwrap_or("").into(),
            })
        })
        .collect()
}

/// (files, insertions, deletions) from `git diff --numstat`; binary files count as files only.
fn parse_numstat(raw: &str) -> (usize, usize, usize) {
    raw.lines()
        .filter(|line| !line.is_empty())
        .fold((0, 0, 0), |(files, ins, del), line| {
            let mut parts = line.split('\t');
            let added = parts
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0);
            let removed = parts
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0);
            (files + 1, ins + added, del + removed)
        })
}

fn truncate_utf8(mut text: String, max: usize) -> (String, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text, true)
}

fn checked(output: GitCommandOutput) -> Result<String> {
    if output.success {
        Ok(output.stdout)
    } else {
        anyhow::bail!("{}", output.stderr.trim())
    }
}

fn dirty_count(worktree: &Path) -> Result<usize> {
    let out = checked(git_output(
        worktree,
        &["status", "--porcelain=v1", "--untracked-files=all"],
    )?)?;
    Ok(out.lines().filter(|line| !line.is_empty()).count())
}

fn local_branch_exists(repo: &Path, branch: &str) -> Result<bool> {
    Ok(git_output(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}^{{commit}}"),
        ],
    )?
    .success)
}

fn branch_status(repo: &Path, branch: &str) -> Result<TicketBranchStatus> {
    let default_branch = detect_main_branch(repo)?.context("no default branch")?;
    let records = list_worktree_records(repo)?;
    let worktree = records
        .iter()
        .find(|record| record.branch.as_deref() == Some(branch));
    let main_worktree = records
        .iter()
        .find(|record| record.branch.as_deref() == Some(default_branch.as_str()));
    let main_clean = match main_worktree {
        Some(record) => dirty_count(&record.path)? == 0,
        None => false,
    };
    let mut status = TicketBranchStatus {
        branch: branch.into(),
        default_branch: default_branch.clone(),
        exists: local_branch_exists(repo, branch)?,
        worktree_path: worktree.map(|record| record.path.display().to_string()),
        merged: false,
        commits: Vec::new(),
        files: 0,
        insertions: 0,
        deletions: 0,
        uncommitted: 0,
        main_clean,
    };
    if !status.exists || !local_branch_exists(repo, &default_branch)? {
        return Ok(status);
    }
    status.merged = git_output(
        repo,
        &["merge-base", "--is-ancestor", branch, &default_branch],
    )?
    .success;
    let max = format!("--max-count={MAX_COMMITS}");
    let range = format!("{default_branch}..{branch}");
    status.commits = parse_log(&checked(git_output(
        repo,
        &["log", &max, "--format=%h%x1f%s%x1f%aI%x1e", &range],
    )?)?);
    let since_base = format!("{default_branch}...{branch}");
    (status.files, status.insertions, status.deletions) = parse_numstat(&checked(git_output(
        repo,
        &["diff", "--numstat", "--no-ext-diff", &since_base],
    )?)?);
    if let Some(record) = worktree {
        status.uncommitted = dirty_count(&record.path)?;
    }
    Ok(status)
}

fn open(input: &TicketBranchInput) -> Result<(PathBuf, String)> {
    let workspace = normalize_workspace_root(&input.workspace_path)?;
    let repo = repo_root(&workspace)?;
    let branch = checked_branch(&repo, &input.branch)?;
    Ok((repo, branch))
}

fn branch_diff(repo: &Path, branch: &str) -> Result<TicketBranchDiff> {
    let default_branch = detect_main_branch(repo)?.context("no default branch")?;
    let range = format!("{default_branch}...{branch}");
    let (diff, truncated) = truncate_utf8(
        checked(git_output(
            repo,
            &["diff", "--no-color", "--no-ext-diff", &range],
        )?)?,
        MAX_DIFF_BYTES,
    );
    Ok(TicketBranchDiff { diff, truncated })
}

/// `git merge --no-ff` into the default branch, in the checkout that has it. Only when both
/// that checkout and the branch's worktree are clean. A failed merge is aborted.
fn merge_branch(repo: &Path, branch: &str) -> Result<TicketBranchStatus> {
    let before = branch_status(repo, branch)?;
    if !before.exists || branch == before.default_branch {
        anyhow::bail!(crate::i18n::tr(
            "Branche introuvable ou identique à la branche par défaut",
            "Branch not found or same as the default branch"
        ));
    }
    if before.merged || before.commits.is_empty() {
        anyhow::bail!(crate::i18n::tr(
            "Aucun commit à fusionner",
            "No commit to merge"
        ));
    }
    if before.uncommitted > 0 {
        anyhow::bail!(crate::i18n::tr(
            "La branche a des changements non commités",
            "The branch has uncommitted changes"
        ));
    }
    let records = list_worktree_records(repo)?;
    let main = records
        .iter()
        .find(|record| record.branch.as_deref() == Some(before.default_branch.as_str()))
        .context(crate::i18n::tr(
            "La branche par défaut n'est extraite dans aucun dossier",
            "The default branch is not checked out anywhere",
        ))?;
    if !before.main_clean {
        anyhow::bail!(crate::i18n::tr(
            "Le dépôt principal a des changements non commités",
            "The main checkout has uncommitted changes"
        ));
    }
    let merge = git_output(&main.path, &["merge", "--no-ff", "--no-edit", branch])?;
    if !merge.success {
        let _ = git_output(&main.path, &["merge", "--abort"]);
        anyhow::bail!("{}{}", merge.stderr.trim(), merge.stdout.trim());
    }
    branch_status(repo, branch)
}

#[tauri::command]
pub(super) async fn ticket_branch_status(
    input: TicketBranchInput,
) -> std::result::Result<TicketBranchStatus, String> {
    let (repo, branch) = open(&input).map_err(error_to_string)?;
    branch_status(&repo, &branch).map_err(error_to_string)
}

#[tauri::command]
pub(super) async fn ticket_branch_diff(
    input: TicketBranchInput,
) -> std::result::Result<TicketBranchDiff, String> {
    let (repo, branch) = open(&input).map_err(error_to_string)?;
    branch_diff(&repo, &branch).map_err(error_to_string)
}

#[tauri::command]
pub(super) async fn ticket_branch_merge(
    input: TicketBranchInput,
) -> std::result::Result<TicketBranchStatus, String> {
    let (repo, branch) = open(&input).map_err(error_to_string)?;
    merge_branch(&repo, &branch).map_err(error_to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(dir: &Path, args: &[&str]) {
        let output = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn temp_repo() -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("claake-ticket-git-{}-{unique}", std::process::id()));
        let repo = dir.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        // The merge under test runs plain `git merge`, which needs an identity (CI has none).
        git(&repo, &["config", "user.name", "Test"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        git(&repo, &["config", "commit.gpgsign", "false"]);
        std::fs::write(repo.join("a.txt"), "one\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "init"]);
        repo.canonicalize().unwrap()
    }

    fn fix_worktree(repo: &Path) -> PathBuf {
        let worktree = repo.parent().unwrap().join("fix");
        git(
            repo,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "claakecode/rlm-1",
                worktree.to_str().unwrap(),
            ],
        );
        std::fs::write(worktree.join("a.txt"), "one\ntwo\n").unwrap();
        std::fs::write(worktree.join("b.txt"), "new\n").unwrap();
        git(&worktree, &["add", "."]);
        git(
            &worktree,
            &["commit", "-q", "-m", "fix: the thing (ticket t1)"],
        );
        worktree.canonicalize().unwrap()
    }

    #[test]
    fn branch_names_are_validated_before_git_runs() {
        for bad in ["", "-x", "--force", "a b", "a\nb", &"x".repeat(201)] {
            assert!(!plausible_branch(bad), "{bad:?}");
        }
        assert!(plausible_branch("claakecode/rlm-1a2b"));
        let repo = temp_repo();
        assert!(checked_branch(&repo, "a..b").is_err());
        assert!(checked_branch(&repo, "bad~name").is_err());
        assert_eq!(checked_branch(&repo, " feat/x ").unwrap(), "feat/x");
    }

    #[test]
    fn git_output_is_parsed() {
        let commits = parse_log("abc1234\x1ffix: a\x1f2026-01-02T03:04:05+00:00\x1e\ndef5678\x1fsubject\x1f2026-01-01T00:00:00+00:00\x1e");
        assert_eq!(commits.len(), 2);
        assert_eq!(
            commits[0],
            TicketCommit {
                hash: "abc1234".into(),
                subject: "fix: a".into(),
                date: "2026-01-02T03:04:05+00:00".into()
            }
        );
        assert_eq!(commits[1].hash, "def5678");
        assert!(parse_log("").is_empty());
        assert_eq!(
            parse_numstat("3\t1\ta.txt\n-\t-\timg.png\n10\t0\tdir/b.rs\n"),
            (3, 13, 1)
        );
        assert_eq!(truncate_utf8("ééé".into(), 3), ("é".into(), true));
        assert_eq!(truncate_utf8("abc".into(), 3), ("abc".into(), false));
    }

    #[test]
    fn status_diff_and_merge_follow_the_branch() {
        let repo = temp_repo();
        let missing = branch_status(&repo, "claakecode/rlm-1").unwrap();
        assert!(!missing.exists && missing.commits.is_empty());

        let worktree = fix_worktree(&repo);
        let status = branch_status(&repo, "claakecode/rlm-1").unwrap();
        assert!(status.exists && !status.merged && status.main_clean);
        assert_eq!(status.default_branch, "main");
        assert_eq!(
            status.worktree_path.as_deref(),
            Some(worktree.to_str().unwrap())
        );
        assert_eq!(status.commits.len(), 1);
        assert_eq!(status.commits[0].subject, "fix: the thing (ticket t1)");
        assert_eq!(
            (status.files, status.insertions, status.deletions),
            (2, 2, 0)
        );
        assert_eq!(status.uncommitted, 0);

        let diff = branch_diff(&repo, "claakecode/rlm-1").unwrap();
        assert!(!diff.truncated && diff.diff.contains("+two") && diff.diff.contains("b.txt"));

        std::fs::write(worktree.join("wip.txt"), "x").unwrap();
        assert_eq!(
            branch_status(&repo, "claakecode/rlm-1")
                .unwrap()
                .uncommitted,
            1
        );
        assert!(
            merge_branch(&repo, "claakecode/rlm-1").is_err(),
            "uncommitted work in the branch worktree"
        );
        std::fs::remove_file(worktree.join("wip.txt")).unwrap();

        std::fs::write(repo.join("a.txt"), "dirty\n").unwrap();
        assert!(!branch_status(&repo, "claakecode/rlm-1").unwrap().main_clean);
        assert!(
            merge_branch(&repo, "claakecode/rlm-1").is_err(),
            "dirty main checkout"
        );
        git(&repo, &["checkout", "--", "a.txt"]);

        let merged = merge_branch(&repo, "claakecode/rlm-1").unwrap();
        assert!(merged.merged && merged.commits.is_empty());
        let parents = git_output(&repo, &["rev-list", "--parents", "-n", "1", "main"])
            .unwrap()
            .stdout;
        assert_eq!(
            parents.split_whitespace().count(),
            3,
            "a merge commit, never a fast-forward"
        );
        assert!(
            merge_branch(&repo, "claakecode/rlm-1").is_err(),
            "nothing left to merge"
        );
        assert!(merge_branch(&repo, "main").is_err());
    }

    #[test]
    fn a_conflicting_merge_is_aborted() {
        let repo = temp_repo();
        let worktree = fix_worktree(&repo);
        std::fs::write(repo.join("a.txt"), "one\nother\n").unwrap();
        git(&repo, &["commit", "-q", "-am", "main change"]);
        let _ = worktree;
        assert!(merge_branch(&repo, "claakecode/rlm-1").is_err());
        assert_eq!(
            dirty_count(&repo).unwrap(),
            0,
            "the failed merge leaves the checkout clean"
        );
        assert!(!branch_status(&repo, "claakecode/rlm-1").unwrap().merged);
    }
}
