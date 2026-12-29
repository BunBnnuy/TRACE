//! Cancelación cooperativa y ejecución acotada de un proceso nativo sin shell.
//!
//! El mismo conducto de producción lo usan todos los adaptadores (la
//! comprobación acotada de `--help`, la ejecución restringida de Claude Code y
//! los perfiles de Codex ejercitados en pruebas). En Windows cada hijo se
//! asigna a un job object con `KILL_ON_JOB_CLOSE` para terminar también a sus
//! descendientes al cancelar, agotar el plazo o finalizar la ejecución.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Token de cancelación cooperativa y segura entre hilos.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    flag: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Crea un token no cancelado.
    pub fn new() -> Self {
        Self::default()
    }

    /// Solicita la cancelación de la ejecución en curso.
    pub fn cancel(&self) {
        self.flag.store(true, Ordering::Release);
    }

    /// Indica si la cancelación ya fue solicitada.
    pub fn is_cancelled(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }
}

#[cfg(test)]
pub(crate) use execution::{run_process, ManagedExit, ManagedProcess};
pub(crate) use execution::{run_process_checked, ProcessSpec};

mod execution {
    use std::ffi::OsString;
    use std::io::{Read, Write};
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicU8, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use super::CancellationToken;
    use crate::error::RunnerError;

    const POLL_INTERVAL: Duration = Duration::from_millis(10);
    const STREAM_CHUNK_BYTES: usize = 8192;
    const FLAG_STDOUT_EXCEEDED: u8 = 0b01;
    const FLAG_STDERR_EXCEEDED: u8 = 0b10;

    pub(crate) struct ProcessSpec {
        pub(crate) program: PathBuf,
        pub(crate) args: Vec<OsString>,
        pub(crate) cwd: PathBuf,
        pub(crate) env: Vec<(OsString, OsString)>,
        pub(crate) stdin: Vec<u8>,
        pub(crate) timeout: Duration,
        pub(crate) max_stdout_bytes: usize,
        pub(crate) max_stderr_bytes: usize,
        pub(crate) capture_stdout: bool,
        pub(crate) cancel: CancellationToken,
    }

    pub(crate) struct ProcessResult {
        pub(crate) exit_code: Option<i32>,
        pub(crate) stdout_bytes: usize,
        pub(crate) stderr_bytes: usize,
        /// Salida estándar capturada solo si `capture_stdout` estaba activo y
        /// nunca superó `max_stdout_bytes`. No implementa `Debug`.
        pub(crate) stdout: Vec<u8>,
        pub(crate) elapsed: Duration,
    }

    struct ChildGuard(Option<Child>);

    impl ChildGuard {
        fn child_mut(&mut self) -> &mut Child {
            self.0.as_mut().expect("proceso hijo activo")
        }

        fn take(&mut self) -> Option<Child> {
            self.0.take()
        }

