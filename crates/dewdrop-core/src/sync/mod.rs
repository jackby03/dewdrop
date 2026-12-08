//! Optional Git synchronization with a user-owned repository.
//!
//! Dewdrop does not host anything: it treats GitHub and GitLab as plain Git
//! remotes and uses the system `git` binary. That keeps the project honest about
//! credentials (they stay in the user's credential helper or SSH agent, never in
//! the library or the configuration file) and works with any other Git host too.
//!
//! Safety rules implemented here:
//!
//! * no `--force` and no `-X ours/theirs`: divergent histories are merged, and a
//!   merge that conflicts is **aborted** and reported, leaving local files
//!   untouched;
//! * a failed fetch (offline) keeps the local commit queued, so nothing is lost;
//! * `.gitignore` is generated with a marked block to exclude local artifacts,
//!   HTML snapshots (when disabled) and the articles the user excluded.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

use crate::config::validate_remote;
use crate::error::{Error, Result};
use crate::fsutil;
use crate::library::{ARTICLES_DIR, ARTIFACTS_DIR, Library, ORIGINAL_HTML_FILE};
use crate::time;

/// Marker used to delimit the generated `.gitignore` block.
pub const IGNORE_MARKER: &str = "# dewdrop-sync";
/// Marker written before the Dewdrop rename. Existing blocks are still
/// recognised so the file is rewritten instead of duplicated.
const LEGACY_IGNORE_MARKER: &str = "# open-pocket-sync";
/// Local synchronization state (never committed).
pub const STATE_FILE: &str = "sync-state.json";
/// Email used when the user has no Git identity configured.
const FALLBACK_EMAIL: &str = "dewdrop@localhost";

/// Persisted synchronization state, shown by the UI while offline.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncState {
    pub last_attempt_at: Option<String>,
    pub last_success_at: Option<String>,
    pub last_error: Option<String>,
    pub ahead: usize,
    pub behind: usize,
}

/// Snapshot of everything the UI needs to render the sync panel.
#[derive(Debug, Clone, Default)]
pub struct SyncStatus {
    pub git_available: bool,
    pub git_version: Option<String>,
    pub is_repo: bool,
    pub has_remote: bool,
    pub remote: Option<String>,
    pub branch: String,
    /// Uncommitted changes in the working tree.
    pub pending_changes: usize,
    /// Commits not yet pushed (last time we could reach the remote).
    pub ahead: usize,
    /// Commits not yet pulled (last time we could reach the remote).
    pub behind: usize,
    /// Files with merge conflicts.
    pub conflicts: Vec<String>,
    pub last_attempt_at: Option<String>,
    pub last_success_at: Option<String>,
    pub last_error: Option<String>,
}

impl SyncStatus {
    /// Whether a synchronization can be attempted right now.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.git_available && self.is_repo && self.has_remote && self.conflicts.is_empty()
    }

    /// One-line description for the status bar.
    #[must_use]
    pub fn summary(&self) -> String {
        if !self.git_available {
            return "Git no disponible".to_string();
        }
        if !self.has_remote {
            return "Sin remoto configurado".to_string();
        }
        if !self.conflicts.is_empty() {
            return format!("{} conflicto(s) pendientes", self.conflicts.len());
        }
        if !self.is_repo {
            return "Sin repositorio local (se creará al sincronizar)".to_string();
        }
        if self.pending_changes > 0 {
            return format!("{} cambio(s) sin sincronizar", self.pending_changes);
        }
        if self.ahead > 0 {
            return format!("{} commit(s) sin subir", self.ahead);
        }
        if self.behind > 0 {
            return format!("{} commit(s) por descargar", self.behind);
        }
        if self.last_error.is_some() {
            return "El último intento falló".to_string();
        }
        "Al día".to_string()
    }
}

/// Result of one synchronization attempt.
#[derive(Debug, Clone, Default)]
pub struct SyncOutcome {
    pub committed: bool,
    pub commit_message: Option<String>,
    pub pulled: bool,
    pub pushed: bool,
    pub offline: bool,
    pub conflicts: Vec<String>,
    pub message: String,
    pub status: SyncStatus,
}

/// Git operations on one library directory.
#[derive(Debug, Clone)]
pub struct GitSync {
    root: PathBuf,
    remote: Option<String>,
    branch: String,
    include_original_html: bool,
    exclude_ids: Vec<String>,
}

