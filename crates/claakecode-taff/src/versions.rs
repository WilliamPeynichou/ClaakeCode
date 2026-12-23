//! Earlier versions of what Claaky made. A file of `Creations/` is copied when it has changed, before and after every
//! answer: what the user changed by hand counts too.
//!
//! `<root>/.versions/<space>/Creations/<file>/<time of the change in ms>`, outside of the project: the commands of
//! Claaky do not reach them.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::Serialize;

use crate::documents;
use crate::files;
use crate::spaces::{real_path, CREATIONS_DIR};

const VERSIONS_DIR: &str = ".versions";
/// Of one file, the present one included.
const KEPT: usize = 10;
const MAX_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// When the file got this content.
    pub at_ms: u64,
    pub size: u64,
}

/// Copies the creations that have changed since the last time.
pub fn keep(root: &Path, space: &Path) -> Result<()> {
    for creation in documents::list(root, space, CREATIONS_DIR, None)? {
        if creation.size <= MAX_BYTES {
            keep_file(root, &creation.full_path)?;
        }
    }
    Ok(())
}

fn keep_file(root: &Path, file: &Path) -> Result<()> {
    let folder = folder_of(root, file)?;
    let copy = folder.join(documents::modified_ms(file)?.to_string());
    let kept = times(&folder);
    let same_as_last = kept
        .first()
        .is_some_and(|last| same_content(&folder.join(last.to_string()), file));
    if copy.exists() || same_as_last {
        return Ok(());
    }
    fs::create_dir_all(&folder).context("unable to keep the versions of this file")?;
    fs::copy(file, &copy).context("unable to keep this version")?;
    for old in times(&folder).iter().skip(KEPT) {
        fs::remove_file(folder.join(old.to_string()))?;
    }
    Ok(())
}

/// How many versions a list can offer, without reading them.
pub(crate) fn count_before(root: &Path, file: &Path, modified_ms: u64) -> usize {
    let folder = folder_of(root, file).unwrap_or_default();
    times(&folder)
        .iter()
        .filter(|at_ms| **at_ms != modified_ms)
        .count()
}

/// Newest first, without the content that the file has now.
pub fn list(root: &Path, space: &Path, path: &str) -> Result<Vec<Version>> {
    let file = documents::locate(root, space, path)?;
    let folder = folder_of(root, &file)?;
    let mut seen = vec![file];
    let mut versions = Vec::new();
    for at_ms in times(&folder) {
        let copy = folder.join(at_ms.to_string());
        if !seen.iter().any(|other| same_content(other, &copy)) {
            versions.push(Version {
                at_ms,
                size: fs::metadata(&copy)?.len(),
            });
            seen.push(copy);
        }
    }
    Ok(versions)
}

/// Gives back its content of `at_ms` to a file. The content that it had until now becomes a version.
pub fn restore(root: &Path, space: &Path, path: &str, at_ms: u64) -> Result<()> {
    let file = documents::locate(root, space, path)?;
    let content = fs::read(version(root, &file, at_ms)?)?;
    keep_file(root, &file)?;
    files::save(&file, content).context("unable to change this file")
}

/// A copy to look at, named after its file: changing it changes nothing in the project.
pub fn copy_to(
    root: &Path,
    space: &Path,
    path: &str,
    at_ms: u64,
    folder: &Path,
) -> Result<PathBuf> {
    let file = documents::locate(root, space, path)?;
    let version = version(root, &file, at_ms)?;
    let folder = folder.join(at_ms.to_string());
    fs::create_dir_all(&folder)?;
    let copy = folder.join(file.file_name().context("a file has a name")?);
    fs::copy(version, &copy)?;
    Ok(copy)
}

/// The versions follow a file, or a whole project, to its new place.
pub(crate) fn moved(root: &Path, from: &Path, to: &Path) -> Result<()> {
    let (from, to) = (folder_of(root, from)?, folder_of(root, to)?);
    if !from.exists() {
        return Ok(());
    }
    if to.exists() {
        fs::remove_dir_all(&to)?;
    }
    fs::create_dir_all(to.parent().context("versions are in a folder")?)?;
    fs::rename(from, to).context("unable to move the versions")
}

/// For a file that the user has deleted.
pub fn forget(root: &Path, file: &Path) -> Result<()> {
    let folder = folder_of(root, file)?;
    if folder.exists() {
        fs::remove_dir_all(folder)?;
    }
    Ok(())
}

fn version(root: &Path, file: &Path, at_ms: u64) -> Result<PathBuf> {
    let copy = folder_of(root, file)?.join(at_ms.to_string());
    if !copy.is_file() {
        bail!("this version does not exist");
    }
    Ok(copy)
}

