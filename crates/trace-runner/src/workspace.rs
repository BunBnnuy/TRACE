//! Entorno temporal mínimo, exclusivo y limpio para cada ejecución.
//!
//! Se crea bajo el directorio temporal del sistema con un nombre único y se
//! elimina por completo al soltarse, incluso si la ejecución falla, agota el
//! plazo o se cancela.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::RunnerError;

static WORKSPACE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Directorio temporal propio con subdirectorios vacíos para trabajo,
/// perfil temporal, `tmp` y (solo en pruebas) entradas/salida de Codex. Se
/// elimina por completo al soltarse.
pub(crate) struct TempWorkspace {
    root: PathBuf,
    home: PathBuf,
    tmp: PathBuf,
    work: PathBuf,
}

impl TempWorkspace {
    pub(crate) fn create() -> Result<Self, RunnerError> {
        let base = std::env::temp_dir();
        for _ in 0..32 {
            let sequence = WORKSPACE_COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let root = base.join(format!(
                "trace-runner-{}-{}-{}",
                std::process::id(),
                sequence,
                nanos
            ));
            match fs::create_dir(&root) {
                Ok(()) => {
                    let workspace = Self {
                        home: root.join("home"),
                        tmp: root.join("tmp"),
                        work: root.join("work"),
                        root,
                    };
                    let directories = [
                        workspace.home.clone(),
                        workspace.tmp.clone(),
                        workspace.work.clone(),
                        workspace.root.join("codex-home"),
                        workspace.root.join("inputs"),
                        workspace.root.join("out"),
                    ];
                    for directory in directories {
                        if fs::create_dir(&directory).is_err() {
                            let _ = fs::remove_dir_all(&workspace.root);
                            return Err(RunnerError::TempWorkspaceFailed);
                        }
                    }
                    return Ok(workspace);
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(RunnerError::TempWorkspaceFailed),
            }
        }
        Err(RunnerError::TempWorkspaceFailed)
    }

    #[cfg(test)]
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn home(&self) -> &Path {
        &self.home
    }

    pub(crate) fn tmp(&self) -> &Path {
        &self.tmp
    }

    pub(crate) fn work(&self) -> &Path {
        &self.work
    }

    #[cfg(test)]
    pub(crate) fn codex_home(&self) -> PathBuf {
        self.root.join("codex-home")
    }

    #[cfg(test)]
    pub(crate) fn inputs(&self) -> PathBuf {
        self.root.join("inputs")
    }

    #[cfg(test)]
    pub(crate) fn out(&self) -> PathBuf {
        self.root.join("out")
    }

    #[cfg(test)]
    pub(crate) fn schema_path(&self) -> PathBuf {
        self.root.join("response-schema.json")
    }

    #[cfg(test)]
    pub(crate) fn output_path(&self) -> PathBuf {
        self.out().join("last-message.json")
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[cfg(test)]
mod tests {
    use super::TempWorkspace;

    #[test]
    fn creates_minimal_directories_and_cleans_up() {
        let workspace = TempWorkspace::create().expect("workspace temporal");
        let root = workspace.root().to_path_buf();
        for directory in [workspace.home(), workspace.tmp(), workspace.work()] {
            assert!(directory.is_dir());
            assert_eq!(directory.parent(), Some(root.as_path()));
        }
        assert!(std::fs::read_dir(workspace.work())
            .unwrap()
            .next()
            .is_none());
        for test_directory in [workspace.codex_home(), workspace.inputs(), workspace.out()] {
            assert!(test_directory.is_dir());
        }
        drop(workspace);
        assert!(!root.exists());
    }
}
