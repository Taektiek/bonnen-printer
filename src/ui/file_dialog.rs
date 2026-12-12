use std::path::PathBuf;
use std::process::Command;

/// Open a native Linux file-open dialog via `zenity` or `kdialog`.
pub fn pick_open_file(title: &str, filter_label: &str, extensions: &[&str]) -> Option<PathBuf> {
    let pattern_space = extensions
        .iter()
        .map(|e| format!("*.{e}"))
        .collect::<Vec<_>>()
        .join(" ");

    // Try zenity first
    if let Ok(out) = Command::new("zenity")
        .args([
            "--file-selection",
            "--title",
            title,
            "--file-filter",
            &format!("{filter_label} | {pattern_space}"),
            "--file-filter",
            "Alle bestanden | *",
        ])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
        return None;
    }

    // Fallback to kdialog
    if let Ok(out) = Command::new("kdialog")
        .args([
            "--getopenfilename",
            ".",
            &format!("{pattern_space} | {filter_label}"),
            "--title",
            title,
        ])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}

/// Open a native Linux file-save dialog via `zenity` or `kdialog`.
pub fn pick_save_file(title: &str, default_name: &str) -> Option<PathBuf> {
    if let Ok(out) = Command::new("zenity")
        .args([
            "--file-selection",
            "--save",
            "--confirm-overwrite",
            "--title",
            title,
            "--filename",
            default_name,
        ])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
        return None;
    }

    if let Ok(out) = Command::new("kdialog")
        .args(["--getsavefilename", default_name, "--title", title])
        .output()
    {
        if out.status.success() {
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !p.is_empty() {
                return Some(PathBuf::from(p));
            }
        }
    }
    None
}
