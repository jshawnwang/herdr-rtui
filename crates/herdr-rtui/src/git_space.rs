//! Repo-space recognition (refs #553): a local dir inside a
//! git repository belongs to the repo space (identity = the
//! git common dir, so every worktree and subdir of one repo
//! is one space; a second clone differs; a submodule is its
//! own repo). Detection is pure filesystem — walk up looking
//! for `.git` (dir or `gitdir:` file), read `HEAD` for the
//! branch — so cd polling never forks `git`. Results are
//! cached per cwd for a short TTL: a branch switch in the
//! same cwd shows within the TTL, a `cd` to a new cwd is
//! detected immediately. Anything unknown (missing dir,
//! unreadable/invalid `.git`, remote machine — the caller
//! only asks for local dirs) returns `None` and the caller
//! falls back to the exact-dir space, never a guess.
//!
//! Principle: Layout.
//! Class: identity.
//! Boundary: pure-filesystem repo recognition; remote or unknown git state falls back to exact dir, never guessed.
//! Stock upstream: works — exact-dir space outside a local repo.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a per-cwd detection stays fresh. The sidebar
/// re-derives spaces every frame; without this cache each
/// frame would stat/read `.git/HEAD` per pane.
const CACHE_TTL: Duration = Duration::from_secs(2);

/// Git facts for one pane dir, when it is inside a repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitSpace {
    /// Canonical git common dir: the repo identity. All
    /// worktrees of one repo share it.
    pub common_dir: String,
    /// Canonical root of the worktree the dir is in (the
    /// bare repo dir itself for a bare repo): the group key.
    pub worktree_root: String,
    /// Representative dir for the space row / bookmark spawn:
    /// the main worktree root when derivable (parent of a
    /// `.git` common dir), else this worktree's root (bare
    /// repo, submodule), which is always a real dir.
    pub repo_dir: String,
    /// Group label: branch name, `detached <short-sha>`, or
    /// `bare` for a bare repo (no worktree, no branch checked
    /// out — naming the HEAD branch would pretend otherwise).
    pub group_label: String,
    /// True for the main worktree (its gitdir is the common
    /// dir), false for a linked worktree or bare repo.
    pub main_worktree: bool,
    /// True when the dir is inside a bare repository.
    pub bare: bool,
    /// True when the provenance marker proves rtui created
    /// this worktree for an agent helper (refs #553): the
    /// helper is labelled helper and never becomes master.
    /// No marker = unknown provenance, treated human-made.
    pub agent_made: bool,
}

static CACHE: Mutex<Option<HashMap<String, (Instant, Option<GitSpace>)>>> =
    Mutex::new(None);

/// Cached detection for a pane cwd (local machine only —
/// the caller checks that; a remote dir is not ours to stat).
pub fn detect_cached(dir: &str) -> Option<GitSpace> {
    let now = Instant::now();
    if let Ok(mut guard) = CACHE.lock() {
        let cache = guard.get_or_insert_with(HashMap::new);
        if let Some((at, hit)) = cache.get(dir) {
            if now.duration_since(*at) < CACHE_TTL {
                return hit.clone();
            }
        }
        // Bound the cache: cwds are few, but a long session
        // cd-ing everywhere must not grow it without limit.
        if cache.len() > 512 {
            cache.retain(|_, (at, _)| now.duration_since(*at) < CACHE_TTL);
        }
        let found = detect(Path::new(dir));
        cache.insert(dir.to_string(), (now, found.clone()));
        return found;
    }
    detect(Path::new(dir))
}

/// Uncached detection. `None` = not in a repo we can prove,
/// or the dir is gone (a prunable worktree's pane keeps its
/// exact-dir space instead of vanishing or being guessed
/// into a parent repo).
pub fn detect(dir: &Path) -> Option<GitSpace> {
    if !dir.is_dir() {
        return None;
    }
    for ancestor in dir.ancestors() {
        let dot_git = ancestor.join(".git");
        if dot_git.is_dir() {
            // Main worktree (or a repo whose .git is a dir).
            if !dot_git.join("HEAD").is_file() {
                return None; // invalid .git: git errors here too
            }
            return finish(ancestor, &dot_git, &dot_git, false);
        }
        if dot_git.is_file() {
            // Linked worktree or submodule: `gitdir: <path>`.
            let gitdir = read_gitdir_file(&dot_git, ancestor)?;
            if !gitdir.join("HEAD").is_file() {
                return None;
            }
            let common = read_commondir(&gitdir).unwrap_or_else(|| gitdir.clone());
            return finish(ancestor, &gitdir, &common, false);
        }
        if is_bare_repo(ancestor) {
            return finish(ancestor, ancestor, ancestor, true);
        }
    }
    None
}

