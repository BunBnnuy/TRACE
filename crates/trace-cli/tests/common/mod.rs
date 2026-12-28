#![allow(dead_code)]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// Directorio temporal exclusivamente sintético, eliminado al finalizar.
pub struct SyntheticDir {
    path: PathBuf,
}

impl SyntheticDir {
    pub fn new(label: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "trace-cli-sintetico-{label}-{}-{nanos}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).expect("crear directorio temporal sintético");
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn join(&self, relative: &str) -> PathBuf {
        self.path.join(relative)
    }

    pub fn mkdir(&self, relative: &str) -> PathBuf {
        let path = self.join(relative);
        fs::create_dir_all(&path).expect("crear subdirectorio sintético");
        path
    }

    pub fn file(&self, relative: &str) -> PathBuf {
        let path = self.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("crear padre sintético");
        }
        fs::write(&path, b"contenido sintetico que trace-cli no debe leer")
            .expect("escribir archivo sintético");
        path
    }
}

impl Drop for SyntheticDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

pub fn write_file(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("crear padre sintético");
    }
    fs::write(path, b"contenido sintetico que trace-cli no debe leer")
        .expect("escribir archivo sintético");
}

pub fn os(value: impl Into<String>) -> OsString {
    OsString::from(value.into())
}

pub fn join_paths(entries: &[&Path]) -> OsString {
    let joined = entries
        .iter()
        .map(|entry| entry.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(";");
    os(joined)
}

pub fn quote_path(path: &Path) -> String {
    format!("\"{}\"", path.to_string_lossy())
}
