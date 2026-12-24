//! Start at login (#270, the owner's direction of 2026-12-23): an opt-in setting, off by default,
//! that registers the companion with the OS so it is already running when a call starts. The
//! registration itself is the setting: nothing is stored in settings.json, so the toggle always
//! shows what the OS will do, even after the person removed the entry in the OS's own settings.
//!
//! - macOS: the app's own login item through `SMAppService.mainAppService` (macOS 13+). The
//!   registration belongs to the app bundle, so an update in place keeps it and deleting the app
//!   leaves no entry behind. macOS may list it as needing approval in System Settings, Login Items.
//! - Linux: an XDG autostart entry, `$XDG_CONFIG_HOME/autostart/<bundle id>.desktop`, that runs
//!   the companion with [`QUIET_ARG`]. For the AppImage it names the AppImage (`$APPIMAGE`), not
//!   the binary inside its temporary mount. `TryExec` makes desktops skip it once the app is
//!   uninstalled, and every launch rewrites it with the current path, so a moved AppImage or an
//!   update does not leave it pointing at an old one.
//! - Windows: not offered yet; it follows in its own change, with the installer's uninstall step.
//!
//! A login launch starts quietly: the window stays hidden (the detector still runs, and a call
//! brings the window forward as it always does), nothing prompts, and opening the app shows the
//! usual window, with "not connected" when it was never set up.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// The argument a Linux login launch carries, so the companion starts with its window hidden.
pub const QUIET_ARG: &str = "--autostart";

/// The XDG autostart entry's file name: the bundle identifier, as the spec suggests.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const DESKTOP_FILE: &str = "dev.hivecommons.quorum-companion.desktop";

/// What the window shows for the "Start at login" setting.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Status {
    /// False on a platform this build cannot register on; the window then hides the setting.
    pub supported: bool,
    /// The OS will start the companion at the next login.
    pub enabled: bool,
    /// macOS: registered, but the person still has to allow it in System Settings, Login Items.
    pub needs_approval: bool,
}

/// True when this process was started by the OS at login, so the window stays hidden. On macOS
/// a login item gets no arguments; the open-application Apple Event says whether it was launched
/// as a login item, and it can only be read while the app finishes launching (`RunEvent::Ready`).
pub fn launched_at_login(args: impl IntoIterator<Item = String>) -> bool {
    quiet_arg(args) || platform::launched_as_login_item()
}

fn quiet_arg(args: impl IntoIterator<Item = String>) -> bool {
    args.into_iter().skip(1).any(|a| a == QUIET_ARG)
}

pub fn status() -> Result<Status, String> {
    platform::status()
}

/// Turns start at login on or off and returns the OS's answer. Turning it off removes the entry.
pub fn set(enabled: bool) -> Result<Status, String> {
    platform::set(enabled)?;
    platform::status()
}

/// Rewrites an existing registration with this launch's path (Linux), so an update or a moved
/// AppImage cannot leave the entry starting an old copy. Never creates one.
pub fn refresh() -> Result<(), String> {
    platform::refresh()
}

/// The XDG autostart entry for `exe`. Exec quoting follows the Desktop Entry spec: the path is
/// quoted, with `"`, `` ` ``, `$` and `\` backslash-escaped, and then the value as a whole is
/// string-escaped (every `\` doubled); `%` is a field code and is written as `%%`.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn desktop_entry(exe: &Path) -> Result<String, String> {
    let path = exe
        .to_str()
        .ok_or("the app's path is not valid UTF-8, so no autostart entry can name it")?;
    if path.contains(['\n', '\r']) {
        return Err("the app's path contains a line break".into());
    }
    let mut quoted = String::with_capacity(path.len() + 2);
    quoted.push('"');
    for c in path.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    let exec = quoted.replace('\\', "\\\\").replace('%', "%%");
    let try_exec = path.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Quorum Companion\n\
         Comment=Starts Quorum Companion quietly at login, so it notices your calls\n\
         Exec={exec} {QUIET_ARG}\n\
         TryExec={try_exec}\n\
         Terminal=false\n\
         NoDisplay=true\n\
         X-GNOME-Autostart-enabled=true\n"
    ))
}