/// Bare repo shape: `HEAD` file + `objects/` + `refs/`.
/// Only reached when no `.git` was found at or above this
/// ancestor, so a worktree subdir cannot false-positive
/// unless it mimics the whole shape.
fn is_bare_repo(dir: &Path) -> bool {
    dir.join("HEAD").is_file()
        && dir.join("objects").is_dir()
        && dir.join("refs").is_dir()
}

fn read_gitdir_file(dot_git: &Path, base: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dot_git).ok()?;
    let line = text.lines().next()?.trim();
    let path = line.strip_prefix("gitdir:")?.trim();
    if path.is_empty() || path.chars().any(char::is_control) {
        return None;
    }
    let path = PathBuf::from(path);
    Some(if path.is_absolute() { path } else { base.join(path) })
}

/// `commondir` file inside a linked worktree's gitdir:
/// path (usually relative) of the shared common dir.
/// Absent = the gitdir is its own common dir (submodule).
fn read_commondir(gitdir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
    let path = text.lines().next()?.trim();
    if path.is_empty() || path.chars().any(char::is_control) {
        return None;
    }
    let path = PathBuf::from(path);
    Some(if path.is_absolute() { path } else { gitdir.join(path) })
}

fn canonical(path: &Path) -> Option<String> {
    let canon = std::fs::canonicalize(path).ok()?;
    let s = canon.to_string_lossy().into_owned();
    (!s.chars().any(char::is_control)).then_some(s)
}

fn finish(
    worktree_root: &Path,
    gitdir: &Path,
    common: &Path,
    bare: bool,
) -> Option<GitSpace> {
    let common_dir = canonical(common)?;
    let worktree_root = canonical(worktree_root)?;
    let gitdir_canon = canonical(gitdir)?;
    let main_worktree = !bare && gitdir_canon == common_dir;
    // Representative dir: parent of a `.git` common dir is
    // the main worktree root. A submodule common dir
    // (`…/.git/modules/<name>`) or bare repo has no such
    // parent, so this worktree's root stands in.
    let repo_dir = if Path::new(&common_dir)
        .file_name()
        .is_some_and(|n| n == ".git")
    {
        Path::new(&common_dir)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| worktree_root.clone())
    } else {
        worktree_root.clone()
    };
    let group_label = if bare {
        "bare".to_string()
    } else {
        head_label(&Path::new(&gitdir_canon).join("HEAD"))?
    };
    // Provenance marker (refs #553): written by the
    // worktree host op into the gitdir on agent create.
    let agent_made = std::fs::read_to_string(
        Path::new(&gitdir_canon).join("rtui-provenance.json"),
    )
    .map(|text| text.contains("\"creator\"") && text.contains("\"agent\""))
    .unwrap_or(false);
    Some(GitSpace {
        common_dir,
        worktree_root,
        repo_dir,
        group_label,
        main_worktree,
        bare,
        agent_made,
    })
}

