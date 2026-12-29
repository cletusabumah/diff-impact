//! A read-only file system over one git commit, for `oxc_resolver`.
//!
//! This is spike code. The production version belongs in `src/vcs/`.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use git2::{Oid, Repository, TreeWalkMode, TreeWalkResult};
use oxc_resolver::{FileMetadata, FileSystem, ResolveError};

use crate::fixture_repo::LINK_MODE;

/// Where snapshots appear to be mounted. Nothing exists here on disk, so any read that bypasses
/// the snapshot fails.
pub const ROOT: &str = if cfg!(windows) {
    r"C:\diff-impact-snapshot"
} else {
    "/diff-impact-snapshot"
};

/// The same limit Linux uses.
const MAX_LINKS: usize = 40;

#[derive(Clone)]
enum Entry {
    File(Oid),
    Directory,
    Link(PathBuf),
}

pub struct GitSnapshot {
    // `Repository` can move between threads but can't be shared, so reads take a lock.
    repo: Mutex<Repository>,
    /// Keyed by path relative to `ROOT`.
    entries: HashMap<PathBuf, Entry>,
}

impl GitSnapshot {
    pub fn new(repo_path: &Path, commit: Oid) -> Self {
        let repo = Repository::open(repo_path).unwrap();
        let mut entries = HashMap::from([(PathBuf::new(), Entry::Directory)]);
        let tree = repo.find_commit(commit).unwrap().tree().unwrap();
        tree.walk(TreeWalkMode::PreOrder, |parent, item| {
            let path: PathBuf = parent.split('/').chain([item.name().unwrap()]).collect();
            let entry = match item.kind() {
                Some(git2::ObjectType::Blob) if item.filemode() as u32 == LINK_MODE => {
                    let target = repo.find_blob(item.id()).unwrap();
                    Entry::Link(std::str::from_utf8(target.content()).unwrap().into())
                }
                Some(git2::ObjectType::Blob) => Entry::File(item.id()),
                // A submodule is a commit entry. Its files aren't in this repository.
                _ => Entry::Directory,
            };
            entries.insert(path, entry);
            TreeWalkResult::Ok
        })
        .unwrap();
        drop(tree);
        Self {
            repo: Mutex::new(repo),
            entries,
        }
    }

    /// Adds a symlink that isn't in the commit. `target` is relative to the snapshot root.
    pub fn with_link(mut self, path: &str, target: &str) -> Self {
        let path: PathBuf = path.split('/').collect();
        for parent in path.ancestors().skip(1) {
            self.entries
                .entry(parent.to_path_buf())
                .or_insert(Entry::Directory);
        }
        let target = Path::new(ROOT).join(target.split('/').collect::<PathBuf>());
        self.entries.insert(path, Entry::Link(target));
        self
    }

    /// Finds an entry, following links in parent directories, and the last link if `follow`.
    /// Returns the path with those links resolved.
    fn find(&self, path: &Path, follow: bool) -> io::Result<(PathBuf, Entry)> {
        let mut pending = inside_root(path).ok_or_else(|| not_found(path))?;
        pending.reverse();
        let mut resolved = PathBuf::new();
        let mut links = 0;
        while let Some(part) = pending.pop() {
            if part == ".." {
                if !resolved.pop() {
                    return Err(not_found(path));
                }
                continue;
            }
            let next = resolved.join(&part);
            match self.entries.get(&next) {
                Some(Entry::Link(target)) if follow || !pending.is_empty() => {
                    links += 1;
                    if links > MAX_LINKS {
                        return Err(io::Error::other(format!(
                            "too many links: {}",
                            path.display()
                        )));
                    }
                    let mut parts = if target.has_root() {
                        resolved = PathBuf::new();
                        inside_root(target).ok_or_else(|| not_found(path))?
                    } else {
                        parts_of(target)
                    };
                    parts.reverse();
                    pending.extend(parts);
                }
                Some(Entry::File(_)) if !pending.is_empty() => return Err(not_found(path)),
                Some(_) => resolved = next,
                None => return Err(not_found(path)),
            }
        }
        let entry = self.entries[&resolved].clone();
        Ok((resolved, entry))
    }

    fn metadata_of(&self, path: &Path, follow: bool) -> io::Result<FileMetadata> {
        let (_, entry) = self.find(path, follow)?;
        Ok(FileMetadata::new(
            matches!(entry, Entry::File(_)),
            matches!(entry, Entry::Directory),
            matches!(entry, Entry::Link(_)),
        ))
    }
}

