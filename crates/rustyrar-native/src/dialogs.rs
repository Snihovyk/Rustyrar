use crate::i18n::{Language, tr};
use std::path::PathBuf;

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn open_archive_dialog(lang: Language) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr(lang, "Open Archive — RustyRAR"))
        .add_filter(
            tr(lang, "Archives"),
            &["zip", "rar", "7z", "tar", "gz", "tgz", "zst", "001", "r00",
              "iso", "cab", "xz", "txz", "bz2", "tbz2", "wim", "msi", "arj", "lzh", "lzma", "rpm", "deb", "cpio", "dmg", "img", "vhd", "vhdx"],
        )
        .add_filter(tr(lang, "All files"), &["*"])
        .pick_file()
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn pick_files_dialog(lang: Language) -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr(lang, "Select Files to Compress"))
        .pick_files()
        .unwrap_or_default()
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn pick_folder_dialog(lang: Language, title_key: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr(lang, title_key))
        .pick_folder()
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn save_archive_dialog(lang: Language, default_name: &str, ext: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr(lang, "Save Archive — RustyRAR"))
        .set_file_name(default_name)
        .add_filter(tr(lang, "Archive"), &[ext])
        .save_file()
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub fn pick_rar_exe_dialog(lang: Language) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(tr(lang, "Select WinRAR Rar.exe"))
        .pick_file()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn open_archive_dialog(_lang: Language) -> Option<PathBuf> { None }
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn pick_files_dialog(_lang: Language) -> Vec<PathBuf> { Vec::new() }
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn pick_folder_dialog(_lang: Language, _title_key: &str) -> Option<PathBuf> { None }
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn save_archive_dialog(_lang: Language, _default_name: &str, _ext: &str) -> Option<PathBuf> { None }
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
pub fn pick_rar_exe_dialog(_lang: Language) -> Option<PathBuf> { None }
