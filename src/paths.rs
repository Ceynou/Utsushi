//! Where Utsushi keeps its settings, cache and downloaded reading models on each system, and
//! how it finds its helper programs (Poppler, ImageMagick, libjxl, curl): one shipped beside
//! Utsushi first (the Windows release carries Poppler), else the one on the PATH.

use std::path::PathBuf;
use std::process::Command;

/// The person's home folder (HOME, or USERPROFILE on Windows).
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from)
}

fn base(xdg: &str, windows: &str, mac: &str, unix: &str) -> PathBuf {
    if let Some(p) = std::env::var_os(xdg) {
        return PathBuf::from(p);
    }
    if cfg!(windows) {
        if let Some(p) = std::env::var_os(windows) {
            return PathBuf::from(p);
        }
    }
    match home() {
        Some(h) if cfg!(target_os = "macos") => h.join(mac),
        Some(h) => h.join(unix),
        None => std::env::temp_dir(),
    }
}

/// Settings (settings.json): ~/.config/utsushi, %APPDATA%\utsushi.
pub fn config_dir() -> PathBuf {
    base("XDG_CONFIG_HOME", "APPDATA", "Library/Application Support", ".config").join("utsushi")
}

/// Rendered PDF pages and other things that can be made again: ~/.cache/utsushi,
/// %LOCALAPPDATA%\utsushi\cache.
pub fn cache_dir() -> PathBuf {
    let d = if cfg!(windows) && std::env::var_os("XDG_CACHE_HOME").is_none() {
        base("XDG_CACHE_HOME", "LOCALAPPDATA", "Library/Caches", ".cache").join("utsushi").join("cache")
    } else {
        base("XDG_CACHE_HOME", "LOCALAPPDATA", "Library/Caches", ".cache").join("utsushi")
    };
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Remove half-written page renderings left behind when Utsushi was closed while a PDF page
/// was being rendered (older than an hour, so a running render is never touched).
pub fn clean_cache_leftovers() {
    let Ok(rd) = std::fs::read_dir(cache_dir()) else { return };
    for e in rd.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() > 3600);
        if old && e.file_name().to_string_lossy().starts_with("part-") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Downloaded reading models: ~/.local/share/utsushi, %LOCALAPPDATA%\utsushi.
pub fn data_dir() -> PathBuf {
    base("XDG_DATA_HOME", "LOCALAPPDATA", "Library/Application Support", ".local/share").join("utsushi")
}

/// The folder Utsushi's own program file is in.
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf()))
}

/// A helper program: one shipped beside Utsushi (next to it, or in tools/, poppler/bin,
/// poppler/Library/bin, libjxl/bin) first, else the one found on the PATH.
pub fn tool(name: &str) -> PathBuf {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    if let Some(d) = exe_dir() {
        for sub in ["", "tools", "poppler/bin", "poppler/Library/bin", "libjxl/bin"] {
            let p = if sub.is_empty() { d.join(&file) } else { d.join(sub).join(&file) };
            if p.is_file() && !(sub.is_empty() && name == "utsushi") {
                return p;
            }
        }
    }
    PathBuf::from(name)
}

/// A command for a helper program; on Windows it opens no console window.
pub fn command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(tool(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_tools_are_found() {
        assert!(config_dir().ends_with("utsushi"));
        assert!(cache_dir().exists());
        // a program that isn't shipped beside Utsushi is looked up on the PATH by its name
        assert_eq!(tool("no-such-helper"), PathBuf::from("no-such-helper"));
    }
}