/// The parts of `path` below `ROOT`, or `None` if it is somewhere else.
fn inside_root(path: &Path) -> Option<Vec<OsString>> {
    path.strip_prefix(ROOT).ok().map(parts_of)
}

fn parts_of(path: &Path) -> Vec<OsString> {
    path.components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| part.as_os_str().to_owned())
        .collect()
}

fn not_found(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, path.display().to_string())
}

impl FileSystem for GitSnapshot {
    fn new() -> Self {
        unreachable!("snapshots are passed to `Resolver::new_with_file_system`")
    }

    fn read(&self, path: &Path) -> io::Result<Vec<u8>> {
        match self.find(path, true)? {
            (_, Entry::File(id)) => {
                let repo = self.repo.lock().unwrap();
                let blob = repo.find_blob(id).map_err(io::Error::other)?;
                Ok(blob.content().to_vec())
            }
            _ => Err(io::Error::from(io::ErrorKind::IsADirectory)),
        }
    }

    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        String::from_utf8(self.read(path)?)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    fn metadata(&self, path: &Path) -> io::Result<FileMetadata> {
        self.metadata_of(path, true)
    }

    fn symlink_metadata(&self, path: &Path) -> io::Result<FileMetadata> {
        self.metadata_of(path, false)
    }

    fn read_link(&self, path: &Path) -> Result<PathBuf, ResolveError> {
        match self.find(path, false)? {
            (_, Entry::Link(target)) => Ok(target),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput).into()),
        }
    }

    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let (resolved, _) = self.find(path, true)?;
        Ok(Path::new(ROOT).join(resolved))
    }
}

mod tests {
    use super::*;
    use crate::fixture_repo::FixtureRepo;

    fn at(path: &str) -> PathBuf {
        path.split('/')
            .fold(PathBuf::from(ROOT), |root, part| root.join(part))
    }

    /// The repository is returned too, because dropping it deletes the files being read.
    fn snapshot() -> (GitSnapshot, FixtureRepo) {
        let mut repo = FixtureRepo::new();
        repo.write("src/a.ts", "a\n")
            .link("file.ts", "src/a.ts")
            .link("folder", "src")
            .link("nested/up", "../folder")
            .link("dangling", "missing")
            .link("loop", "loop")
            .link("outside", "../../etc/hosts")
            .link("absolute", "/etc/hosts");
        let commit = repo.commit("files");
        (GitSnapshot::new(repo.path(), commit), repo)
    }

    #[test]
    fn reads_the_commit_and_ignores_later_edits() {
        let mut repo = FixtureRepo::new();
        let commit = repo.write("a.ts", "committed\n").commit("first");
        repo.write("a.ts", "edited\n").write("new.ts", "new\n");
        let snapshot = GitSnapshot::new(repo.path(), commit);
        assert_eq!(snapshot.read_to_string(&at("a.ts")).unwrap(), "committed\n");
        assert!(snapshot.metadata(&at("new.ts")).is_err());
    }

    #[test]
    fn follows_links() {
        let (snapshot, _repo) = snapshot();
        for path in [
            "file.ts",
            "folder/a.ts",
            "nested/up/a.ts",
            "src/../src/./a.ts",
        ] {
            assert_eq!(snapshot.read(&at(path)).unwrap(), b"a\n", "{path}");
            assert_eq!(
                snapshot.canonicalize(&at(path)).unwrap(),
                at("src/a.ts"),
                "{path}"
            );
        }
        assert!(snapshot.metadata(&at("folder")).unwrap().is_dir());
        assert!(
            snapshot
                .symlink_metadata(&at("folder"))
                .unwrap()
                .is_symlink()
        );
        assert_eq!(snapshot.read_link(&at("folder")).unwrap(), Path::new("src"));
    }

    #[test]
    fn rejects_paths_that_leave_the_snapshot_or_do_not_exist() {
        let (snapshot, _repo) = snapshot();
        for path in [
            "missing",
            "dangling",
            "loop",
            "outside",
            "absolute",
            "src/a.ts/x",
            "..",
        ] {
            assert!(snapshot.metadata(&at(path)).is_err(), "{path}");
        }
        // These exist on the machine running the test, but not in the snapshot.
        for path in [env!("CARGO_MANIFEST_DIR"), env!("CARGO")] {
            assert!(Path::new(path).exists(), "{path}");
            assert!(snapshot.metadata(Path::new(path)).is_err(), "{path}");
        }
    }
}
