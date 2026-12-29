//! Builds small git repositories with real commits for tests.
//!
//! Commit ids depend only on the calls made. The machine's git configuration, ignore files, clock
//! and line-ending settings have no effect.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use git2::build::CheckoutBuilder;
use git2::{IndexEntry, IndexTime, Oid, Repository, RepositoryInitOptions, Signature, Time};
use tempfile::TempDir;

pub const FILE_MODE: u32 = 0o100_644;
pub const LINK_MODE: u32 = 0o120_000;

const FIRST_COMMIT_TIME: i64 = 1_700_000_000;

pub struct FixtureRepo {
    // Declared before `dir` so that its file handles close before the directory is deleted.
    // Windows refuses to delete open files.
    repo: Repository,
    dir: TempDir,
    /// Symlinks to commit, by path. They are never created on disk as links, because Windows
    /// needs extra privileges for that.
    links: BTreeMap<String, String>,
    commits: i64,
}

impl FixtureRepo {
    /// Creates an empty repository whose first commit will be on `main`.
    pub fn new() -> Self {
        let dir = TempDir::new().unwrap();
        let mut options = RepositoryInitOptions::new();
        options.external_template(false);
        options.initial_head("main").unwrap();
        let repo = Repository::init_opts(dir.path(), &options).unwrap();

        let mut config = repo.config().unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        config.set_bool("core.symlinks", false).unwrap();

        Self {
            repo,
            dir,
            links: BTreeMap::new(),
            commits: 0,
        }
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn git(&self) -> &Repository {
        &self.repo
    }

    /// Writes a file, creating its parent directories. `path` uses forward slashes.
    pub fn write(&mut self, path: &str, contents: &str) -> &mut Self {
        self.links.remove(path);
        let target = self.on_disk(path);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target, contents).unwrap();
        self
    }

    /// Adds a symlink to the next commit.
    pub fn link(&mut self, path: &str, target: &str) -> &mut Self {
        self.links.insert(path.to_owned(), target.to_owned());
        self
    }

    /// Deletes a file or symlink. Panics if there is none at `path`.
    pub fn remove(&mut self, path: &str) -> &mut Self {
        let was_link = self.links.remove(path).is_some();
        let target = self.on_disk(path);
        if !was_link || target.exists() {
            fs::remove_file(target).unwrap();
        }
        self
    }

    pub fn rename(&mut self, from: &str, to: &str) -> &mut Self {
        let target = self.on_disk(to);
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::rename(self.on_disk(from), target).unwrap();
        self
    }

    /// Commits every file in the working tree to the current branch.
    pub fn commit(&mut self, message: &str) -> Oid {
        // The index is rebuilt from file contents. Updating it in place would rely on
        // timestamps, which can miss an edit made right after the previous commit.
        let mut index = self.repo.index().unwrap();
        index.clear().unwrap();
        for path in files_under(self.path()) {
            if !self.links.contains_key(&path) {
                let contents = fs::read(self.on_disk(&path)).unwrap();
                index
                    .add_frombuffer(&index_entry(&path, FILE_MODE), &contents)
                    .unwrap();
            }
        }
        for (path, target) in &self.links {
            index
                .add_frombuffer(&index_entry(path, LINK_MODE), target.as_bytes())
                .unwrap();
        }
        index.write().unwrap();
        let tree = self.repo.find_tree(index.write_tree().unwrap()).unwrap();

        let parent = match self.repo.head() {
            Ok(head) => Some(head.peel_to_commit().unwrap()),
            Err(error) if error.code() == git2::ErrorCode::UnbornBranch => None,
            Err(error) => panic!("cannot read HEAD: {error}"),
        };
        let time = Time::new(FIRST_COMMIT_TIME + self.commits, 0);
        let author = Signature::new("Fixture", "fixture@example.com", &time).unwrap();
        self.commits += 1;
        self.repo
            .commit(
                Some("HEAD"),
                &author,
                &author,
                message,
                &tree,
                &parent.iter().collect::<Vec<_>>(),
            )
            .unwrap()
    }

    /// Creates a branch at the current commit and switches to it.
    pub fn create_branch(&mut self, name: &str) -> &mut Self {
        let head = self.repo.head().unwrap().peel_to_commit().unwrap();
        self.repo.branch(name, &head, false).unwrap();
        drop(head);
        self.switch(name)
    }

    /// Switches to an existing branch and discards uncommitted changes.
    pub fn switch(&mut self, name: &str) -> &mut Self {
        self.repo.set_head(&format!("refs/heads/{name}")).unwrap();
        self.repo
            .checkout_head(Some(CheckoutBuilder::new().force().remove_untracked(true)))
            .unwrap();
        let index = self.repo.index().unwrap();
        self.links = index
            .iter()
            .filter(|entry| entry.mode == LINK_MODE)
            .map(|entry| {
                let target = self.repo.find_blob(entry.id).unwrap();
                (
                    String::from_utf8(entry.path).unwrap(),
                    String::from_utf8(target.content().to_vec()).unwrap(),
                )
            })
            .collect();
        self
    }

    fn on_disk(&self, path: &str) -> PathBuf {
        self.path().join(path)
    }
}

