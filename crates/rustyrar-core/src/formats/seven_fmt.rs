//! Formats that RustyRAR cannot read itself (ISO, CAB, XZ, BZIP2, WIM, MSI, ...).
//! They go to the 7-Zip engine (`7z.exe` + `7z.dll`) installed next to the app.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::model::{
    ArchiveEntry, ArchiveFormat, ArchiveListing, OperationSummary, PreviewContent, TestSummary,
};
use crate::progress::{CancelToken, ProgressTracker};
use crate::security::normalize_archive_entry_path;
use crate::zone_mark::ZoneMark;
use crate::RustyRarError;

fn engine() -> PathBuf {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("7z.exe")));
    let installed = std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("7-Zip").join("7z.exe"));
    [beside, installed]
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("7z"))
}

fn command(verb: &str, password: Option<&str>) -> Command {
    let mut c = Command::new(engine());
    // `-p` is always given, so 7-Zip never waits for a password on the console.
    c.arg(verb)
        .arg(format!("-p{}", password.unwrap_or_default()))
        .arg("-sccUTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

fn failure(text: &str, password: Option<&str>) -> RustyRarError {
    if text.contains("Wrong password") {
        if password.is_some() {
            RustyRarError::InvalidPassword
        } else {
            RustyRarError::PasswordRequired
        }
    } else {
        let line = text.lines().find(|l| l.contains("ERROR") || l.contains("Error"));
        RustyRarError::UnsupportedFormat(line.unwrap_or("7-Zip could not read this file").to_owned())
    }
}

pub fn list(path: &Path, password: Option<&str>) -> Result<ArchiveListing, RustyRarError> {
    let out = command("l", password).arg("-slt").arg("--").arg(path).output()?;
    let text = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    if !matches!(out.status.code(), Some(0 | 1)) {
        let all = format!("{text}\n{}", String::from_utf8_lossy(&out.stderr));
        return Err(failure(&all, password));
    }
    let body = text.split_once("\n----------\n").map(|x| x.1).unwrap_or_default();
    let mut entries = Vec::new();
    for block in body.split("\n\n").filter(|b| !b.trim().is_empty()) {
        let get = |key: &str| {
            block
                .lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(" = "))
                .filter(|v| !v.is_empty())
        };
        // A single compressed stream (.xz, .bz2) may carry no name of its own.
        let raw = match get("Path") {
            Some(p) => p.to_owned(),
            None => path.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        };
        let norm = normalize_archive_entry_path(&raw)?;
        let norm = norm.trim_end_matches('/').to_owned();
        if norm.is_empty() {
            continue;
        }
        let is_dir = get("Folder") == Some("+") || get("Attributes").is_some_and(|a| a.starts_with('D'));
        let (parent, name) = norm.rsplit_once('/').unwrap_or(("", &norm));
        let size: u64 = get("Size").and_then(|v| v.parse().ok()).unwrap_or(0);
        let packed: Option<u64> = get("Packed Size").and_then(|v| v.parse().ok());
        entries.push(ArchiveEntry {
            name: name.to_owned(),
            parent: parent.to_owned(),
            is_dir,
            size,
            compressed_size: packed,
            ratio: packed
                .filter(|_| size > 0)
                .map(|p| (100.0 - p as f64 / size as f64 * 100.0).clamp(0.0, 100.0)),
            modified: get("Modified").map(|m| format!("{}Z", m.replacen(' ', "T", 1))),
            encrypted: get("Encrypted") == Some("+"),
            method: get("Method").map(str::to_owned),
            crc32: get("CRC").and_then(|v| u32::from_str_radix(v, 16).ok()),
            path: norm.clone(),
        });
    }
    let archive_size = fs::metadata(path)?.len();
    let label = path.extension().unwrap_or_default().to_string_lossy().to_uppercase();
    Ok(ArchiveListing {
        archive_path: path.to_path_buf(),
        format: ArchiveFormat::Other,
        format_label: label,
        archive_size,
        volume_count: 1,
        total_uncompressed: entries.iter().map(|e| e.size).sum(),
        total_compressed: archive_size,
        entry_count: entries.iter().filter(|e| !e.is_dir).count(),
        folder_count: entries.iter().filter(|e| e.is_dir).count(),
        has_encrypted_entries: entries.iter().any(|e| e.encrypted),
        entries,
        name_encoding: None,
    })
}

/// Runs 7-Zip, moves the progress bar from its percent output and stops it on cancel.
fn run_prepared(
    mut cmd: Command,
    password: Option<&str>,
    total: u64,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<(), RustyRarError> {
    let mut child = cmd.spawn()?;
    let mut stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = stderr.read_to_end(&mut s);
        String::from_utf8_lossy(&s).into_owned()
    });
    let mut stdout = child.stdout.take().expect("piped");
    let mut buf = [0u8; 512];
    let (mut number, mut done) = (0u64, 0u64);
    loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(RustyRarError::Cancelled);
        }
        let n = stdout.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            match b {
                b'0'..=b'9' => number = number.saturating_mul(10).saturating_add(u64::from(b - b'0')),
                b'%' => {
                    let now = (total as u128 * u128::from(number.min(100)) / 100) as u64;
                    tracker.inc_bytes(now.saturating_sub(done));
                    done = done.max(now);
                    number = 0;
                }
                _ => number = 0,
            }
        }
    }
    let status = child.wait()?;
    let text = errors.join().unwrap_or_default();
    if matches!(status.code(), Some(0 | 1)) {
        tracker.inc_bytes(total.saturating_sub(done));
        Ok(())
    } else {
        Err(failure(&text, password))
    }
}

