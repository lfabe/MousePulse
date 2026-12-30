//! Launch the same desktop UI as the Logi Options+ Start menu shortcut.
//! Look up the desktop executable on panel/settings entry, never on a timer.
//! Never search PATH or start the agent or updater.
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
    ptr::null_mut,
};
use windows_sys::{
    core::GUID,
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, SHGetKnownFolderPath},
    },
};

fn program_files(id: GUID) -> Option<PathBuf> {
    let mut raw = null_mut();
    // The shell allocates a terminated UTF-16 string with the COM allocator.
    unsafe {
        let hr = SHGetKnownFolderPath(&id, 0, null_mut(), &mut raw);
        let path = (hr >= 0 && !raw.is_null())
            .then(|| PathBuf::from(OsString::from_wide(windows::core::PWSTR(raw).as_wide())));
        CoTaskMemFree(raw.cast());
        path
    }
}

fn candidates(roots: impl IntoIterator<Item = PathBuf>) -> impl Iterator<Item = PathBuf> {
    roots
        .into_iter()
        .filter(|root| {
            root.is_absolute()
                && matches!(root.components().next(),
            Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_)))
        })
        .map(|root| root.join("LogiOptionsPlus").join("logioptionsplus.exe"))
}

pub fn find() -> Option<PathBuf> {
    find_in(
        [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
            .into_iter()
            .filter_map(program_files),
    )
}

fn find_in(roots: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates(roots).find(|path| path.is_file())
}

pub fn launch(exe: &Path, demo: bool) -> io::Result<()> {
    // The desktop app can be uninstalled while the popup is open.
    if !exe.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    if demo {
        return Ok(());
    }
    Command::new(exe)
        .current_dir(exe.parent().ok_or(io::ErrorKind::InvalidInput)?)
        .spawn()
        .map(drop)
}

#[test]
fn only_absolute_paths_to_the_desktop_app() {
    let paths: Vec<_> = candidates([
        PathBuf::from("."),
        PathBuf::from(r"C:relative"),
        PathBuf::from(r"\\server\share"),
        PathBuf::from(r"C:\Program Files"),
    ])
    .collect();
    assert_eq!(
        paths,
        [PathBuf::from(
            r"C:\Program Files\LogiOptionsPlus\logioptionsplus.exe"
        )]
    );
}

#[test]
fn only_the_desktop_executable_enables_the_shortcut() {
    assert!(find_in([]).is_none());
    let root = std::env::temp_dir().join(format!("mousepulse-logi-{}", std::process::id()));
    let folder = root.join("LogiOptionsPlus");
    let agent = folder.join("logioptionsplus_agent.exe");
    let app = folder.join("logioptionsplus.exe");
    let locate = || find_in([root.clone()]);
    std::fs::create_dir(&root).unwrap();
    assert!(locate().is_none());
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(&agent, []).unwrap();
    assert!(locate().is_none());
    std::fs::write(&app, []).unwrap();
    assert_eq!(locate().as_ref(), Some(&app));
    assert!(launch(&app, true).is_ok());
    std::fs::remove_file(&app).unwrap();
    assert!(locate().is_none());
    for demo in [true, false] {
        assert_eq!(
            launch(&app, demo).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
    std::fs::remove_file(agent).unwrap();
    std::fs::remove_dir(folder).unwrap();
    std::fs::remove_dir(root).unwrap();
}
