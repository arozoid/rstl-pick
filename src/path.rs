//! Finding the commands a user installed for themselves.
//!
//! The picker is normally started by sway, which inherits a minimal PATH from
//! the display manager rather than the one a login shell builds. Commands
//! installed in per-user directories (cargo, `pip --user`, a plain `~/bin`)
//! would then look missing, so their rows would be hidden even though they
//! work fine in a terminal. Prepend those directories to PATH once at startup,
//! so both the availability check and the command itself can find them.

use std::{
    env,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
};

/// The per-user directories a login shell usually adds to PATH.
fn local_bin_dirs(home: &Path, cargo_home: &Path) -> [PathBuf; 3] {
    [
        home.join(".local/bin"),
        home.join("bin"),
        cargo_home.join("bin"),
    ]
}

/// Put the per-user directories in front of the existing `path` entries.
///
/// This mirrors what a login shell does, so a command installed for the
/// current user wins over a system copy of the same name. Directories already
/// present are not added twice, and when everything is present the order is
/// left untouched. Returns `None` when there is nothing to add.
fn extend(path: &OsStr, extra: &[PathBuf]) -> Option<OsString> {
    let existing: Vec<PathBuf> = env::split_paths(path).collect();
    if extra.iter().all(|dir| existing.contains(dir)) {
        return None;
    }

    let mut dirs = extra.to_vec();
    for dir in existing {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    env::join_paths(dirs).ok()
}

/// Add the user's local bin directories to this process's PATH.
pub fn extend_process_path() {
    let Some(home) = env::var_os("HOME") else {
        return;
    };
    let home = PathBuf::from(home);
    let cargo_home = env::var_os("CARGO_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".cargo"));

    let Some(path) = env::var_os("PATH") else {
        return;
    };
    if let Some(extended) = extend(&path, &local_bin_dirs(&home, &cargo_home)) {
        env::set_var("PATH", extended);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(path: &OsStr) -> Vec<PathBuf> {
        env::split_paths(path).collect()
    }

    #[test]
    fn puts_local_dirs_before_the_existing_path() {
        let dirs = local_bin_dirs(Path::new("/home/u"), Path::new("/home/u/.cargo"));
        let extended = extend(OsStr::new("/usr/local/bin:/usr/bin"), &dirs).unwrap();
        assert_eq!(
            split(&extended),
            vec![
                PathBuf::from("/home/u/.local/bin"),
                PathBuf::from("/home/u/bin"),
                PathBuf::from("/home/u/.cargo/bin"),
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/usr/bin"),
            ]
        );
    }

    #[test]
    fn keeps_existing_entries_and_order() {
        // A login shell already put cargo first: it must stay first, and none
        // of the directories may be added a second time.
        let dirs = local_bin_dirs(Path::new("/home/u"), Path::new("/home/u/.cargo"));
        let original = "/home/u/.local/bin:/home/u/.cargo/bin:/usr/bin:/home/u/bin";
        assert_eq!(extend(OsStr::new(original), &dirs), None);
    }

    #[test]
    fn adds_the_local_dirs_before_whatever_is_already_there() {
        let dirs = local_bin_dirs(Path::new("/home/u"), Path::new("/home/u/.cargo"));
        let extended = extend(OsStr::new("/home/u/.local/bin:/usr/bin"), &dirs).unwrap();
        assert_eq!(
            split(&extended),
            vec![
                PathBuf::from("/home/u/.local/bin"),
                PathBuf::from("/home/u/bin"),
                PathBuf::from("/home/u/.cargo/bin"),
                PathBuf::from("/usr/bin"),
            ]
        );
    }
}
