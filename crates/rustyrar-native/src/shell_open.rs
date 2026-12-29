#![cfg(windows)]
//! Confirm box and "open with the default program".

use std::os::windows::ffi::OsStrExt;

#[link(name = "user32")]
unsafe extern "system" {
    fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, title: *const u16, flags: u32) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: *mut core::ffi::c_void,
        verb: *const u16,
        file: *const u16,
        params: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut core::ffi::c_void, model: u32) -> i32;
}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// Yes/No box before a program from an archive runs. "No" is the default.
pub fn confirm(text: &str) -> bool {
    let text = wide(std::ffi::OsStr::new(text));
    let title = wide(std::ffi::OsStr::new("RustyRAR"));
    // MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2, and IDYES is 6.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x4 | 0x30 | 0x100) == 6 }
}

/// Opens a file as a double click in Explorer does. It runs on its own thread,
/// so a shell dialog never re-enters the window's message handler.
pub fn open(file: &std::path::Path) -> bool {
    let file = file.to_path_buf();
    std::thread::spawn(move || {
        let path = wide(file.as_os_str());
        let dir = file.parent().map(|d| wide(d.as_os_str()));
        let dir_ptr = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        let null = std::ptr::null();
        // COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE. SW_SHOWNORMAL is 1.
        unsafe {
            CoInitializeEx(std::ptr::null_mut(), 0x2 | 0x4);
            ShellExecuteW(std::ptr::null_mut(), null, path.as_ptr(), null, dir_ptr, 1);
        }
    });
    true
}
