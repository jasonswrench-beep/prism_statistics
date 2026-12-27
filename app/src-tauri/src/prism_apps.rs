//! The buttons that open the other Prism apps: Prism Power, Prism Meta, Prism SEM and Prism Reliability.
//!
//! Each is a program of its own. A button starts it when it is on this computer. When it isn't, the button opens Prism Hub,
//! which lists and installs every Prism app, or, without the hub, the hub's download page in the person's own browser.
//! Nothing is sent, and this program itself makes no connection.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Where Prism Hub is downloaded.
const HUB_PAGE: &str = "https://github.com/jasonswrench-beep/prism-hub/releases/latest";

pub struct PrismApp {
    pub id: &'static str,
    /// Its name, which is also the folder its installer makes and the name Windows lists it by.
    pub name: &'static str,
    /// Its program file, without `.exe`.
    program: &'static str,
    /// Whether it has a Mac version. Without one there is nothing to open or to get on a Mac.
    mac: bool,
}

/// The apps the buttons are for. The names and program files are those in Prism Hub's list (openstage-hub, brands/prism/apps.json).
pub const APPS: &[PrismApp] = &[
    PrismApp { id: "power", name: "Prism Power", program: "prism-power-app", mac: false },
    PrismApp { id: "meta", name: "Prism Meta", program: "prism-meta", mac: true },
    PrismApp { id: "sem", name: "Prism SEM", program: "prism-sem", mac: false },
    PrismApp { id: "reliability", name: "Prism Reliability", program: "prism-reliability-app", mac: true },
];

const HUB: PrismApp = PrismApp { id: "hub", name: "Prism Hub", program: "prism-hub", mac: true };

/// The app with this id, if it can be had on this kind of computer.
pub fn app(id: &str) -> Option<&'static PrismApp> {
    APPS.iter().find(|a| a.id == id).filter(|a| a.mac || !cfg!(target_os = "macos"))
}

/// Where the app is on this computer, if it is.
pub fn find(app: &PrismApp) -> Option<PathBuf> {
    // Prism Reliability also writes down where it was last started from.
    if app.id == "reliability" {
        if let Some(program) = crate::reliability_app::find() {
            return Some(program);
        }
    }
    find_in(&folders(app), app.program)
}

/// The folders the app can be in: the one Windows lists it in, then the one its installer offers.
fn folders(app: &PrismApp) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        let inside = format!("Applications/{}.app/Contents/MacOS", app.name);
        let own = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(&inside));
        return std::iter::once(Path::new("/").join(&inside)).chain(own).collect();
    }
    let usual = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|p| p.is_absolute()).map(|p| p.join(app.name));
    listed_folder(app.name).into_iter().chain(usual).collect()
}

fn find_in(folders: &[PathBuf], program: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{program}.exe") } else { program.to_string() };
    folders.iter().map(|f| f.join(&file)).find(|p| p.is_file())
}

/// The folder in Windows' own list of this person's installed apps, for an app installed somewhere else than usual.
#[cfg(windows)]
fn listed_folder(name: &str) -> Option<PathBuf> {
    let key = windows_registry::CURRENT_USER.open(format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{name}")).ok()?;
    local_folder(&key.get_string("InstallLocation").ok()?)
}

#[cfg(not(windows))]
fn listed_folder(_name: &str) -> Option<PathBuf> {
    None
}

/// A folder as Windows lists it, sometimes in quotes. Only one on a drive with a letter is used, never a network or device path.
#[cfg_attr(not(windows), allow(dead_code))]
fn local_folder(text: &str) -> Option<PathBuf> {
    let path = text.trim().trim_matches('"');
    let b = path.as_bytes();
    (b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')).then(|| PathBuf::from(path))
}

/// What a button did: started the app, or opened Prism Hub or its download page to get it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Did {
    App,
    Hub,
    Page,
}

impl Did {
    pub fn code(self) -> &'static str {
        match self {
            Did::App => "app",
            Did::Hub => "hub",
            Did::Page => "page",
        }
    }
}

/// Starts the app, or else opens the place to get it.
pub fn open(app: &PrismApp) -> Result<Did, String> {
    if let Some(program) = find(app) {
        start(&program).map_err(|e| format!("{} couldn't be started: {e}", app.name))?;
        return Ok(Did::App);
    }
    get()
}

/// Opens Prism Hub, or its download page when the hub isn't on this computer or doesn't start.
pub fn get() -> Result<Did, String> {
    if find(&HUB).is_some_and(|hub| start(&hub).is_ok()) {
        return Ok(Did::Hub);
    }
    if open_page(HUB_PAGE) {
        return Ok(Did::Page);
    }
    Err(format!("Your browser couldn't be opened. Prism Hub, which installs the other Prism apps, is at {HUB_PAGE}"))
}

fn start(program: &Path) -> std::io::Result<()> {
    let mut child = Command::new(program).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Opens a page in the person's own browser. Only the fixed address above is ever given to it.
#[cfg(windows)]
fn open_page(address: &'static str) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(window: *mut std::ffi::c_void, verb: *const u16, file: *const u16, parameters: *const u16, folder: *const u16, show: i32) -> isize;
    }
    const SW_SHOWNORMAL: i32 = 1;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(address));
    // SAFETY: both texts end in a zero and outlive the call; every other pointer may be null. More than 32 means it worked.
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) > 32 }
}

#[cfg(not(windows))]
fn open_page(address: &'static str) -> bool {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    Command::new(opener).arg(address).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_found_in_the_first_folder_that_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let (listed, usual) = (dir.path().join("listed"), dir.path().join("usual"));
        let folders = [listed.clone(), usual.clone()];
        let file = if cfg!(windows) { "prism-hub.exe" } else { "prism-hub" };
        assert_eq!(find_in(&folders, "prism-hub"), None, "neither folder is there");
        for f in &folders {
            std::fs::create_dir_all(f).unwrap();
        }
        std::fs::create_dir(listed.join(file)).unwrap();
        std::fs::write(usual.join(file), "x").unwrap();
        assert_eq!(find_in(&folders, "prism-hub"), Some(usual.join(file)), "a folder of that name is not the program");
        std::fs::remove_dir(listed.join(file)).unwrap();
        std::fs::write(listed.join(file), "x").unwrap();
        assert_eq!(find_in(&folders, "prism-hub"), Some(listed.join(file)), "the folder Windows lists comes first");
    }

    #[test]
    fn only_a_folder_on_a_drive_with_a_letter_is_taken_from_windows_list() {
        assert_eq!(local_folder(r#""D:\Apps\Prism Hub""#), Some(PathBuf::from(r"D:\Apps\Prism Hub")));
        assert_eq!(local_folder(r"C:\Prism Hub"), Some(PathBuf::from(r"C:\Prism Hub")));
        for bad in ["", "\"\"", r"\\example.invalid\share\Prism Hub", r"\\?\C:\Prism Hub", "Prism Hub", r"C:\"] {
            assert_eq!(local_folder(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_app_with_no_mac_version_is_not_offered_on_a_mac() {
        for a in APPS {
            assert_eq!(app(a.id).is_some(), a.mac || !cfg!(target_os = "macos"), "{}", a.name);
        }
        assert!(app("hub").is_none() && app("other").is_none());
    }
}
