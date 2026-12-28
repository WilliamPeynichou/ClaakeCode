//! The programs of the computer: git, a browser, Python, the commands of an agent.
//!
//! An AppImage puts its own libraries, Python and theme in the environment of Claake. With them, a
//! program of the computer may stop at once: `python3` always does, `git` and `curl` on a recent Linux.
//! On Windows, Claake has no console: each program of the terminal would open a window of its own.

use std::{
    ffi::{OsStr, OsString},
    path::Path,
    process::Command,
    sync::OnceLock,
};

/// What to change for a program of the computer: `None` removes a variable. Empty outside an AppImage.
pub fn environment() -> &'static [(OsString, Option<OsString>)] {
    static CHANGES: OnceLock<Vec<(OsString, Option<OsString>)>> = OnceLock::new();
    CHANGES.get_or_init(|| match std::env::var_os("APPDIR") {
        Some(image) if cfg!(target_os = "linux") => outside(Path::new(&image), std::env::vars_os()),
        _ => Vec::new(),
    })
}

/// Before the variables that the program needs, which stay.
pub fn clean(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
    for (name, value) in environment() {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    command
}

fn outside(image: &Path, variables: impl Iterator<Item = (OsString, OsString)>) -> Vec<(OsString, Option<OsString>)> {
    // The theme and the display that the AppImage chooses for Claake.
    let mut changes: Vec<_> = ["GDK_BACKEND", "GTK_THEME"].map(|name| (name.into(), None)).into();
    for (name, value) in variables {
        let (inside, outside): (Vec<_>, Vec<_>) = std::env::split_paths(&value).partition(|path| path.starts_with(image));
        if inside.is_empty() {
            continue;
        }
        let outside = std::env::join_paths(outside.iter().filter(|path| path.is_absolute()));
        changes.push((name, outside.ok().filter(|value| value != OsStr::new(""))));
    }
    changes
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn a_program_of_the_computer_gets_nothing_from_the_appimage() {
        let variables = [
            ("APPDIR", "/tmp/.mount_Claake"),
            ("GTK_PATH", "/tmp/.mount_Claake//usr/lib/gtk-3.0"),
            ("LD_LIBRARY_PATH", "/tmp/.mount_Claake/usr/lib/:/opt/mine/lib:"),
            ("PATH", "/tmp/.mount_Claake/usr/bin:/usr/local/bin:/usr/bin"),
            ("PYTHONHOME", "/tmp/.mount_Claake/usr/"),
            ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
        ];
        let changes = outside(Path::new("/tmp/.mount_Claake"), variables.iter().map(|(name, value)| (name.into(), value.into())));
        let mut changes: Vec<_> = changes.iter().map(|(name, value)| (name.to_str().unwrap(), value.as_deref().and_then(OsStr::to_str))).collect();
        changes.sort_unstable();
        assert_eq!(changes, [
            ("APPDIR", None),
            ("GDK_BACKEND", None),
            ("GTK_PATH", None),
            ("GTK_THEME", None),
            ("LD_LIBRARY_PATH", Some("/opt/mine/lib")),
            ("PATH", Some("/usr/local/bin:/usr/bin")),
            ("PYTHONHOME", None),
        ]);
    }
}
