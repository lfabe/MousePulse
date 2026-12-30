//! Launch the same desktop UI as the Logi Options+ Start menu shortcut.
//! Resolve on demand. Never search PATH or start the agent or updater.
use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::{Component, PathBuf, Prefix},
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

pub fn launch() -> io::Result<()> {
    launch_in(
        [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
            .into_iter()
            .filter_map(program_files),
    )
}

fn launch_in(roots: impl IntoIterator<Item = PathBuf>) -> io::Result<()> {
    let exe = candidates(roots)
        .find(|path| path.is_file())
        .ok_or(io::ErrorKind::NotFound)?;
    Command::new(&exe)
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
fn missing_program_files_or_absent_options_is_nonfatal() {
    assert_eq!(launch_in([]).unwrap_err().kind(), io::ErrorKind::NotFound);
    let root = std::env::temp_dir().join(format!("mousepulse-missing-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let result = launch_in([root.clone()]);
    std::fs::remove_dir(root).unwrap();
    assert_eq!(result.unwrap_err().kind(), io::ErrorKind::NotFound);
}
