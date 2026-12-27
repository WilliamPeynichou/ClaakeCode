//! Asks the computer to open a link, a file or a folder with the program that the user chose for it.

/// False when nothing opens.
#[cfg(target_os = "macos")]
pub(super) fn opens(target: &std::ffi::OsStr) -> bool {
    std::process::Command::new("open").arg(target).status().is_ok_and(|status| status.success())
}

/// False when nothing opens: `rundll32` and `explorer` do not say it.
#[cfg(windows)]
pub(super) fn opens(target: &std::ffi::OsStr) -> bool {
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
        ffi::OsStr,
        process::{Child, Command},
        time::Duration,
    };

    /// The last one is for Linux inside Windows.
    const OPENERS: [&[&str]; 3] = [&["xdg-open"], &["gio", "open"], &["wslview"]];

    /// False when nothing opens.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub fn opens(target: &OsStr) -> bool {
        OPENERS.iter().any(|opener| {
            let mut command = Command::new(opener[0]);
            claakecode_core::computer::clean(&mut command).args(&opener[1..]).arg(target);
            command.spawn().is_ok_and(has_opened)
        })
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
        fn a_browser_that_stays_open_does_not_hold_claake() {
            let start = std::time::Instant::now();
            assert!(has_opened(Command::new("sleep").arg("30").spawn().unwrap()));
            assert!(start.elapsed() < Duration::from_secs(10));
            assert!(has_opened(Command::new("true").spawn().unwrap()));
            assert!(!has_opened(Command::new("false").spawn().unwrap()), "nothing was opened");
        }
    }
}