pub fn extract(
    archive: &Path,
    dest: &Path,
    password: Option<&str>,
    selected: &[String],
    overwrite: bool,
    mark: &ZoneMark,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    cancel.check()?;
    // The listing also rejects entry names that would leave the destination.
    let listing = list(archive, password)?;
    let wanted: Vec<&ArchiveEntry> = listing
        .entries
        .iter()
        .filter(|e| {
            selected.is_empty()
                || selected.iter().any(|s| {
                    let s = s.trim_end_matches('/');
                    e.path == s || e.path.starts_with(&format!("{s}/"))
                })
        })
        .collect();
    let files = wanted.iter().filter(|e| !e.is_dir).count() as u64;
    let bytes: u64 = wanted.iter().map(|e| e.size).sum();
    tracker.set_totals(files, bytes);
    fs::create_dir_all(dest)?;
    let mut out = std::ffi::OsString::from("-o");
    out.push(dest);
    let mut cmd = command("x", password);
    cmd.arg("-y")
        .arg(if overwrite { "-aoa" } else { "-aos" })
        .arg("-spd")
        .arg(out)
        // The progress switch must come before `--`.
        .arg("-bsp1")
        .arg("--")
        .arg(archive)
        .args(selected.iter().map(|s| s.trim_end_matches('/')));
    run_prepared(cmd, password, bytes, tracker, cancel)?;
    // The "from the internet" mark of the archive goes to every extracted file.
    for e in wanted.iter().filter(|e| !e.is_dir) {
        let file = dest.join(&e.path);
        if file.is_file() {
            mark.apply(&file);
        }
    }
    tracker.inc_files(files);
    tracker.finish();
    let elapsed = tracker.elapsed();
    Ok(OperationSummary {
        output_path: dest.to_path_buf(),
        format: ArchiveFormat::Other,
        files_processed: files,
        bytes_processed: bytes,
        elapsed_ms: elapsed.as_millis() as u64,
        average_speed_mb_s: bytes as f64 / 1_048_576.0 / elapsed.as_secs_f64().max(0.001),
        volume_count: 1,
        unmarked_files: 0,
    })
}

pub fn test(
    archive: &Path,
    password: Option<&str>,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<TestSummary, RustyRarError> {
    cancel.check()?;
    let listing = list(archive, password)?;
    let (files, bytes) = (listing.entry_count as u64, listing.total_uncompressed);
    tracker.set_totals(files, bytes);
    let mut cmd = command("t", password);
    cmd.arg("-bsp1").arg("--").arg(archive);
    run_prepared(cmd, password, bytes, tracker, cancel)?;
    tracker.inc_files(files);
    tracker.finish();
    Ok(TestSummary {
        archive_path: archive.to_path_buf(),
        format: ArchiveFormat::Other,
        files_tested: files,
        bytes_verified: bytes,
        elapsed_ms: tracker.elapsed().as_millis() as u64,
        ok: true,
    })
}

pub fn preview() -> PreviewContent {
    PreviewContent::Binary {
        size: 0,
        hex_head: String::new(),
        message: "No preview for this format. Extract the file to open it.".to_owned(),
    }
}