/// Branch label from a `HEAD` file: `ref: refs/heads/<name>`
/// is the branch (unborn branches included — the name is
/// still honest); a raw sha is a detached HEAD and says so
/// with its short sha. Anything else is unknown: `None`,
/// never guessed.
fn head_label(head: &Path) -> Option<String> {
    let text = std::fs::read_to_string(head).ok()?;
    let line = text.lines().next()?.trim();
    if let Some(branch) = line.strip_prefix("ref: refs/heads/") {
        let branch = branch.trim();
        if branch.is_empty()
            || branch.len() > 256
            || branch.chars().any(|c| c.is_control() || c == ' ')
        {
            return None;
        }
        return Some(branch.to_string());
    }
    if (line.len() == 40 || line.len() == 64)
        && line.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Some(format!("detached {}", &line[..7]));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rtui-git-space-{}-{tag}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Minimal repo fixture: `.git/HEAD` is all detection
    /// reads, so no git binary is needed in tests.
    fn make_repo(root: &Path, branch: &str) {
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(
            root.join(".git/HEAD"),
            format!("ref: refs/heads/{branch}\n"),
        )
        .unwrap();
    }

    #[test]
    fn main_worktree_and_subdir_share_repo_553() {
        let base = temp_dir("main");
        let repo = base.join("proj");
        make_repo(&repo, "main");
        std::fs::create_dir_all(repo.join("src/deep")).unwrap();
        let at_root = detect(&repo).unwrap();
        let in_sub = detect(&repo.join("src/deep")).unwrap();
        assert_eq!(at_root.common_dir, in_sub.common_dir);
        assert_eq!(at_root.worktree_root, in_sub.worktree_root);
        assert_eq!(at_root.group_label, "main");
        assert!(at_root.main_worktree);
        assert_eq!(at_root.repo_dir, at_root.worktree_root);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn linked_worktree_same_repo_other_group_553() {
        let base = temp_dir("linked");
        let repo = base.join("proj");
        make_repo(&repo, "main");
        // Linked worktree admin: <repo>/.git/worktrees/fix
        let admin = repo.join(".git/worktrees/fix");
        std::fs::create_dir_all(&admin).unwrap();
        std::fs::write(admin.join("HEAD"), "ref: refs/heads/fix-x\n").unwrap();
        std::fs::write(admin.join("commondir"), "../..\n").unwrap();
        let wt = base.join("proj-fix");
        std::fs::create_dir_all(&wt).unwrap();
        std::fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", admin.display()),
        )
        .unwrap();
        let main = detect(&repo).unwrap();
        let linked = detect(&wt).unwrap();
        assert_eq!(main.common_dir, linked.common_dir, "one repo space");
        assert_ne!(main.worktree_root, linked.worktree_root, "two groups");
        assert_eq!(linked.group_label, "fix-x");
        assert!(!linked.main_worktree);
        assert_eq!(linked.repo_dir, main.worktree_root);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn second_clone_and_submodule_are_own_repos_553() {
        let base = temp_dir("clone");
        let a = base.join("a/proj");
        let b = base.join("b/proj");
        make_repo(&a, "main");
        make_repo(&b, "main");
        assert_ne!(
            detect(&a).unwrap().common_dir,
            detect(&b).unwrap().common_dir,
            "second clone is a different space"
        );
        // Submodule: .git file into <super>/.git/modules/sub,
        // no commondir file — its own common dir.
        let sup = base.join("super");
        make_repo(&sup, "main");
        let sub_admin = sup.join(".git/modules/sub");
        std::fs::create_dir_all(&sub_admin).unwrap();
        std::fs::write(sub_admin.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let sub = sup.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join(".git"),
            format!("gitdir: {}\n", sub_admin.display()),
        )
        .unwrap();
        let sub_git = detect(&sub).unwrap();
        assert_ne!(sub_git.common_dir, detect(&sup).unwrap().common_dir);
        assert!(sub_git.main_worktree);
        assert_eq!(sub_git.repo_dir, sub_git.worktree_root);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn detached_bare_nongit_missing_553() {
        let base = temp_dir("misc");
        let repo = base.join("proj");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(
            repo.join(".git/HEAD"),
            "50465c783b414a70d952a6bfb4416a066f158f17\n",
        )
        .unwrap();
        assert_eq!(detect(&repo).unwrap().group_label, "detached 50465c7");
        // Bare repo.
        let bare = base.join("proj.git");
        std::fs::create_dir_all(bare.join("objects")).unwrap();
        std::fs::create_dir_all(bare.join("refs")).unwrap();
        std::fs::write(bare.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        let bare_git = detect(&bare).unwrap();
        assert!(bare_git.bare);
        assert_eq!(bare_git.group_label, "bare");
        // Non-git and missing dirs fall back (None).
        let plain = base.join("notes");
        std::fs::create_dir_all(&plain).unwrap();
        assert!(detect(&plain).is_none());
        assert!(detect(&base.join("gone")).is_none());
        // Invalid .git (no HEAD) is unknown, not a guess.
        let bad = base.join("bad");
        std::fs::create_dir_all(bad.join(".git")).unwrap();
        assert!(detect(&bad).is_none());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn nested_repo_wins_over_parent_553() {
        let base = temp_dir("nested");
        let outer = base.join("outer");
        make_repo(&outer, "main");
        let inner = outer.join("vendor/inner");
        make_repo(&inner, "dev");
        let git = detect(&inner).unwrap();
        assert_eq!(git.group_label, "dev");
        assert_ne!(git.common_dir, detect(&outer).unwrap().common_dir);
        let _ = std::fs::remove_dir_all(&base);
    }
}