/// Writes the entry by a temporary file renamed over the old one, as settings.rs does.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn write_entry(dir: &Path, exe: &Path) -> Result<(), String> {
    let body = desktop_entry(exe)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = dir.join(DESKTOP_FILE);
    let tmp = dir.join(format!("{DESKTOP_FILE}.tmp"));
    fs::write(&tmp, body).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &file).map_err(|e| e.to_string())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn remove_entry(dir: &Path) -> Result<(), String> {
    match fs::remove_file(dir.join(DESKTOP_FILE)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn entry_exists(dir: &Path) -> bool {
    dir.join(DESKTOP_FILE).is_file()
}

/// "Absolute" in the POSIX world these paths come from (`$XDG_CONFIG_HOME`, `$HOME`, an
/// AppImage's `$APPIMAGE`): a leading `/`. `Path::is_absolute` would also demand a drive
/// prefix on Windows, where the helpers never run but their tests do.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn is_posix_absolute(p: &Path) -> bool {
    p.components().next() == Some(std::path::Component::RootDir)
}

/// `$XDG_CONFIG_HOME/autostart`, or `~/.config/autostart` when it is unset or not absolute.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn autostart_dir(xdg_config_home: Option<String>, home: Option<String>) -> Option<PathBuf> {
    let config = xdg_config_home
        .map(PathBuf::from)
        .filter(|p| is_posix_absolute(p))
        .or_else(|| {
            home.map(PathBuf::from)
                .filter(|p| is_posix_absolute(p))
                .map(|h| h.join(".config"))
        })?;
    Some(config.join("autostart"))
}

/// The file the entry starts: the AppImage itself when running from one (its binary lives in a
/// temporary mount that is gone after logout), otherwise this executable.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn launch_target(appimage: Option<String>, exe: PathBuf) -> PathBuf {
    appimage
        .map(PathBuf::from)
        .filter(|p| is_posix_absolute(p))
        .unwrap_or(exe)
}

#[cfg(target_os = "linux")]
mod platform {
    use super::*;

    fn dir() -> Result<PathBuf, String> {
        autostart_dir(
            std::env::var("XDG_CONFIG_HOME").ok(),
            std::env::var("HOME").ok(),
        )
        .ok_or_else(|| "neither XDG_CONFIG_HOME nor HOME is set".to_string())
    }