fn index_entry(path: &str, mode: u32) -> IndexEntry {
    IndexEntry {
        ctime: IndexTime::new(0, 0),
        mtime: IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: Oid::ZERO_SHA1,
        flags: 0,
        flags_extended: 0,
        path: path.as_bytes().to_vec(),
    }
}

/// Every file under `root` except git's own, as sorted forward-slash paths.
fn files_under(root: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut directories = vec![root.to_path_buf()];
    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                if entry.file_name() != ".git" {
                    directories.push(path);
                }
            } else {
                let relative = path.strip_prefix(root).unwrap();
                let parts: Vec<_> = relative.iter().map(|part| part.to_str().unwrap()).collect();
                files.push(parts.join("/"));
            }
        }
    }
    files.sort();
    files
}

/// The files in a commit, as `(path, mode, contents)`.
fn files_in(repo: &Repository, commit: Oid) -> Vec<(String, u32, String)> {
    let mut index = git2::Index::new().unwrap();
    index
        .read_tree(&repo.find_commit(commit).unwrap().tree().unwrap())
        .unwrap();
    index
        .iter()
        .map(|entry| {
            let blob = repo.find_blob(entry.id).unwrap();
            (
                String::from_utf8(entry.path).unwrap(),
                entry.mode,
                String::from_utf8(blob.content().to_vec()).unwrap(),
            )
        })
        .collect()
}

fn file(path: &str, contents: &str) -> (String, u32, String) {
    (path.to_owned(), FILE_MODE, contents.to_owned())
}

#[test]
fn commits_record_writes_edits_renames_and_removals() {
    let mut repo = FixtureRepo::new();
    repo.write("a.py", "one\n").write("pkg/b.py", "b\n");
    repo.write("gone.py", "x\n");
    let first = repo.commit("first");

    // Same length as before, and written immediately after the commit.
    repo.write("a.py", "two\n").rename("pkg/b.py", "lib/c.py");
    repo.remove("gone.py");
    let second = repo.commit("second");

    assert_eq!(
        files_in(repo.git(), first),
        [
            file("a.py", "one\n"),
            file("gone.py", "x\n"),
            file("pkg/b.py", "b\n")
        ]
    );
    assert_eq!(
        files_in(repo.git(), second),
        [file("a.py", "two\n"), file("lib/c.py", "b\n")]
    );
    let commit = repo.git().find_commit(second).unwrap();
    assert_eq!(commit.parent_ids().collect::<Vec<_>>(), [first]);
    assert_eq!(
        repo.git().head().unwrap().name().unwrap(),
        "refs/heads/main"
    );
}

#[test]
fn commit_ids_are_reproducible() {
    let build = || {
        let mut repo = FixtureRepo::new();
        repo.write("a.py", "a\r\n").link("l", "a.py");
        repo.commit("first");
        repo.write("a.py", "b\n").commit("second")
    };
    let id = build();
    assert_eq!(id, build());
    // A fixed id also catches differences between operating systems.
    assert_eq!(id.to_string(), "9de4bd5d48073d4a9f95037f64bdcc368da2cca6");
}

#[test]
fn ignore_files_do_not_hide_fixture_files() {
    let mut repo = FixtureRepo::new();
    repo.write(".gitignore", "*.log\n").write("x.log", "x\n");
    let commit = repo.commit("first");
    assert_eq!(
        files_in(repo.git(), commit),
        [file(".gitignore", "*.log\n"), file("x.log", "x\n")]
    );
}

#[test]
fn a_commit_leaves_the_working_tree_clean() {
    let mut repo = FixtureRepo::new();
    repo.write("pkg/a.py", "a\n").commit("first");
    let statuses = repo.git().statuses(None).unwrap();
    assert_eq!(statuses.len(), 0);
}

#[test]
fn branches_diverge_from_a_merge_base() {
    let mut repo = FixtureRepo::new();
    let base = repo.write("a.py", "a\n").commit("base");
    let feature = repo
        .create_branch("feature")
        .write("feature.py", "f\n")
        .commit("feature");
    repo.switch("main");
    assert!(!repo.path().join("feature.py").exists());
    let main = repo.write("main.py", "m\n").commit("main");

    assert_eq!(repo.git().merge_base(main, feature).unwrap(), base);
    assert_eq!(
        files_in(repo.git(), main),
        [file("a.py", "a\n"), file("main.py", "m\n")]
    );
}

#[test]
fn links_survive_commits_and_branch_switches() {
    let mut repo = FixtureRepo::new();
    repo.write("real.ts", "r\n").link("alias.ts", "real.ts");
    repo.commit("first");
    repo.create_branch("feature").switch("main");
    let second = repo.write("other.ts", "o\n").commit("second");
    let link = ("alias.ts".to_owned(), LINK_MODE, "real.ts".to_owned());
    assert_eq!(
        files_in(repo.git(), second),
        [link, file("other.ts", "o\n"), file("real.ts", "r\n")]
    );

    let third = repo.remove("alias.ts").commit("third");
    assert_eq!(
        files_in(repo.git(), third),
        [file("other.ts", "o\n"), file("real.ts", "r\n")]
    );
}
