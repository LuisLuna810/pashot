//! Rutas XDG y nombres de fichero de las capturas.
use std::path::{Path, PathBuf};

use anyhow::Context;

pub struct CapturePaths {
    pub final_png: PathBuf,
    pub original_png: PathBuf,
}

fn project_dirs() -> anyhow::Result<directories::ProjectDirs> {
    directories::ProjectDirs::from("io.github", "LuisLuna810", crate::BIN_NAME)
        .context("no se pudo determinar el directorio personal")
}

/// `<carpeta de imágenes XDG>/Pashot`.
pub fn captures_root() -> anyhow::Result<PathBuf> {
    let dirs = directories::UserDirs::new().context("no se pudo determinar el directorio personal")?;
    let pictures = dirs
        .picture_dir()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| dirs.home_dir().join("Pictures"));
    Ok(pictures.join(crate::APP_NAME))
}

/// `~/.local/share/pashot`.
pub fn data_dir() -> anyhow::Result<PathBuf> {
    Ok(project_dirs()?.data_dir().to_path_buf())
}

/// `~/.cache/pashot`.
pub fn cache_dir() -> anyhow::Result<PathBuf> {
    Ok(project_dirs()?.cache_dir().to_path_buf())
}

/// Rutas `root/AAAA/MM/AAAA-MM-DD_HH-MM-SS[.orig].png`, con sufijo `-2`, `-3`… si ya existen.
pub fn capture_paths(root: &Path, at: chrono::NaiveDateTime) -> CapturePaths {
    let dir = root.join(at.format("%Y").to_string()).join(at.format("%m").to_string());
    let stem = at.format("%Y-%m-%d_%H-%M-%S").to_string();
    let mut n = 1;
    loop {
        let base = if n == 1 { stem.clone() } else { format!("{stem}-{n}") };
        let final_png = dir.join(format!("{base}.png"));
        let original_png = dir.join(format!("{base}.orig.png"));
        if !final_png.exists() && !original_png.exists() {
            return CapturePaths { final_png, original_png };
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> chrono::NaiveDateTime {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap().and_hms_opt(10, 32, 5).unwrap()
    }

    #[test]
    fn capture_paths_layout() {
        let root = tempfile::tempdir().unwrap();
        let p = capture_paths(root.path(), at());
        assert_eq!(p.final_png, root.path().join("2026/12/2026-12-11_10-32-05.png"));
        assert_eq!(p.original_png, root.path().join("2026/12/2026-12-11_10-32-05.orig.png"));
    }

    #[test]
    fn capture_paths_same_second_no_collision() {
        let root = tempfile::tempdir().unwrap();
        let p1 = capture_paths(root.path(), at());
        std::fs::create_dir_all(p1.final_png.parent().unwrap()).unwrap();
        std::fs::write(&p1.final_png, b"x").unwrap();
        let p2 = capture_paths(root.path(), at());
        assert_eq!(p2.final_png, root.path().join("2026/12/2026-12-11_10-32-05-2.png"));
        assert_eq!(p2.original_png, root.path().join("2026/12/2026-12-11_10-32-05-2.orig.png"));
    }
}