impl GitSync {
    /// Build a handle for `library` using the synchronization settings.
    #[must_use]
    pub fn new(library: &Library, settings: &crate::config::SyncConfig) -> Self {
        Self {
            root: library.root().to_path_buf(),
            remote: settings.remote_url().map(crate::config::normalize_remote),
            branch: settings.branch.clone(),
            include_original_html: settings.include_original_html,
            exclude_ids: settings.exclude_ids.clone(),
        }
    }

    /// Library directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Version reported by `git --version`, when Git is installed.
    #[must_use]
    pub fn git_version() -> Option<String> {
        let output = Command::new("git")
            .arg("--version")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!version.is_empty()).then_some(version)
    }

    /// Current status without touching the network.
    #[must_use]
    pub fn status(&self) -> SyncStatus {
        let state = self.read_state().unwrap_or_default();
        let version = Self::git_version();
        let mut status = SyncStatus {
            git_available: version.is_some(),
            git_version: version,
            is_repo: self.root.join(".git").exists(),
            has_remote: self.remote.is_some(),
            remote: self.remote.clone(),
            branch: self.branch.clone(),
            last_attempt_at: state.last_attempt_at,
            last_success_at: state.last_success_at,
            last_error: state.last_error,
            ahead: state.ahead,
            behind: state.behind,
            ..SyncStatus::default()
        };
        if status.git_available && status.is_repo {
            status.pending_changes = self.pending_changes().unwrap_or_default();
            status.conflicts = self.conflicts().unwrap_or_default();
        }
        status
    }

    /// Run a full synchronization: stage, commit, fetch, merge, push.
    ///
    /// Network failures are reported in [`SyncOutcome::offline`] instead of
    /// failing the whole operation: the local commit stays queued.
    pub fn sync(&mut self) -> Result<SyncOutcome> {
        let setup = self.prepare()?;
        let mut outcome = SyncOutcome {
            commit_message: setup,
            ..SyncOutcome::default()
        };

        if let Some(message) = outcome.commit_message.clone() {
            self.git(&["commit", "--no-gpg-sign", "-m", message.as_str()])?;
            outcome.committed = true;
        }

        let Some(remote) = self.remote.clone() else {
            outcome.message = "No hay remoto configurado".to_string();
            outcome.status = self.status();
            return Ok(outcome);
        };
        validate_remote(&remote)?;

        if let Err(err) = self.ensure_remote(&remote) {
            outcome.message = err.to_string();
            outcome.status = self.status();
            return Ok(outcome);
        }

        self.ensure_identity()?;

        let branch = self.branch.clone();
        let remote_ref = format!("origin/{branch}");

        // Fetch: if this fails we are offline, but the commit is already safe.
        // No refspec on purpose: a brand new remote has no branch yet and that
        // is not an offline situation.
        if let Err(err) = self.git(&["fetch", "--prune", "origin"]) {
            outcome.offline = true;
            outcome.message = format!(
                "Sin conexión con el remoto; los cambios quedan pendientes. ({})",
                err.message()
            );
            outcome.status = self.status();
            self.write_state(&outcome, Some(err.message()))?;
            return Ok(outcome);
        }

        let has_remote_branch = self
            .git_output(&["rev-parse", "--verify", "--quiet", remote_ref.as_str()])
            .is_ok_and(|output| output.status.success());

        if has_remote_branch {
            let behind = self.count(&format!("HEAD..{remote_ref}")).unwrap_or(0);
            if behind > 0 {
                match self.merge_remote(&remote_ref) {
                    Ok(()) => outcome.pulled = true,
                    Err(Error::SyncConflict { paths }) => {
                        outcome.conflicts = paths
                            .split(", ")
                            .map(str::to_string)
                            .filter(|path| !path.is_empty())
                            .collect();
                        outcome.message = format!(
                            "Hay cambios en el remoto que chocan con los locales. No se ha \
                             sobrescrito nada; resuelve los conflictos a mano. Archivos: {paths}"
                        );
                        outcome.status = self.status();
                        self.write_state(&outcome, Some("conflicto de sincronización".into()))?;
                        return Ok(outcome);
                    }
                    Err(err) => {
                        outcome.message = err.message();
                        outcome.status = self.status();
                        self.write_state(&outcome, Some(err.message()))?;
                        return Ok(outcome);
                    }
                }
            }
        }

        let push_ref = format!("HEAD:{branch}");
        if let Err(err) = self.git(&["push", "--set-upstream", "origin", push_ref.as_str()]) {
            outcome.message = format!(
                "No se pudo subir: {}. Los cambios están confirmados localmente.",
                err.message()
            );
            outcome.status = self.status();
            self.write_state(&outcome, Some(err.message()))?;
            return Ok(outcome);
        }

        outcome.pushed = true;
        outcome.status = self.status();
        outcome.message = if outcome.committed || outcome.pulled || outcome.pushed {
            "Biblioteca sincronizada".to_string()
        } else {
            "Sin cambios que sincronizar".to_string()
        };
        self.write_state(&outcome, None)?;
        Ok(outcome)
    }

    /// Make sure the directory is a repository, the ignore rules are current and
    /// everything is staged. Returns the commit message when there is something
    /// to commit.
    fn prepare(&self) -> Result<Option<String>> {
        if !self.root.is_dir() {
            return Err(Error::NotALibrary {
                path: self.root.clone(),
            });
        }
        if Self::git_version().is_none() {
            return Err(Error::GitUnavailable(
                "instala Git y asegúrate de que `git` está en el PATH".into(),
            ));
        }
        if !self.root.join(".git").exists() {
            let head_ref = format!("refs/heads/{}", self.branch);
            self.git(&["init"])?;
            self.git(&["symbolic-ref", "HEAD", head_ref.as_str()])?;
            // Keep the working tree byte-stable across operating systems.
            let _ = self.git(&["config", "core.autocrlf", "false"]);
            let _ = self.git(&["config", "commit.gpgsign", "false"]);
        }
        self.ensure_identity()?;
        self.write_ignore_rules()?;
        self.untrack_excluded()?;
        self.git(&["add", "--all"])?;

        let staged = self.git(&["diff", "--cached", "--name-only"])?;
        if staged.trim().is_empty() {
            return Ok(None);
        }
        let count = staged
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count();
        Ok(Some(format!(
            "Dewdrop: {count} archivo(s) actualizados ({})",
            time::now_rfc3339()
        )))
    }

    fn ensure_remote(&self, remote: &str) -> Result<()> {
        let current = self
            .git_output(&["remote", "get-url", "origin"])
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());

        match current {
            Some(url) if url == remote => Ok(()),
            Some(_) => {
                self.git(&["remote", "set-url", "origin", remote])?;
                Ok(())
            }
            None => {
                self.git(&["remote", "add", "origin", remote])?;
                Ok(())
            }
        }
    }

    fn ensure_identity(&self) -> Result<()> {
        let email = self
            .git_output(&["config", "--get", "user.email"])
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
        if email.is_none_or(|email| email.is_empty()) {
            self.git(&["config", "user.email", FALLBACK_EMAIL])?;
        }
        let name = self
            .git_output(&["config", "--get", "user.name"])
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
        if name.is_none_or(|name| name.is_empty()) {
            self.git(&["config", "user.name", "Dewdrop"])?;
        }
        Ok(())
    }

    /// Rewrite the generated block of `.gitignore`.
    fn write_ignore_rules(&self) -> Result<()> {
        let path = self.root.join(".gitignore");
        let existing = std::fs::read_to_string(&path).unwrap_or_default();
        let user_part: String =
            if existing.contains(IGNORE_MARKER) || existing.contains(LEGACY_IGNORE_MARKER) {
                let mut kept = String::new();
                let mut inside = false;
                for line in existing.lines() {
                    if line.trim() == IGNORE_MARKER || line.trim() == LEGACY_IGNORE_MARKER {
                        inside = !inside;
                        continue;
                    }
                    if !inside {
                        kept.push_str(line);
                        kept.push('\n');
                    }
                }
                kept
            } else {
                existing.clone()
            };

        let mut block = String::new();
        block.push_str(IGNORE_MARKER);
        block.push('\n');
        block.push_str("# Bloque gestionado por Dewdrop; se reescribe en cada sincronización.\n");
        block.push_str(&format!("{ARTIFACTS_DIR}/\n"));
        if !self.include_original_html {
            block.push_str(&format!("{ARTICLES_DIR}/*/{ORIGINAL_HTML_FILE}\n"));
        }
        for id in &self.exclude_ids {
            block.push_str(&format!("{ARTICLES_DIR}/{id}/\n"));
        }
        block.push_str(IGNORE_MARKER);
        block.push('\n');

        let mut contents = String::new();
        let trimmed_user = user_part.trim_end();
        if !trimmed_user.is_empty() {
            contents.push_str(trimmed_user);
            contents.push_str("\n\n");
        }
        contents.push_str(&block);
        if contents != existing {
            fsutil::write_atomic(&path, contents)?;
        }
        Ok(())
    }

    /// Stop tracking files that are now excluded (they stay on disk).
    fn untrack_excluded(&self) -> Result<()> {
        let mut paths: Vec<String> = Vec::new();
        if !self.include_original_html {
            paths.push(format!("{ARTICLES_DIR}/*/{ORIGINAL_HTML_FILE}"));
        }
        for id in &self.exclude_ids {
            paths.push(format!("{ARTICLES_DIR}/{id}"));
        }
        for path in paths {
            let _ = self.git(&[
                "rm",
                "-r",
                "--cached",
                "--ignore-unmatch",
                "--quiet",
                "--",
                &path,
            ]);
        }
        Ok(())
    }

    fn merge_remote(&self, remote_ref: &str) -> Result<()> {
        match self.git(&[
            "merge",
            "--no-edit",
            "--no-gpg-sign",
            "--allow-unrelated-histories",
            remote_ref,
        ]) {
            Ok(_) => Ok(()),
            Err(err) => {
                let conflicts = self.conflicts().unwrap_or_default();
                let _ = self.git(&["merge", "--abort"]);
                if conflicts.is_empty() {
                    return Err(err);
                }
                Err(Error::SyncConflict {
                    paths: conflicts.join(", "),
                })
            }
        }
    }

    fn pending_changes(&self) -> Result<usize> {
        let output = self.git(&["status", "--porcelain"])?;
        Ok(output
            .lines()
            .filter(|line| !line.trim().is_empty())
            .count())
    }

    fn conflicts(&self) -> Result<Vec<String>> {
        let output = self.git(&["diff", "--name-only", "--diff-filter=U"])?;
        Ok(output
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect())
    }

    fn count(&self, range: &str) -> Result<usize> {
        let output = self.git(&["rev-list", "--count", range])?;
        Ok(output.trim().parse::<usize>().unwrap_or(0))
    }

    fn state_path(&self) -> PathBuf {
        self.root.join(ARTIFACTS_DIR).join(STATE_FILE)
    }

    fn read_state(&self) -> Result<SyncState> {
        let path = self.state_path();
        if !path.is_file() {
            return Ok(SyncState::default());
        }
        fsutil::read_json(&path)
    }

    fn write_state(&self, outcome: &SyncOutcome, error: Option<String>) -> Result<()> {
        let previous = self.read_state().unwrap_or_default();
        let now = time::now_rfc3339();
        let state = SyncState {
            last_attempt_at: Some(now.clone()),
            last_success_at: if error.is_none() && !outcome.offline {
                Some(now)
            } else {
                previous.last_success_at
            },
            last_error: error,
            ahead: outcome.status.ahead,
            behind: outcome.status.behind,
        };
        fsutil::write_json_pretty(&self.state_path(), &state)
    }

    fn git_output(&self, args: &[&str]) -> Result<std::process::Output> {
        let mut command = Command::new("git");
        command
            .current_dir(&self.root)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GCM_INTERACTIVE", "never")
            .env("GIT_PAGER", "cat")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
            .output()
            .map_err(|err| Error::GitUnavailable(err.to_string()))
    }

    fn git(&self, args: &[&str]) -> Result<String> {
        let output = self.git_output(args)?;
        if !output.status.success() {
            return Err(Error::Git {
                command: format!("git {}", args.join(" ")),
                status: output
                    .status
                    .code()
                    .map_or_else(|| "señal".to_string(), |code| code.to_string()),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

impl Error {
    /// Short, human message used inside composed synchronization messages.
    fn message(&self) -> String {
        self.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SyncConfig;
    use crate::model::Article;

    fn git_available() -> bool {
        GitSync::git_version().is_some()
    }

    fn run_git(dir: &Path, args: &[&str]) {
        let output = Command::new("git")
            .current_dir(dir)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .expect("git debe ejecutarse");
        assert!(
            output.status.success(),
            "git {:?} falló: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    struct Rig {
        _dir: tempfile::TempDir,
        remote: PathBuf,
        library_a: Library,
        settings: SyncConfig,
    }

    fn rig() -> Option<Rig> {
        if !git_available() {
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("remote.git");
        std::fs::create_dir_all(&remote).unwrap();
        run_git(&remote, &["init", "--bare", "--initial-branch=main"]);

        let settings = SyncConfig {
            remote: Some(remote.to_string_lossy().into_owned()),
            branch: "main".into(),
            ..SyncConfig::default()
        };

        let library_a = Library::create(dir.path().join("library-a")).unwrap();
        Some(Rig {
            _dir: dir,
            remote,
            library_a,
            settings,
        })
    }

    fn add_article(library: &Library, title: &str, body: &str) -> Article {
        let mut article = Article::new(format!("https://example.com/{title}"), title);
        library.save_article(&mut article, body, None).unwrap();
        article
    }

    #[test]
    fn first_sync_creates_repo_and_pushes() {
        let Some(rig) = rig() else { return };
        add_article(&rig.library_a, "hola", "cuerpo");
        let mut sync = GitSync::new(&rig.library_a, &rig.settings);

        let outcome = sync.sync().unwrap();
        assert!(outcome.committed, "{}", outcome.message);
        assert!(outcome.pushed, "{}", outcome.message);
        assert!(!outcome.offline);

        // The bare repository now has a main branch with our article.
        let listing = Command::new("git")
            .current_dir(&rig.remote)
            .args(["ls-tree", "-r", "--name-only", "main"])
            .output()
            .unwrap();
        let files = String::from_utf8_lossy(&listing.stdout);
        assert!(files.contains("library.json"), "{files}");
        assert!(files.contains("article.json"), "{files}");
        assert!(files.contains("content.md"), "{files}");
        assert!(!files.contains(ARTIFACTS_DIR));

        let status = sync.status();
        assert!(status.is_repo);
        assert_eq!(status.pending_changes, 0);
        assert!(status.last_success_at.is_some());
    }

    #[test]
    fn second_device_pulls_and_pushes() {
        let Some(rig) = rig() else { return };
        add_article(&rig.library_a, "hola", "cuerpo");
        GitSync::new(&rig.library_a, &rig.settings).sync().unwrap();

        // Device B starts by cloning the remote into a fresh directory.
        run_git(
            rig._dir.path(),
            &["clone", &rig.remote.to_string_lossy(), "device-b"],
        );
        let device_b = Library::open(rig._dir.path().join("device-b")).unwrap();

        let pulled = GitSync::new(&device_b, &rig.settings).sync().unwrap();
        assert!(pulled.conflicts.is_empty(), "{}", pulled.message);

        add_article(&device_b, "nuevo", "otro cuerpo");
        let pushed = GitSync::new(&device_b, &rig.settings).sync().unwrap();
        assert!(pushed.pushed, "{}", pushed.message);

        // A pulls it on the next synchronization.
        let mut sync_a = GitSync::new(&rig.library_a, &rig.settings);
        let pulled_a = sync_a.sync().unwrap();
        assert!(pulled_a.pulled, "{}", pulled_a.message);
        assert!(rig.library_a.list().iter().any(|a| a.title == "nuevo"));
    }

    #[test]
    fn conflicting_changes_are_reported_not_overwritten() {
        let Some(rig) = rig() else { return };
        let article = add_article(&rig.library_a, "conflicto", "cuerpo original");
        GitSync::new(&rig.library_a, &rig.settings).sync().unwrap();

        // Device B gets a copy of the repository.
        run_git(
            rig._dir.path(),
            &["clone", &rig.remote.to_string_lossy(), "device-b"],
        );
        let device_b = Library::open(rig._dir.path().join("device-b")).unwrap();

        // Both devices edit the same metadata field differently.
        let mut meta_a = rig.library_a.load_meta(&article.id).unwrap();
        meta_a.notes = "versión de A".into();
        rig.library_a.save_metadata(&mut meta_a).unwrap();
        GitSync::new(&rig.library_a, &rig.settings).sync().unwrap();

        let mut meta_b = device_b.load_meta(&article.id).unwrap();
        meta_b.notes = "versión de B, distinta".into();
        device_b.save_metadata(&mut meta_b).unwrap();

        let outcome = GitSync::new(&device_b, &rig.settings).sync().unwrap();
        assert!(!outcome.conflicts.is_empty(), "{}", outcome.message);
        assert!(outcome.message.contains("No se ha sobrescrito"));

        // Local file still holds B's version, and the merge was aborted.
        let after = device_b.load_meta(&article.id).unwrap();
        assert_eq!(after.notes, "versión de B, distinta");
        let status = GitSync::new(&device_b, &rig.settings).status();
        assert!(
            status.conflicts.is_empty(),
            "merge should have been aborted"
        );
    }

    #[test]
    fn offline_sync_keeps_the_commit_queued() {
        let Some(rig) = rig() else { return };
        add_article(&rig.library_a, "offline", "cuerpo");
        let mut settings = rig.settings.clone();
        settings.remote = Some(
            rig._dir
                .path()
                .join("no-existe")
                .to_string_lossy()
                .into_owned(),
        );
        let mut sync = GitSync::new(&rig.library_a, &settings);
        let outcome = sync.sync().unwrap();
        assert!(outcome.offline, "{}", outcome.message);
        assert!(outcome.committed);
        let status = sync.status();
        assert!(
            status.pending_changes == 0,
            "commit should have cleaned the tree"
        );
        assert!(status.last_error.is_some());
    }

    #[test]
    fn excluded_articles_and_html_are_not_tracked() {
        let Some(rig) = rig() else { return };
        let kept = add_article(&rig.library_a, "visible", "cuerpo");
        let mut excluded = Article::new("https://example.com/privado", "Privado");
        rig.library_a
            .save_article(&mut excluded, "cuerpo privado", None)
            .unwrap();
        // An HTML snapshot in another article must be ignored too.
        let mut with_html = Article::new("https://example.com/html", "Con HTML");
        rig.library_a
            .save_article(&mut with_html, "cuerpo", Some("<html>secreto</html>"))
            .unwrap();

        let settings = SyncConfig {
            exclude_ids: vec![excluded.id.clone()],
            include_original_html: false,
            ..rig.settings.clone()
        };
        let mut sync = GitSync::new(&rig.library_a, &settings);
        let outcome = sync.sync().unwrap();
        assert!(outcome.pushed, "{}", outcome.message);

        let listing = Command::new("git")
            .current_dir(&rig.remote)
            .args(["ls-tree", "-r", "--name-only", "main"])
            .output()
            .unwrap();
        let files = String::from_utf8_lossy(&listing.stdout).to_string();
        assert!(files.contains(&kept.id));
        assert!(!files.contains(&excluded.id), "{files}");
        assert!(!files.contains(ORIGINAL_HTML_FILE), "{files}");
        // The excluded article is still on disk.
        assert!(rig.library_a.exists(&excluded.id));
    }

    #[test]
    fn missing_remote_is_reported_without_touching_files() {
        let Some(rig) = rig() else { return };
        add_article(&rig.library_a, "sin-remoto", "cuerpo");
        let settings = SyncConfig {
            remote: None,
            ..rig.settings.clone()
        };
        let mut sync = GitSync::new(&rig.library_a, &settings);
        let outcome = sync.sync().unwrap();
        assert!(outcome.message.contains("No hay remoto"));
        assert!(outcome.committed);
    }

    #[test]
    fn ignore_block_is_preserved_on_repeated_syncs() {
        let Some(rig) = rig() else { return };
        // A user-supplied line must survive.
        std::fs::write(rig.library_a.root().join(".gitignore"), "*.tmp\n").unwrap();
        let sync = GitSync::new(&rig.library_a, &rig.settings);
        sync.write_ignore_rules().unwrap();
        sync.write_ignore_rules().unwrap();
        let contents = std::fs::read_to_string(rig.library_a.root().join(".gitignore")).unwrap();
        assert!(contents.contains("*.tmp"));
        assert_eq!(contents.matches(IGNORE_MARKER).count(), 2);
    }

    #[test]
    fn credentials_in_remote_are_rejected() {
        assert!(crate::config::validate_remote("https://user:secret@github.com/a/b.git").is_err());
    }
}