fn folder_of(root: &Path, file: &Path) -> Result<PathBuf> {
    let root = real_path(root);
    let inside = file
        .strip_prefix(&root)
        .context("this file is not in a project")?;
    Ok(root.join(VERSIONS_DIR).join(inside))
}

/// Newest first.
fn times(folder: &Path) -> Vec<u64> {
    let names = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name());
    let mut times: Vec<u64> = names
        .filter_map(|name| name.to_str()?.parse().ok())
        .collect();
    times.sort_unstable_by(|a, b| b.cmp(a));
    times
}

fn same_content(a: &Path, b: &Path) -> bool {
    let size = |path: &Path| fs::metadata(path).map(|meta| meta.len()).ok();
    size(a) == size(b) && fs::read(a).ok() == fs::read(b).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spaces;
    use std::time::{Duration, UNIX_EPOCH};

    const FILE: &str = "Creations/Fiche.docx";

    struct Taff {
        root: tempfile::TempDir,
        project: spaces::Project,
    }

    impl Taff {
        fn new() -> Taff {
            let root = tempfile::tempdir().unwrap();
            let project = spaces::create(root.path(), "Classe", "", 1).unwrap();
            Taff { root, project }
        }

        /// The file gets this content at this time, then an answer ends.
        fn change(&self, content: &str, at_ms: u64) {
            let file = self.project.path.join(FILE);
            fs::write(&file, content).unwrap();
            let file = fs::File::options().write(true).open(file).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_millis(at_ms))
                .unwrap();
            keep(self.root.path(), &self.project.path).unwrap();
        }

        fn earlier(&self, path: &str) -> Vec<u64> {
            let versions = list(self.root.path(), &self.project.path, path).unwrap();
            versions.iter().map(|version| version.at_ms).collect()
        }

        fn content(&self) -> String {
            fs::read_to_string(self.project.path.join(FILE)).unwrap()
        }
    }

    #[test]
    fn going_back_loses_nothing_even_what_the_user_wrote_since() {
        let taff = Taff::new();
        taff.change("first", 1000);
        assert!(taff.earlier(FILE).is_empty());
        taff.change("second", 2000);
        assert_eq!(taff.earlier(FILE), [1000]);
        let listed =
            documents::list(taff.root.path(), &taff.project.path, CREATIONS_DIR, None).unwrap();
        assert_eq!(listed[0].earlier, 1);

        // Changed in Word, with no answer since.
        fs::write(taff.project.path.join(FILE), "by hand").unwrap();
        restore(taff.root.path(), &taff.project.path, FILE, 1000).unwrap();
        assert_eq!(taff.content(), "first");
        let earlier = taff.earlier(FILE);
        assert_eq!((earlier.len(), earlier[1]), (2, 2000));

        restore(taff.root.path(), &taff.project.path, FILE, earlier[0]).unwrap();
        assert_eq!(taff.content(), "by hand");
        assert!(restore(taff.root.path(), &taff.project.path, FILE, 5).is_err());
    }

    #[test]
    fn a_version_is_kept_once_and_only_the_last_ones_stay() {
        let taff = Taff::new();
        for at in 1..=30 {
            taff.change(&format!("content {}", at / 2), at * 1000);
        }
        let earlier = taff.earlier(FILE);
        assert_eq!(earlier.len(), KEPT - 1);
        assert_eq!(earlier[0], 28_000);
    }

    #[test]
    fn versions_follow_a_new_name_and_leave_with_a_deleted_file_or_project() {
        let taff = Taff::new();
        let (root, space) = (taff.root.path(), &taff.project.path);
        taff.change("first", 1000);
        taff.change("second", 2000);
        documents::rename(root, space, FILE, "Bilan").unwrap();
        assert_eq!(taff.earlier("Creations/Bilan.docx"), [1000]);

        let file = documents::locate(root, space, "Creations/Bilan.docx").unwrap();
        forget(root, &file).unwrap();
        assert!(taff.earlier("Creations/Bilan.docx").is_empty());

        taff.change("third", 3000);
        taff.change("fourth", 4000);
        spaces::archive(root, &taff.project.id).unwrap();
        // A new project takes the same folder.
        let taff = Taff {
            project: spaces::create(root, "Classe", "", 1).unwrap(),
            root: taff.root,
        };
        fs::write(taff.project.path.join(FILE), "new").unwrap();
        assert!(taff.earlier(FILE).is_empty());
    }
}
