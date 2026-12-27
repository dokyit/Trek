//! Files that are on the disk by their new name before anything is done on the strength of them:
//! losing power leaves the old one or the new one, and once this says so, the new one.

use std::io::Result;
use std::path::Path;

/// Rename `from`, whose bytes are on the disk already, to `to`. An error may come after the rename:
/// the file has its new name then, and nobody can say for how long.
pub(crate) fn rename(from: &Path, to: &Path) -> Result<()> {
    std::fs::rename(from, to)?;
    named(to)
}

/// Have the disk know the file at `path` by that name.
#[cfg(unix)]
fn named(path: &Path) -> Result<()> {
    path.parent().map_or(Ok(()), folder)
}

/// Windows opens no folder for this; writing a file out takes along what the disk has of its name.
#[cfg(not(unix))]
fn named(path: &Path) -> Result<()> {
    let file = std::fs::File::options().write(true).open(path)?;
    file.sync_all()
}

/// Have the disk know what's in the folder `dir` by name. A disk that can't be asked that (some
/// network ones) has said all it can.
#[cfg(unix)]
pub(crate) fn folder(dir: &Path) -> Result<()> {
    use std::io::ErrorKind::{InvalidInput, Unsupported};
    match std::fs::File::open(dir)?.sync_all() {
        Err(e) if matches!(e.kind(), InvalidInput | Unsupported) => Ok(()),
        done => done,
    }
}

#[cfg(not(unix))]
pub(crate) fn folder(_: &Path) -> Result<()> {
    Ok(())
}

/// Make the folder `dir`, and those it's in, each on the disk by its name when this returns.
pub(crate) fn make_folder(dir: &Path) -> Result<()> {
    let new: Vec<&Path> = dir.ancestors().take_while(|d| !d.exists()).collect();
    std::fs::create_dir_all(dir)?;
    (new.iter().rev())
        .filter_map(|d| d.parent())
        .filter(|d| !d.as_os_str().is_empty())
        .try_for_each(folder)
}

/// Copy `from` to `to`, its bytes on the disk when this returns.
pub(crate) fn copy(from: &Path, to: &Path) -> Result<()> {
    let mut read = std::fs::File::open(from)?;
    let mut file = std::fs::File::create(to)?;
    std::io::copy(&mut read, &mut file)?;
    file.sync_all()?;
    file.set_permissions(read.metadata()?.permissions())
}
