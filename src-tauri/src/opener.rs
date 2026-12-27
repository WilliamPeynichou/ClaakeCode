//! Asks the computer to open a link, a file or a folder with the program that the user chose for it.

use std::ffi::OsStr;

/// False when nothing opens.
#[cfg(target_os = "macos")]
pub(super) fn opens(target: &OsStr) -> bool {
    std::process::Command::new("open").arg(target).status().is_ok_and(|status| status.success())
}

/// False when nothing opens: `rundll32` and `explorer` do not say it.
#[cfg(windows)]
pub(super) fn opens(target: &OsStr) -> bool {
    use std::{
        os::windows::ffi::OsStrExt,
        ptr::{null, null_mut},
    };
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let target: Vec<u16> = target.encode_wide().chain([0]).collect();
    // SAFETY: `target` ends with a zero and lives longer than the call.
    unsafe { ShellExecuteW(null_mut(), null(), target.as_ptr(), null(), null(), SW_SHOWNORMAL) as usize > 32 }
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(super) use linux::opens;

#[cfg(all(unix, any(not(target_os = "macos"), test)))]
mod linux {
    use std::{
        ffi::{OsStr, OsString},
        path::Path,
        process::{Child, Command},
        time::Duration,
    };

    /// The last one is for Linux inside Windows.
    const OPENERS: [&[&str]; 3] = [&["xdg-open"], &["gio", "open"], &["wslview"]];

    /// False when nothing opens.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(in crate::opener) fn opens(target: &OsStr) -> bool {
        OPENERS.iter().any(|opener| {
            let mut command = Command::new(opener[0]);
            command.args(&opener[1..]).arg(target);
            if let Some(image) = std::env::var_os("APPDIR") {
                leave_image(&mut command, Path::new(&image), std::env::vars_os());
            }
            command.spawn().is_ok_and(has_opened)
        })
    }

    /// An AppImage puts its own libraries and theme in the environment. With them, a program of the
    /// computer may stop at once.
    fn leave_image(command: &mut Command, image: &Path, variables: impl Iterator<Item = (OsString, OsString)>) {
        for (name, value) in variables {
            let (inside, outside): (Vec<_>, Vec<_>) = std::env::split_paths(&value).partition(|path| path.starts_with(image));
            if inside.is_empty() {
                continue;
            }
            match std::env::join_paths(outside.iter().filter(|path| path.is_absolute())) {
                Ok(outside) if !outside.is_empty() => command.env(name, outside),
                _ => command.env_remove(name),
            };
        }
        command.env_remove("GDK_BACKEND").env_remove("GTK_THEME");
    }

    /// Some openers stay as long as the browser is open: after two seconds, all is well.
    fn has_opened(mut opener: Child) -> bool {
        for _ in 0..20 {
            if let Ok(Some(status)) = opener.try_wait() {
                return status.success();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::spawn(move || opener.wait());
        true
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_program_of_the_computer_gets_nothing_from_the_appimage() {
            let variables = [
                ("APPDIR", "/tmp/.mount_Claake"),
                ("GTK_PATH", "/tmp/.mount_Claake//usr/lib/gtk-3.0"),
                ("LD_LIBRARY_PATH", "/tmp/.mount_Claake/usr/lib/:/opt/mine/lib:"),
                ("PATH", "/tmp/.mount_Claake/usr/bin:/usr/local/bin:/usr/bin"),
                ("DBUS_SESSION_BUS_ADDRESS", "unix:path=/run/user/1000/bus"),
            ];
            let mut command = Command::new("true");
            leave_image(&mut command, Path::new("/tmp/.mount_Claake"), variables.iter().map(|(name, value)| (name.into(), value.into())));
            let mut changes: Vec<_> = command.get_envs().map(|(name, value)| (name.to_str().unwrap(), value.and_then(OsStr::to_str))).collect();
            changes.sort_unstable();
            assert_eq!(changes, [
                ("APPDIR", None),
                ("GDK_BACKEND", None),
                ("GTK_PATH", None),
                ("GTK_THEME", None),
                ("LD_LIBRARY_PATH", Some("/opt/mine/lib")),
                ("PATH", Some("/usr/local/bin:/usr/bin")),
            ]);
        }

        #[test]
        fn a_browser_that_stays_open_does_not_hold_claake() {
            let start = std::time::Instant::now();
            assert!(has_opened(Command::new("sleep").arg("30").spawn().unwrap()));
            assert!(start.elapsed() < Duration::from_secs(10));
            assert!(has_opened(Command::new("true").spawn().unwrap()));
            assert!(!has_opened(Command::new("false").spawn().unwrap()), "nothing was opened");
        }
    }
}