    fn target() -> Result<PathBuf, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(launch_target(std::env::var("APPIMAGE").ok(), exe))
    }

    pub fn launched_as_login_item() -> bool {
        false
    }

    pub fn status() -> Result<Status, String> {
        Ok(Status {
            supported: true,
            enabled: entry_exists(&dir()?),
            needs_approval: false,
        })
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let dir = dir()?;
        if enabled {
            write_entry(&dir, &target()?)
        } else {
            remove_entry(&dir)
        }
    }

    pub fn refresh() -> Result<(), String> {
        let dir = dir()?;
        if entry_exists(&dir) {
            write_entry(&dir, &target()?)
        } else {
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use super::Status;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Bool};

    // SMAppService lives in ServiceManagement; Foundation (NSAppleEventManager) is linked by Tauri.
    #[link(name = "ServiceManagement", kind = "framework")]
    extern "C" {}

    // SMAppServiceStatus values.
    const ENABLED: isize = 1;
    const REQUIRES_APPROVAL: isize = 2;

    fn main_app() -> Result<*mut AnyObject, String> {
        let class = AnyClass::get(c"SMAppService").ok_or("SMAppService is not available")?;
        // SAFETY: +[SMAppService mainAppService] takes no arguments and returns an object.
        let service: *mut AnyObject = unsafe { msg_send![class, mainAppService] };
        if service.is_null() {
            Err("SMAppService returned no service for this app".into())
        } else {
            Ok(service)
        }
    }

    fn raw_status() -> Result<isize, String> {
        let service = main_app()?;
        // SAFETY: -[SMAppService status] returns an SMAppServiceStatus (NSInteger).
        Ok(unsafe { msg_send![service, status] })
    }

    pub fn status() -> Result<Status, String> {
        let raw = raw_status()?;
        Ok(Status {
            supported: true,
            enabled: raw == ENABLED || raw == REQUIRES_APPROVAL,
            needs_approval: raw == REQUIRES_APPROVAL,
        })
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let service = main_app()?;
        let none: *mut *mut AnyObject = std::ptr::null_mut();
        // SAFETY: both selectors take an optional `NSError **` (null: no error object wanted)
        // and return BOOL.
        let ok: Bool = unsafe {
            if enabled {
                msg_send![service, registerAndReturnError: none]
            } else {
                msg_send![service, unregisterAndReturnError: none]
            }
        };
        if ok.as_bool() {
            return Ok(());
        }
        // Unregistering an app that is not registered fails, but it is already off.
        if !enabled && !status()?.enabled {
            return Ok(());
        }
        let raw = raw_status().unwrap_or(-1);
        let place = "System Settings, General, Login Items";
        Err(if enabled {
            format!("macOS refused to add the login item (status {raw}): see {place}")
        } else {
            format!("macOS refused to remove the login item (status {raw}): see {place}")
        })
    }

    pub fn refresh() -> Result<(), String> {
        // The registration belongs to the bundle; nothing names a path that could go stale.
        Ok(())
    }

    /// `kAEOpenApplication` with `keyAEPropData` = `keyAELaunchedAsLogInItem`: the open event
    /// loginwindow sends a login item. Any failure reads as "not a login launch", which only
    /// means the window shows, as it did before this setting existed.
    pub fn launched_as_login_item() -> bool {
        let Some(class) = AnyClass::get(c"NSAppleEventManager") else {
            return false;
        };
        // SAFETY: every selector below is a documented NSAppleEventManager or
        // NSAppleEventDescriptor accessor; each object is checked for nil before use.
        unsafe {
            let manager: *mut AnyObject = msg_send![class, sharedAppleEventManager];
            if manager.is_null() {
                return false;
            }
            let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
            if event.is_null() {
                return false;
            }
            let id: u32 = msg_send![event, eventID];
            if id != super::fourcc(b"oapp") {
                return false;
            }
            let prop: *mut AnyObject =
                msg_send![event, paramDescriptorForKeyword: super::fourcc(b"prop")];
            if prop.is_null() {
                return false;
            }
            let value: u32 = msg_send![prop, enumCodeValue];
            value == super::fourcc(b"lgit")
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
mod platform {
    use super::Status;

    pub fn launched_as_login_item() -> bool {
        false
    }

    pub fn status() -> Result<Status, String> {
        Ok(Status::default())
    }

    pub fn set(_enabled: bool) -> Result<(), String> {
        Err("starting at login is not available on this platform yet".into())
    }

    pub fn refresh() -> Result<(), String> {
        Ok(())
    }
}

/// An Apple Event four-character code as the `u32` the Apple Event Manager uses.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    /// The value of one `key=` line in an entry.
    fn field<'a>(entry: &'a str, key: &str) -> &'a str {
        let prefix = format!("{key}=");
        let line = entry.lines().find(|l| l.starts_with(&prefix));
        &line.expect("the entry has the key")[prefix.len()..]
    }

    #[test]
    fn only_the_quiet_argument_marks_a_login_launch() {
        assert!(quiet_arg(args(&["qc", "--autostart"])));
        assert!(!quiet_arg(args(&["qc"])));
        // The program path itself never counts, even if it were spelled like the flag.
        assert!(!quiet_arg(args(&["--autostart"])));
        assert!(!quiet_arg(args(&["qc", "--autostart=1"])));
    }

    #[test]
    fn the_entry_runs_the_app_quietly_and_is_skipped_once_it_is_gone() {
        let entry = desktop_entry(Path::new("/usr/bin/qc")).unwrap();
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert_eq!(field(&entry, "Type"), "Application");
        assert_eq!(field(&entry, "Exec"), "\"/usr/bin/qc\" --autostart");
        // Desktops skip an autostart entry whose TryExec is missing: an uninstalled app is not
        // started, even though the file in the person's home survives the package removal.
        assert_eq!(field(&entry, "TryExec"), "/usr/bin/qc");
    }

    #[test]
    fn exec_quotes_and_escapes_awkward_paths() {
        let path = Path::new("/home/a b/$x\"y`z\\w%1.AppImage");
        let entry = desktop_entry(path).unwrap();
        let exec = r#""/home/a b/\\$x\\"y\\`z\\\\w%%1.AppImage" --autostart"#;
        let try_exec = r#"/home/a b/$x"y`z\\w%1.AppImage"#;
        assert_eq!(field(&entry, "Exec"), exec);
        assert_eq!(field(&entry, "TryExec"), try_exec);
        assert!(desktop_entry(Path::new("/tmp/a\nExec=evil")).is_err());
    }

    #[test]
    fn enabling_writes_the_entry_and_disabling_removes_it() {
        let dir = std::env::temp_dir().join(format!("qc-autostart-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(!entry_exists(&dir));
        // Removing an entry that is not there is already off, not an error.
        remove_entry(&dir).unwrap();
        write_entry(&dir, Path::new("/opt/old/qc")).unwrap();
        assert!(entry_exists(&dir));
        // Rewriting (the per-launch refresh) replaces the path and leaves no temporary file.
        write_entry(&dir, Path::new("/opt/new/qc")).unwrap();
        let body = fs::read_to_string(dir.join(DESKTOP_FILE)).unwrap();
        assert_eq!(field(&body, "TryExec"), "/opt/new/qc");
        assert!(!dir.join(format!("{DESKTOP_FILE}.tmp")).exists());
        remove_entry(&dir).unwrap();
        assert!(!entry_exists(&dir));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_autostart_directory_follows_xdg_config_home() {
        let home = || Some("/home/a".to_string());
        let fallback = Some(PathBuf::from("/home/a/.config/autostart"));
        assert_eq!(
            autostart_dir(Some("/cfg".into()), home()),
            Some(PathBuf::from("/cfg/autostart"))
        );
        // A relative XDG_CONFIG_HOME is invalid per the spec and falls back to ~/.config.
        assert_eq!(autostart_dir(Some("cfg".into()), home()), fallback);
        assert_eq!(autostart_dir(None, home()), fallback);
        assert_eq!(autostart_dir(None, None), None);
    }

    #[test]
    fn an_appimage_launch_names_the_appimage_not_its_mount() {
        let m = PathBuf::from("/tmp/.mount_QuorumXYZ/usr/bin/quorum-companion");
        let appimage = Some("/a/Q.AppImage".to_string());
        let target = launch_target(appimage, m.clone());
        assert_eq!(target, PathBuf::from("/a/Q.AppImage"));
        assert_eq!(launch_target(None, m.clone()), m);
        assert_eq!(launch_target(Some(String::new()), m.clone()), m);
    }

    #[test]
    fn four_character_codes_match_the_apple_event_constants() {
        assert_eq!(fourcc(b"oapp"), 0x6F61_7070); // kAEOpenApplication
        assert_eq!(fourcc(b"prop"), 0x7072_6F70); // keyAEPropData
        assert_eq!(fourcc(b"lgit"), 0x6C67_6974); // keyAELaunchedAsLogInItem
    }
}
