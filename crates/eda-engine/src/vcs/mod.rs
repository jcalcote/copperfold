//! Project-scoped Git operations. All paths are relative to the manifest directory.
use anyhow::{Context, Result, bail, ensure};
use eda_model::ProjectState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
pub mod compare;
mod revisions;
const IGNORE: &str = ".eda/\n/History/*~(*).*.Zip\n/History/**/*~(*).*.Zip\n/outputs/\n/releases/\n.eda-output-*/\n*.swp\n*~\n";
const ATTR: &str = "*.cfsch binary\n*.cfpcb binary\n*.cfschlib binary\n*.cfpcblib binary\n*.cfproj text eol=lf\n*.cfoutjob text eol=lf\n*.cfsim text eol=lf\n*.edasch binary\n*.edapcb binary\n*.edaschlib binary\n*.edapcblib binary\n*.edaproj text eol=lf\n*.edaoutjob text eol=lf\n*.edasim text eol=lf\n";
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Status {
    pub root: String,
    pub branch: String,
    pub head: String,
    pub files: BTreeMap<String, String>,
    /// Managed paths present in Git’s index. Separate from commit candidates.
    #[serde(default)]
    pub tracked: BTreeSet<String>,
    pub branches: Vec<String>,
    pub remotes: Vec<String>,
    pub tags: Vec<String>,
    pub history: Vec<(String, String)>,
    pub changed_on_disk: bool,
    #[serde(default)]
    pub reload: ReloadReview,
    pub stamp: String,
    pub upstream: String,
    #[serde(default)]
    pub tracking: String,
    #[serde(default)]
    pub push_targets: BTreeMap<String, String>,
    #[serde(default)]
    pub remote_heads: BTreeMap<String, String>,
    #[serde(default)]
    pub ignored: BTreeSet<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ReloadReview {
    pub stamp: String,
    pub dirty: bool,
    pub history: bool,
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Action {
    Status,
    Init,
    Commit(String),
    Reload,
    ReviewedReload {
        automatic: bool,
        review: ReloadReview,
    },
    Compare(String),
    Restore(String),
    Branch(String),
    Switch(String),
    Tag(String),
    Fetch(String),
    FastForward(String),
    Push(String),
    Release {
        tag: String,
        destination: PathBuf,
    },
    Resolve {
        path: String,
        theirs: bool,
    },
    MergePreview(String),
    ApplyMerge(String),
}
#[derive(Default, Serialize, Deserialize)]
pub struct Report {
    pub status: Status,
    pub message: String,
    pub comparison: Option<compare::Diff>,
    pub reloaded: bool,
}
pub fn files(state: &ProjectState, path: &Path) -> Result<BTreeSet<String>> {
    let mut set = BTreeSet::from([path
        .file_name()
        .and_then(|s| s.to_str())
        .context("Missing project filename")?
        .to_string()]);
    for d in &state.manifest.documents {
        let name = d.path.replace('\\', "/");
        safe(&name)?;
        set.insert(name);
    }
    Ok(set)
}
fn safe(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && !name.contains(['\\', '\0', ':'])
            && name.split('/').all(|s| !s.is_empty()
                && !matches!(s, "." | "..")
                && !s.eq_ignore_ascii_case(".git")
                && !s.eq_ignore_ascii_case(".eda")),
        "Unsafe project path {name}"
    );
    Ok(())
}
pub fn fingerprint(path: &Path, state: &ProjectState) -> Result<String> {
    digest(
        path.parent().context("Missing project directory")?,
        files(state, path)?,
    )
}
fn digest(dir: &Path, names: BTreeSet<String>) -> Result<String> {
    reviewed_digest(dir, names, &BTreeMap::new())
}
/// Predict the post-publication stamp using staged bytes for changed files.
/// Unchanged peers use the same paths and byte order as the live disk guard.
pub fn reviewed_digest(
    dir: &Path,
    names: BTreeSet<String>,
    replacements: &BTreeMap<&str, &[u8]>,
) -> Result<String> {
    let mut h = Sha256::new();
    for n in names {
        h.update(n.as_bytes());
        h.update([0]);
        if let Some(bytes) = replacements.get(n.as_str()) {
            h.update([1]);
            h.update(bytes);
            continue;
        }
        let path = dir.join(n);
        match fs::File::open(&path) {
            Ok(mut f) => {
                h.update([1]);
                std::io::copy(&mut f, &mut h)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => h.update([0]),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(format!("{:x}", h.finalize()))
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingVersion {
    pub head: String,
    pub committed: String,
    pub staged: String,
    pub bytes: Vec<u8>,
}
pub struct Repo<'a> {
    path: &'a Path,
    dir: &'a Path,
}
impl<'a> Repo<'a> {
    pub fn new(path: &'a Path) -> Self {
        Self {
            path,
            dir: path.parent().unwrap_or(Path::new(".")),
        }
    }
    fn raw(&self, args: &[&str]) -> Result<Vec<u8>> {
        let mut c = Command::new("git");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000);
        }
        for k in [
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
            "GIT_COMMON_DIR",
            "GIT_PREFIX",
        ] {
            c.env_remove(k);
        }
        // check-ignore accepts literal file names and rejects pathspec magic.
        let checking = args.first() == Some(&"check-ignore");
        if !checking {
            c.arg("--literal-pathspecs");
        }
        if matches!(
            args.first(),
            Some(&("cat-file" | "ls-tree" | "log" | "diff-tree"))
        ) {
            c.env("GIT_NO_LAZY_FETCH", "1")
                .env("GIT_ALLOW_PROTOCOL", "");
        }
        let out = c
            .current_dir(self.dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_MERGE_AUTOEDIT", "no")
            .args([
                "--no-pager",
                "-c",
                "color.ui=false",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "maintenance.auto=false",
            ])
            .args(args)
            .stdin(Stdio::null())
            .output()
            .context("Install Git and put it on PATH")?;
        if checking && out.status.code() == Some(1) {
            return Ok(Vec::new());
        }
        if !out.status.success() {
            let error = String::from_utf8_lossy(&out.stderr);
            bail!("git {} failed · {}", args[0], error.trim())
        }
        Ok(out.stdout)
    }
    fn git(&self, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8(self.raw(args)?)?
            .trim_end_matches(['\n', '\r'])
            .to_string())
    }
    pub fn missing_version(&self, name: &str) -> Result<MissingVersion> {
        safe(name)?;
        let head = self.git(&["rev-parse", "--verify", "HEAD"])?;
        let entries = self.git(&["ls-files", "--stage", "-z", "--", name])?;
        let entry = entries
            .strip_suffix(char::from(0))
            .context("Untracked or staged deletion")?;
        let (info, path) = entry.split_once('\t').context("Missing index entry")?;
        let mut fields = info.split_whitespace();
        ensure!(
            path == name && matches!(fields.next(), Some("100644" | "100755")),
            "Conflict, link or ambiguous Git path"
        );
        let staged = fields.next().context("Missing Git object")?.to_owned();
        ensure!(fields.next() == Some("0"), "Resolve the Git conflict first");
        let committed = self
            .git(&["rev-parse", "--verify", &format!("{head}:./{name}")])
            .unwrap_or_default();
        let bytes = self.raw(&["cat-file", "blob", &staged])?;
        Ok(MissingVersion {
            head,
            committed,
            staged,
            bytes,
        })
    }
    pub fn exists(&self) -> bool {
        self.dir.ancestors().any(|p| p.join(".git").exists())
    }
    /// Literal pathspecs do not fold case in the index, even with
    /// core.ignorecase. Check the directory listing, including deleted
    /// working files and paths removed or renamed in the index.
    pub fn check_destination(&self, new: &str, source: Option<&str>) -> Result<()> {
        if !self.exists() {
            return Ok(());
        }
        safe(new)?;
        let folded = self
            .git(&["config", "--bool", "core.ignorecase"])
            .as_deref()
            .ok()
            == Some("true");
        ensure!(
            !folded || !source.is_some_and(|old| old.eq_ignore_ascii_case(new)),
            "This Git repository ignores case. Rename through a distinct name and commit each step."
        );
        for listing in [
            self.raw(&["ls-files", "-z", "--", "."])?,
            self.raw(&[
                "diff",
                "--cached",
                "--no-renames",
                "--relative",
                "--name-only",
                "-z",
                "--",
                ".",
            ])?,
        ] {
            for entry in listing.split(|b| *b == 0) {
                let own = source.is_some_and(|old| old.as_bytes() == entry && old != new);
                ensure!(
                    own || !entry.eq_ignore_ascii_case(new.as_bytes()),
                    "Destination {new} already tracked or staged by Git. Restore or commit its deletion first."
                );
            }
        }
        Ok(())
    }
    pub fn check_rename(&self, old: &str, new: &str) -> Result<()> {
        if !self.exists() {
            return Ok(());
        }
        safe(old)?;
        safe(new)?;
        let name = self
            .path
            .file_name()
            .and_then(|s| s.to_str())
            .context("Missing project filename")?;
        // Keep staged edits intact. Git detects an ordinary unstaged move at commit.
        ensure!(
            self.git(&[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--",
                old,
                new,
                name
            ])?
            .is_empty(),
            "Commit or unstage pending changes to these files before renaming"
        );
        self.check_destination(new, Some(old))?;
        if !self.git(&["ls-files", "-z", "--", old])?.is_empty()
            || self.raw(&["check-ignore", "--", old])?.is_empty()
        {
            ensure!(
                self.raw(&["check-ignore", "--", new])?.is_empty(),
                "Git ignores the new filename"
            );
        }
        Ok(())
    }
    pub fn init(&self) -> Result<()> {
        if !self.exists() {
            self.git(&["init", "-b", "main"])?;
        }
        self.git(&["rev-parse", "--show-toplevel"])?;
        for (n, s) in [(".gitignore", IGNORE), (".gitattributes", ATTR)] {
            use std::io::Write;
            match fs::File::create_new(self.dir.join(n)) {
                Ok(mut f) => f.write_all(s.as_bytes())?,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }
    fn prefix(&self) -> Result<String> {
        self.git(&["rev-parse", "--show-prefix"])
    }
    fn head(&self) -> String {
        self.git(&["rev-parse", "--verify", "HEAD"])
            .unwrap_or_default()
    }
    // HEAD still names the original manifest after any number of unstaged
    // moves. Only a unique, missing predecessor may enter commit scope.
    fn original(&self, state: &ProjectState) -> Result<Option<(String, eda_model::Manifest)>> {
        if self.head().is_empty() {
            return Ok(None);
        }
        let found = self.manifest_at("HEAD", state)?;
        if let Some((name, _)) = &found {
            ensure!(
                self.path.file_name() == Some(std::ffi::OsStr::new(name))
                    || !self.dir.join(name).try_exists()?,
                "Ambiguous Git manifest lineage · another file exists at {name}"
            );
        }
        Ok(found)
    }
    fn manifest_at(
        &self,
        commit: &str,
        state: &ProjectState,
    ) -> Result<Option<(String, eda_model::Manifest)>> {
        let mut found = None;
        for name in self
            .git(&["ls-tree", "--name-only", "-z", commit, "--", "."])?
            .split_terminator('\0')
            .filter(|n| eda_format::native::PROJECT.accepts(n) && !n.contains('/'))
        {
            safe(name)?;
            let Ok(text) = self
                .blob(commit, name)
                .and_then(|b| Ok(String::from_utf8(b)?))
            else {
                continue;
            };
            let Ok(m) = eda_format::manifest::parse_project(&text) else {
                continue;
            };
            if m.id != state.manifest.id {
                continue;
            }
            ensure!(
                found.is_none(),
                "Ambiguous Git manifest lineage · resolve duplicate project IDs before committing or renaming"
            );
            found = Some((name.to_owned(), m));
        }
        Ok(found)
    }
    pub fn check_lineage(&self, state: &ProjectState) -> Result<()> {
        if self.exists()
            && let Some((original, _)) = self.original(state)?
        {
            ensure!(
                self.git(&["diff", "--cached", "--name-only", "-z", "--", &original])?
                    .is_empty(),
                "Commit or unstage the original project file first"
            );
        }
        Ok(())
    }
    fn managed(&self, state: &ProjectState) -> Result<(BTreeSet<String>, BTreeSet<String>)> {
        let mut paths = files(state, self.path)?;
        for name in state.manifest.attachments.values() {
            safe(name)?;
            paths.insert(name.clone());
        }
        if let Some((name, old)) = self.original(state)? {
            paths.insert(name);
            for name in old.attachments.into_values() {
                safe(&name)?;
                paths.insert(name);
            }
            for doc in old.documents {
                safe(&doc.path)?;
                paths.insert(doc.path);
            }
        }
        for name in [".gitignore", ".gitattributes"] {
            paths.insert(name.into());
        }
        for p in fs::read_dir(self.dir)? {
            let p = p?;
            if p.path()
                .extension()
                .is_some_and(|e| eda_format::native::SIMULATION.matches(e))
                && p.file_type()?.is_file()
            {
                paths.insert(
                    p.file_name()
                        .into_string()
                        .map_err(|_| anyhow::anyhow!("Invalid setup filename"))?,
                );
            }
        }
        if !self.head().is_empty() {
            for name in self
                .git(&["ls-tree", "--name-only", "-z", "HEAD", "--", "."])?
                .split_terminator('\0')
            {
                if !name.contains('/') && eda_format::native::SIMULATION.accepts(name) {
                    paths.insert(name.into());
                }
            }
        }
        // ls-files defaults to the current directory's prefix, unlike porcelain.
        let mut tracked = BTreeSet::new();
        for p in self
            .git(&["ls-files", "-z", "--", "."])?
            .split_terminator('\0')
        {
            if !p.contains('/') && eda_format::native::SIMULATION.accepts(p) {
                paths.insert(p.into());
            }
            if paths.contains(p) {
                tracked.insert(p.to_owned());
            }
        }
        paths.retain(|n| !eda_format::native::GROUP.accepts(n));
        for name in &paths {
            safe(name)?;
        }
        Ok((paths, tracked))
    }
    pub fn status(&self, state: &ProjectState) -> Result<Status> {
        if !self.exists() {
            return Ok(Status::default());
        }
        let root = self.git(&["rev-parse", "--show-toplevel"])?;
        let prefix = self.prefix()?;
        let head = self.head();
        let branch = self
            .git(&["symbolic-ref", "--quiet", "HEAD"])
            .unwrap_or_default()
            .strip_prefix("refs/heads/")
            .unwrap_or_default()
            .to_owned();
        let (managed, tracked) = self.managed(state)?;
        let mut files = BTreeMap::new();
        let raw = self.git(&[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--",
            ".",
        ])?;
        for item in raw.split_terminator('\0') {
            let name = item[3..]
                .strip_prefix(&prefix)
                .context("Unexpected Git path")?;
            if managed.contains(name) {
                ensure!(
                    files.insert(name.to_string(), item[..2].into()).is_none(),
                    "Partial staging for {name}. Unstage or restore it before reviewing"
                );
            }
        }
        let mut history = vec![];
        if !head.is_empty() {
            let mut args = vec![
                "log",
                "--branches",
                "HEAD",
                "--decorate=short",
                "-80",
                "--format=%H%x09%as  %an  %d %s",
                "--",
            ];
            args.extend(managed.iter().map(String::as_str));
            let log = self.git(&args)?;
            history = log
                .lines()
                .filter_map(|l| {
                    l.split_once('\t')
                        .map(|(a, b)| (a.to_string(), b.to_string()))
                })
                .collect();
        }
        let list = |args: &[&str]| -> Result<Vec<String>> {
            Ok(self.git(args)?.lines().map(String::from).collect())
        };
        let upstream = self
            .git(&["rev-parse", "--abbrev-ref", "@{upstream}"])
            .unwrap_or_default();
        let tracking = if upstream.is_empty() {
            "No upstream".into()
        } else {
            let counts =
                self.git(&["rev-list", "--left-right", "--count", "HEAD...@{upstream}"])?;
            match counts.split_once('\t').context("Invalid upstream counts")? {
                ("0", "0") => format!("{upstream} · up to date"),
                ("0", b) => format!("{upstream} · behind {b}"),
                (a, "0") => format!("{upstream} · ahead {a}"),
                (a, b) => format!("{upstream} · diverged · ahead {a}, behind {b}"),
            }
        };
        let remotes = list(&["remote"])?;
        let mut push_targets = BTreeMap::new();
        let mut remote_heads = BTreeMap::new();
        let mut hash = Sha256::new();
        for remote in &remotes {
            ensure!(!remote.starts_with('-'), "Invalid Git remote name");
            let urls = self.git(&["remote", "get-url", "--push", "--all", remote])?;
            let fetch = self.git(&["remote", "get-url", "--all", remote])?;
            hash.update(format!("{remote:?}{urls:?}{fetch:?}"));
            if !urls.is_empty() && !urls.contains(['\r', '\n']) {
                // Avoid exposing URL credentials in status or confirmations.
                let shown = if let Some((scheme, rest)) = urls.split_once("://")
                    && !scheme.eq_ignore_ascii_case("file")
                    && !scheme.contains(['/', '\\'])
                {
                    let rest = rest.split(['?', '#']).next().unwrap_or_default();
                    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
                    format!(
                        "{scheme}://{}{path}",
                        authority.rsplit('@').next().unwrap_or_default()
                    )
                } else {
                    urls.clone()
                };
                push_targets.insert(remote.clone(), shown);
            }
            if !branch.is_empty()
                && let Ok(id) = self.git(&[
                    "rev-parse",
                    "--verify",
                    &format!("refs/remotes/{remote}/{branch}"),
                ])
            {
                remote_heads.insert(remote.clone(), id);
            }
        }
        let ignored = managed
            .iter()
            .filter(|path| {
                !tracked.contains(*path)
                    && !files.contains_key(*path)
                    && self.dir.join(path).is_file()
            })
            .cloned()
            .collect();
        hash.update(format!("{root:?}{head:?}{branch:?}{files:?}{tracking:?}"));
        hash.update(self.raw(&["ls-files", "--stage", "-z", "--", "."])?);
        hash.update(self.raw(&[
            "for-each-ref",
            "--format=%(refname) %(objectname)",
            "refs/heads",
            "refs/tags",
            "refs/remotes",
        ])?);
        hash.update(digest(self.dir, managed)?);
        let stamp = format!("{:x}", hash.finalize());
        Ok(Status {
            root,
            branch,
            head,
            files,
            tracked,
            history,
            stamp,
            branches: list(&["branch", "--format=%(refname:lstrip=2)"])?,
            remotes,
            remote_heads,
            push_targets,
            ignored,
            upstream,
            tracking,
            tags: list(&["tag", "--list"])?,
            changed_on_disk: false,
            reload: Default::default(),
        })
    }
    fn commit(&self, state: &ProjectState, s: &Status, msg: &str) -> Result<String> {
        ensure!(!msg.trim().is_empty(), "Enter a commit message");
        ensure!(!s.files.is_empty(), "No project changes to commit");
        ensure!(
            !s.files
                .values()
                .any(|v| conflict(v) || (v != "??" && !v.contains(' '))),
            "Resolve conflicts or partial staging first"
        );
        ensure!(
            self.raw(&["ls-files", "--unmerged", "-z"])?.is_empty(),
            "Resolve repository conflicts first"
        );
        // commit --only takes working bytes even when the index says
        // deleted. Ignored survivors do not produce a second status row.
        for (name, code) in &s.files {
            if code.contains('D') {
                ensure!(
                    matches!(self.dir.join(name).symlink_metadata(), Err(e) if e.kind()==std::io::ErrorKind::NotFound),
                    "Reviewed deletion still exists on disk: {name}. Move the file or unstage the deletion."
                );
            }
        }
        for n in files(state, self.path)?
            .into_iter()
            .chain(state.manifest.attachments.values().cloned())
        {
            ensure!(
                self.dir.join(&n).is_file() && !self.dir.join(&n).is_symlink(),
                "Missing or linked document {n}"
            );
            ensure!(
                s.files.contains_key(&n)
                    || self.git(&["ls-files", "--error-unmatch", "--", &n]).is_ok(),
                "Required document is ignored: {n}"
            );
        }
        self.git(&["var", "GIT_AUTHOR_IDENT"])
            .context("Configure Git user.name and user.email before committing")?;
        let mut add = vec!["add", "--intent-to-add", "--"];
        for (n, code) in &s.files {
            if code == "??" {
                add.push(n)
            }
        }
        if add.len() > 3 {
            self.git(&add)?;
        }
        let mut args = vec!["commit", "--only", "-m", msg.trim(), "--"];
        args.extend(s.files.keys().map(String::as_str));
        if let Err(err) = self.git(&args) {
            if add.len() > 3 && self.head() == s.head {
                let mut reset = vec!["reset", "-q", "--"];
                reset.extend_from_slice(&add[3..]);
                self.git(&reset)
                    .context("Commit failed. Check Git index for intent-to-add entries")?;
            }
            return Err(err);
        }
        Ok(format!("Committed {}", self.head()))
    }
}
pub fn conflict(code: &str) -> bool {
    matches!(code, "DD" | "AU" | "UD" | "UA" | "DU" | "AA" | "UU")
}

impl Repo<'_> {
    /// Check the selected working bytes against HEAD as well as the index.
    pub(crate) fn release_identity(
        &self,
        files: &BTreeMap<String, Vec<u8>>,
    ) -> Result<Option<(String, String)>> {
        if !self.exists() {
            return Ok(None);
        }
        let head = self
            .git(&["rev-parse", "--verify", "HEAD"])
            .context("Commit the project before preparing")?;
        let branch = self
            .git(&["symbolic-ref", "--quiet", "HEAD"])
            .unwrap_or_default();
        // Simulation setups live beside the manifest without a manifest entry.
        // A directory scan alone cannot see a staged or unstaged deletion.
        for listing in [
            self.raw(&["ls-tree", "-z", "--name-only", &head, "--", "."])?,
            self.raw(&["ls-files", "-z", "--", "."])?,
        ] {
            for name in listing.split(|b| *b == 0).filter(|n| {
                !n.contains(&b'/')
                    && eda_format::native::SIMULATION.accepts(String::from_utf8_lossy(n).as_ref())
            }) {
                let name =
                    std::str::from_utf8(name).context("Invalid simulation setup filename")?;
                ensure!(
                    files.contains_key(name),
                    "Restore or commit missing simulation setup {name}"
                );
            }
        }
        let mut args = vec![
            "diff",
            "--cached",
            "--no-ext-diff",
            "--name-only",
            "-z",
            &head,
            "--",
        ];
        args.extend(files.keys().map(String::as_str));
        ensure!(
            self.raw(&args)?.is_empty(),
            "Commit staged changes to selected project files"
        );
        // Git compares executable bits where supported and enabled. Keep the
        // raw comparison below for ignored stat changes and content filters.
        let mut worktree = vec!["diff", "--no-ext-diff", "--name-only", "-z", "--"];
        worktree.extend(files.keys().map(String::as_str));
        ensure!(
            self.raw(&worktree)?.is_empty(),
            "Commit or restore project file changes before preparing"
        );
        for (name, data) in files {
            let bytes = self
                .blob(&head, name)
                .with_context(|| format!("Track and commit {name} before preparing"))?;
            ensure!(*data == bytes, "Commit or restore {name} before preparing");
        }
        Ok(Some((head, branch)))
    }
}

#[derive(Clone, Debug)]
pub struct FileRevision {
    pub hash: String,
    pub time: u64,
    pub author: String,
    pub subject: String,
    pub path: String,
}
impl Repo<'_> {
    pub fn timeline(&self, path: &Path) -> Result<Vec<FileRevision>> {
        if !self.exists() {
            return Ok(vec![]);
        }
        let name = path
            .strip_prefix(self.dir)?
            .to_str()
            .context("Invalid filename")?;
        let prefix = self.git(&["rev-parse", "--show-prefix"])?;
        let mut current = format!("{prefix}{}", name.replace('\\', "/"));
        let log = self.git(&[
            "log",
            "--follow",
            "--format=%H%x00%at%x00%an%x00%s",
            "--",
            name,
        ])?;
        let mut versions = vec![];
        for line in log.lines() {
            let fields: Vec<_> = line.splitn(4, '\0').collect();
            ensure!(fields.len() == 4, "Invalid Git history");
            let hash = fields[0];
            let changes = self.raw(&[
                "diff-tree",
                "--no-commit-id",
                "-r",
                "-M",
                "--name-status",
                "-z",
                hash,
            ])?;
            let mut parts = std::str::from_utf8(&changes)?.split_terminator('\0');
            let mut previous = None;
            let mut deleted = false;
            while let Some(status) = parts.next() {
                let old = parts.next().context("Missing Git path")?;
                if status.starts_with(['R', 'C']) {
                    if parts.next() == Some(current.as_str()) {
                        previous = Some(old.to_owned());
                    }
                } else if status == "D" && old == current {
                    deleted = true;
                }
            }
            if !deleted {
                versions.push(FileRevision {
                    hash: hash.into(),
                    time: fields[1].parse()?,
                    author: fields[2].into(),
                    subject: fields[3].into(),
                    path: current.clone(),
                });
            }
            if let Some(old) = previous {
                current = old;
            }
        }
        Ok(versions)
    }
    pub fn file_revision(&self, rev: &FileRevision) -> Result<Vec<u8>> {
        ensure!(
            rev.hash.len() >= 40 && rev.hash.bytes().all(|c| c.is_ascii_hexdigit()),
            "Invalid commit"
        );
        self.raw(&["cat-file", "blob", &format!("{}:{}", rev.hash, rev.path)])
    }
}