        fn kill_and_wait(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    impl Drop for ChildGuard {
        fn drop(&mut self) {
            self.kill_and_wait();
        }
    }

    #[cfg(target_os = "windows")]
    struct ProcessTree {
        job: Option<win32job::Job>,
    }

    #[cfg(target_os = "windows")]
    impl ProcessTree {
        fn create() -> Result<Self, RunnerError> {
            let mut info = win32job::ExtendedLimitInfo::new();
            info.limit_kill_on_job_close();
            let job = win32job::Job::create_with_limit_info(&info)
                .map_err(|_| RunnerError::ProcessSpawnFailed)?;
            Ok(Self { job: Some(job) })
        }

        fn assign(&self, child: &Child) -> Result<(), RunnerError> {
            use std::os::windows::io::AsRawHandle;
            let job = self.job.as_ref().ok_or(RunnerError::ProcessSpawnFailed)?;
            job.assign_process(child.as_raw_handle() as isize)
                .map_err(|_| RunnerError::ProcessSpawnFailed)
        }

        fn terminate(&mut self) {
            // Cerrar el último handle del job con KILL_ON_JOB_CLOSE termina el
            // proceso hijo y todos sus descendientes asignados al job.
            self.job = None;
        }
    }

    #[cfg(not(target_os = "windows"))]
    struct ProcessTree;

    #[cfg(not(target_os = "windows"))]
    impl ProcessTree {
        fn create() -> Result<Self, RunnerError> {
            Ok(Self)
        }

        fn assign(&self, _child: &Child) -> Result<(), RunnerError> {
            Ok(())
        }

        fn terminate(&mut self) {}
    }

    fn spawn_assigned<F>(
        mut command: Command,
        before_spawn: F,
    ) -> Result<(ChildGuard, ProcessTree), RunnerError>
    where
        F: FnOnce() -> Result<(), RunnerError>,
    {
        let mut tree = ProcessTree::create()?;
        before_spawn()?;
        let child = command
            .spawn()
            .map_err(|_| RunnerError::ProcessSpawnFailed)?;
        let mut guard = ChildGuard(Some(child));
        if let Err(error) = tree.assign(guard.child_mut()) {
            tree.terminate();
            guard.kill_and_wait();
            return Err(error);
        }
        Ok((guard, tree))
    }

    #[cfg(test)]
    pub(crate) enum ManagedExit {
        Running,
        Exited,
    }

    #[cfg(test)]
    pub(crate) struct ManagedProcess {
        child: Option<ChildGuard>,
        tree: Option<ProcessTree>,
    }

    #[cfg(test)]
    impl ManagedProcess {
        pub(crate) fn spawn<F>(
            program: &std::path::Path,
            args: &[OsString],
            cwd: &std::path::Path,
            env: &[(OsString, OsString)],
            before_spawn: F,
        ) -> Result<Self, RunnerError>
        where
            F: FnOnce() -> Result<(), RunnerError>,
        {
            let mut command = Command::new(program);
            command
                .args(args)
                .current_dir(cwd)
                .env_clear()
                .envs(env.iter().map(|(key, value)| (key, value)))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                command.creation_flags(CREATE_NO_WINDOW);
            }
            let (guard, tree) = spawn_assigned(command, before_spawn)?;
            Ok(Self {
                child: Some(guard),
                tree: Some(tree),
            })
        }

        pub(crate) fn pid(&self) -> Result<u32, RunnerError> {
            self.child
                .as_ref()
                .and_then(|guard| guard.0.as_ref())
                .map(Child::id)
                .ok_or(RunnerError::ProcessWaitFailed)
        }

        pub(crate) fn take_stdout(&mut self) -> Option<std::process::ChildStdout> {
            self.child.as_mut()?.child_mut().stdout.take()
        }

        pub(crate) fn take_stderr(&mut self) -> Option<std::process::ChildStderr> {
            self.child.as_mut()?.child_mut().stderr.take()
        }

        pub(crate) fn try_wait(&mut self) -> Result<ManagedExit, RunnerError> {
            let guard = self.child.as_mut().ok_or(RunnerError::ProcessWaitFailed)?;
            match guard.child_mut().try_wait() {
                Ok(Some(_)) => Ok(ManagedExit::Exited),
                Ok(None) => Ok(ManagedExit::Running),
                Err(_) => Err(RunnerError::ProcessWaitFailed),
            }
        }

        pub(crate) fn terminate_and_wait(
            &mut self,
            timeout: Duration,
        ) -> Result<Option<i32>, RunnerError> {
            if let Some(mut tree) = self.tree.take() {
                tree.terminate();
            }
            if let Some(guard) = self.child.as_mut() {
                let deadline = Instant::now()
                    .checked_add(timeout)
                    .unwrap_or_else(|| Instant::now() + timeout);
                loop {
                    match guard.child_mut().try_wait() {
                        Ok(Some(status)) => {
                            self.child.take();
                            return Ok(status.code());
                        }
                        Ok(None) => {
                            if Instant::now() >= deadline {
                                self.kill_now();
                                return Err(RunnerError::ProcessWaitFailed);
                            }
                            let remaining = deadline.saturating_duration_since(Instant::now());
                            thread::sleep(POLL_INTERVAL.min(remaining));
                        }
                        Err(_) => {
                            self.kill_now();
                            return Err(RunnerError::ProcessWaitFailed);
                        }
                    }
                }
            }
            Ok(None)
        }

        fn kill_now(&mut self) {
            if let Some(mut tree) = self.tree.take() {
                tree.terminate();
            }
            if let Some(mut guard) = self.child.take() {
                guard.kill_and_wait();
            }
        }
    }

    #[cfg(test)]
    impl Drop for ManagedProcess {
        fn drop(&mut self) {
            self.kill_now();
        }
    }

    #[cfg(test)]
    pub(crate) fn run_process(spec: ProcessSpec) -> Result<ProcessResult, RunnerError> {
        run_process_checked(spec, || Ok(()))
    }

    pub(crate) fn run_process_checked<F>(
        spec: ProcessSpec,
        before_spawn: F,
    ) -> Result<ProcessResult, RunnerError>
    where
        F: FnOnce() -> Result<(), RunnerError>,
    {
        if spec.cancel.is_cancelled() {
            return Err(RunnerError::ProcessCancelled);
        }

        let mut command = Command::new(&spec.program);
        command
            .args(&spec.args)
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(spec.env.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }

        let (mut guard, mut tree) = spawn_assigned(command, before_spawn)?;

        let stdin = guard
            .child_mut()
            .stdin
            .take()
            .ok_or(RunnerError::ProcessSpawnFailed)?;
        let stdout = guard
            .child_mut()
            .stdout
            .take()
            .ok_or(RunnerError::ProcessSpawnFailed)?;
        let stderr = guard
            .child_mut()
            .stderr
            .take()
            .ok_or(RunnerError::ProcessSpawnFailed)?;

        let flags = Arc::new(AtomicU8::new(0));
        let stdout_handle = spawn_stream_counter(
            stdout,
            spec.max_stdout_bytes,
            flags.clone(),
            FLAG_STDOUT_EXCEEDED,
            spec.capture_stdout,
        );
        let stderr_handle = spawn_stream_counter(
            stderr,
            spec.max_stderr_bytes,
            flags.clone(),
            FLAG_STDERR_EXCEEDED,
            false,
        );
        let stdin_handle = spawn_stdin_writer(stdin, spec.stdin);

        let started = Instant::now();
        let deadline = started
            .checked_add(spec.timeout)
            .unwrap_or_else(|| started + Duration::from_secs(600));
        let mut failure: Option<RunnerError> = None;
        let mut exit_code: Option<i32> = None;
        let mut finished = false;

        loop {
            if spec.cancel.is_cancelled() {
                failure = Some(RunnerError::ProcessCancelled);
                break;
            }
            if Instant::now() >= deadline {
                failure = Some(RunnerError::ProcessTimedOut);
                break;
            }
            let current_flags = flags.load(Ordering::Acquire);
            if current_flags & FLAG_STDOUT_EXCEEDED != 0 {
                failure = Some(RunnerError::ProcessOutputLimitExceeded {
                    stream: "stdout",
                    max: spec.max_stdout_bytes,
                });
                break;
            }
            if current_flags & FLAG_STDERR_EXCEEDED != 0 {
                failure = Some(RunnerError::ProcessOutputLimitExceeded {
                    stream: "stderr",
                    max: spec.max_stderr_bytes,
                });
                break;
            }
            match guard.child_mut().try_wait() {
                Ok(Some(status)) => {
                    exit_code = status.code();
                    guard.take();
                    finished = true;
                    break;
                }
                Ok(None) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    thread::sleep(POLL_INTERVAL.min(remaining));
                }
                Err(_) => {
                    failure = Some(RunnerError::ProcessWaitFailed);
                    break;
                }
            }
        }

        if !finished {
            tree.terminate();
            guard.kill_and_wait();
        } else {
            // Si el hijo directo terminó, cerrar el job sigue terminando
            // cualquier descendiente que hubiera quedado vivo y así libera los
            // extremos heredados de los pipes antes de unir los hilos.
            tree.terminate();
        }

        drop(stdin_handle.join());
        let stdout_joined = stdout_handle.join();
        let stderr_joined = stderr_handle.join();
        let elapsed = started.elapsed();

        let (stdout_bytes, stdout_data) = match stdout_joined {
            Ok(value) => value,
            Err(_) => {
                if failure.is_none() {
                    failure = Some(RunnerError::ProcessWaitFailed);
                }
                (0, Vec::new())
            }
        };
        let stderr_bytes = match stderr_joined {
            Ok((bytes, _)) => bytes,
            Err(_) => {
                if failure.is_none() {
                    failure = Some(RunnerError::ProcessWaitFailed);
                }
                0
            }
        };

        if let Some(error) = failure {
            return Err(error);
        }
        let final_flags = flags.load(Ordering::Acquire);
        if final_flags & FLAG_STDOUT_EXCEEDED != 0 {
            return Err(RunnerError::ProcessOutputLimitExceeded {
                stream: "stdout",
                max: spec.max_stdout_bytes,
            });
        }
        if final_flags & FLAG_STDERR_EXCEEDED != 0 {
            return Err(RunnerError::ProcessOutputLimitExceeded {
                stream: "stderr",
                max: spec.max_stderr_bytes,
            });
        }

        Ok(ProcessResult {
            exit_code,
            stdout_bytes,
            stderr_bytes,
            stdout: if spec.capture_stdout {
                stdout_data
            } else {
                Vec::new()
            },
            elapsed,
        })
    }

    fn spawn_stream_counter<R: Read + Send + 'static>(
        mut reader: R,
        max_bytes: usize,
        flags: Arc<AtomicU8>,
        flag_bit: u8,
        capture: bool,
    ) -> JoinHandle<(usize, Vec<u8>)> {
        thread::spawn(move || {
            let mut buffer = [0u8; STREAM_CHUNK_BYTES];
            let mut total = 0usize;
            let mut captured = Vec::new();
            let mut exceeded = false;
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(read) => {
                        total = total.saturating_add(read);
                        if total > max_bytes {
                            if !exceeded {
                                exceeded = true;
                                captured.clear();
                                flags.fetch_or(flag_bit, Ordering::Release);
                            }
                        } else if capture {
                            captured.extend_from_slice(&buffer[..read]);
                        }
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => break,
                }
            }
            (total, captured)
        })
    }

    fn spawn_stdin_writer(
        mut stdin: impl Write + Send + 'static,
        bytes: Vec<u8>,
    ) -> JoinHandle<()> {
        thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
            let _ = stdin.flush();
        })
    }
}
