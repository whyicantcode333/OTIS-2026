use regex::Regex;
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const COMPILE_TIMEOUT: Duration = Duration::from_secs(60);
const RUN_TIMEOUT: Duration = Duration::from_secs(10);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
const CLEANUP_TIMEOUT: Duration = Duration::from_millis(200);
const CAPTURE_LIMIT: usize = 1024 * 1024;
const TRUNCATED: &str = "\n[Вывод усечён]\n";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticSeverity {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilerDiagnostic {
    pub file: Option<PathBuf>,
    pub line: usize,
    pub column: usize,
    pub severity: DiagnosticSeverity,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRequest {
    pub doc_id: usize,
    pub file_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOutput {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub status_code: Option<i32>,
    pub success: bool,
    pub timed_out: bool,
    pub duration_ms: u128,
    pub diagnostics: Vec<CompilerDiagnostic>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunResponse {
    pub doc_id: usize,
    pub result: Result<RunOutput, String>,
}

/// Фоновый исполнитель компилятора/интерпретатора. GUI лишь отправляет путь
/// через канал и получает готовый результат, поэтому окно не блокируется.
pub struct BackgroundRunner {
    request_tx: Option<Sender<RunRequest>>,
    response_rx: Receiver<RunResponse>,
    stopped: Receiver<()>,
    cancelled: Arc<AtomicBool>,
}

impl BackgroundRunner {
    pub fn new<F>(on_ready: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        let (request_tx, request_rx) = mpsc::channel::<RunRequest>();
        let (response_tx, response_rx) = mpsc::channel::<RunResponse>();
        let (stopped_tx, stopped) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        thread::Builder::new()
            .name("ideeditor-compiler-worker".to_string())
            .spawn(move || {
                while let Ok(request) = request_rx.recv() {
                    if worker_cancelled.load(Ordering::Relaxed) {
                        break;
                    }
                    let response = RunResponse {
                        doc_id: request.doc_id,
                        result: run_source_file_with_cancel(&request.file_path, &worker_cancelled),
                    };
                    if worker_cancelled.load(Ordering::Relaxed)
                        || response_tx.send(response).is_err()
                    {
                        break;
                    }
                    on_ready();
                }
                let _ = stopped_tx.send(());
            })
            .expect("Не удалось запустить фоновый поток компилятора");

        Self {
            request_tx: Some(request_tx),
            response_rx,
            stopped,
            cancelled,
        }
    }

    pub fn submit(&self, request: RunRequest) -> Result<(), String> {
        self.request_tx
            .as_ref()
            .ok_or_else(|| "Фоновый исполнитель уже остановлен".to_string())?
            .send(request)
            .map_err(|_| "Не удалось передать задание компилятору".to_string())
    }

    pub fn try_recv(&self) -> Option<RunResponse> {
        self.response_rx.try_recv().ok()
    }
}

impl Drop for BackgroundRunner {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.request_tx.take();
        // Give the worker a chance to kill descendants before the IDE exits,
        // without blocking shutdown on a stuck OS call or UI callback.
        let _ = self
            .stopped
            .recv_timeout(CLEANUP_TIMEOUT + 2 * POLL_INTERVAL);
    }
}

pub fn is_supported_source(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("rs" | "py" | "pyw" | "c" | "cc" | "cpp" | "cxx")
    ) || path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("Cargo.toml"))
}

/// Синхронное ядро запуска. Вызывается фоновым worker-потоком и отдельно
/// тестируется без какой-либо зависимости от FLTK.
pub fn run_source_file(path: &Path) -> Result<RunOutput, String> {
    run_source_file_with_cancel(path, &AtomicBool::new(false))
}

fn run_source_file_with_cancel(path: &Path, cancelled: &AtomicBool) -> Result<RunOutput, String> {
    let absolute = std::path::absolute(path)
        .map_err(|err| format!("Не удалось определить путь к «{}»: {}", path.display(), err))?;
    let path = absolute.as_path();
    if !path.exists() {
        return Err(format!("Файл «{}» не существует", path.display()));
    }
    if !path.is_file() {
        return Err(format!("«{}» не является файлом", path.display()));
    }

    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("Cargo.toml"))
    {
        return run_cargo_project(path, cancelled);
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| "Невозможно определить тип файла без расширения".to_string())?;

    match extension.as_str() {
        "rs" => {
            if let Some(manifest) = find_cargo_manifest(path) {
                run_cargo_project(&manifest, cancelled)
            } else {
                run_compiled_source(path, "rustc", &["--edition=2024"], &[], cancelled)
            }
        }
        "cpp" | "cc" | "cxx" => run_compiled_source(
            path,
            "g++",
            &["-std=c++17"],
            &["-Wall", "-Wextra"],
            cancelled,
        ),
        "c" => run_compiled_source(path, "gcc", &["-std=c17"], &["-Wall", "-Wextra"], cancelled),
        "py" | "pyw" => run_python(path, cancelled),
        _ => Err(format!(
            "Формат .{} не поддерживается встроенным запуском",
            extension
        )),
    }
}

pub fn find_cargo_manifest(path: &Path) -> Option<PathBuf> {
    let mut current = if path.is_dir() { path } else { path.parent()? };
    loop {
        let candidate = current.join("Cargo.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        current = current.parent()?;
    }
}

fn run_cargo_project(manifest: &Path, cancelled: &AtomicBool) -> Result<RunOutput, String> {
    let project_dir = manifest
        .parent()
        .ok_or_else(|| "У Cargo.toml отсутствует родительский каталог".to_string())?;
    // Cargo invokes rustc from the workspace root, even for a member manifest.
    let mut locate = Command::new("cargo");
    locate
        .args(["locate-project", "--workspace", "--message-format", "plain"])
        .current_dir(project_dir);
    let located = capture_command(locate, RUN_TIMEOUT, cancelled)?;
    let workspace_manifest = Path::new(located.stdout.trim());
    let diagnostic_dir = if located.succeeded() && workspace_manifest.is_absolute() {
        workspace_manifest.parent().unwrap_or(project_dir)
    } else {
        project_dir
    };

    let mut check = Command::new("cargo");
    check
        .args(["check", "--color", "never"])
        .current_dir(project_dir);
    let mut check_result = capture_command(check, COMPILE_TIMEOUT, cancelled)?;
    check_result.diagnostic_dir = diagnostic_dir.to_path_buf();
    if !check_result.succeeded() || cargo_package_name(manifest).as_deref() == Some("ideeditor") {
        return Ok(combine_stages(vec![("Проверка Cargo", check_result)]));
    }

    // Keep Cargo in control of target selection, configured runners, and the
    // library search environment. Its build-finished message starts the run budget.
    let mut cargo = Command::new("cargo");
    cargo.current_dir(project_dir).args([
        "run",
        "--quiet",
        "--color",
        "never",
        "--message-format=json-render-diagnostics",
    ]);
    let mut result = capture_command_with_mode(
        cargo,
        COMPILE_TIMEOUT,
        cancelled,
        Some(CargoBuildOutput::default()),
    )?;
    result.diagnostic_dir = diagnostic_dir.to_path_buf();
    Ok(combine_stages(vec![
        ("Проверка Cargo", check_result),
        ("Сборка и запуск Cargo", result),
    ]))
}

fn cargo_package_name(manifest: &Path) -> Option<String> {
    let mut raw = String::new();
    fs::File::open(manifest)
        .ok()?
        .take(CAPTURE_LIMIT as u64)
        .read_to_string(&mut raw)
        .ok()?;
    let mut in_package = false;
    for line in raw.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "name"
        {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }
    None
}

#[derive(Default)]
struct CargoBuildOutput {
    line: Vec<u8>,
    skip_line: bool,
    runtime_started: Option<Instant>,
}

impl CargoBuildOutput {
    fn push(&mut self, bytes: &[u8], output: &mut CaptureBuffer) {
        let mut remaining = bytes;
        while !remaining.is_empty() {
            if self.runtime_started.is_some() {
                output.push(remaining);
                return;
            }
            let end = remaining.iter().position(|byte| *byte == b'\n');
            let count = end.map_or(remaining.len(), |index| index + 1);
            let (part, rest) = remaining.split_at(count);
            remaining = rest;
            if self.line.len() + part.len() > CAPTURE_LIMIT {
                self.skip_line = true;
            }
            if !self.skip_line {
                self.line.extend_from_slice(part);
            }
            if end.is_some() {
                if !self.line.starts_with(b"{") {
                    self.flush_plain_output(output);
                } else if !self.skip_line
                    && let Ok(event) = serde_json::from_slice::<serde_json::Value>(&self.line)
                    && event["reason"].as_str() == Some("build-finished")
                    && event["success"].as_bool() == Some(true)
                {
                    self.runtime_started = Some(Instant::now());
                }
                self.line.clear();
                self.skip_line = false;
            }
        }
    }

    fn flush_plain_output(&self, output: &mut CaptureBuffer) {
        if !self.line.starts_with(b"{") {
            output.push(&self.line);
            output.truncated |= self.skip_line;
        }
    }
}

fn run_compiled_source(
    source: &Path,
    compiler: &str,
    leading_args: &[&str],
    warning_args: &[&str],
    cancelled: &AtomicBool,
) -> Result<RunOutput, String> {
    let executable = temporary_executable_path(source);
    let mut compile = Command::new(compiler);
    compile.args(leading_args).arg(source).args(warning_args);
    if compiler == "rustc" {
        compile.arg("--color").arg("never");
    }
    compile.arg("-o").arg(&executable);

    let compile_result = capture_command(compile, COMPILE_TIMEOUT, cancelled);
    if !compile_result.as_ref().is_ok_and(ProcessCapture::succeeded) {
        let _ = fs::remove_file(&executable);
        return compile_result.map(|result| combine_stages(vec![("Компиляция", result)]));
    }
    let compile_result = compile_result?;

    let mut run = Command::new(&executable);
    if let Some(source_dir) = source.parent() {
        run.current_dir(source_dir);
    }
    let run_result = capture_command(run, RUN_TIMEOUT, cancelled);
    let _ = fs::remove_file(&executable);
    let run_result = run_result?;
    Ok(combine_stages(vec![
        ("Компиляция", compile_result),
        ("Запуск", run_result),
    ]))
}

fn run_python(path: &Path, cancelled: &AtomicBool) -> Result<RunOutput, String> {
    #[cfg(target_os = "windows")]
    let candidates: &[(&str, &[&str])] = &[("py", &["-3"]), ("python", &[])];
    #[cfg(not(target_os = "windows"))]
    let candidates: &[(&str, &[&str])] = &[("python3", &[]), ("python", &[])];

    let mut last_error = None;
    for (program, prefix) in candidates {
        let mut command = Command::new(program);
        command
            .args(*prefix)
            .arg("-X")
            .arg("utf8")
            .arg(path)
            .env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8");
        if let Some(source_dir) = path.parent() {
            command.current_dir(source_dir);
        }
        match capture_command(command, RUN_TIMEOUT, cancelled) {
            Ok(result) => return Ok(combine_stages(vec![("Запуск Python", result)])),
            Err(err) => last_error = Some(err),
        }
    }
    Err(last_error.unwrap_or_else(|| "Интерпретатор Python не найден".to_string()))
}

fn temporary_executable_path(source: &Path) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("program");
    let file_name = if cfg!(target_os = "windows") {
        format!("ideeditor_{}_{}_{}.exe", stem, std::process::id(), stamp)
    } else {
        format!("ideeditor_{}_{}_{}", stem, std::process::id(), stamp)
    };
    std::env::temp_dir().join(file_name)
}

struct ProcessCapture {
    command: String,
    diagnostic_dir: PathBuf,
    stdout: String,
    stderr: String,
    status: Option<ExitStatus>,
    timed_out: bool,
    duration_ms: u128,
}

impl ProcessCapture {
    fn succeeded(&self) -> bool {
        !self.timed_out && self.status.is_some_and(|status| status.success())
    }
}

#[derive(Default)]
struct CaptureBuffer {
    bytes: Vec<u8>,
    truncated: bool,
}

impl CaptureBuffer {
    fn push(&mut self, bytes: &[u8]) {
        let keep = bytes.len().min(CAPTURE_LIMIT - self.bytes.len());
        self.bytes.extend_from_slice(&bytes[..keep]);
        self.truncated |= keep != bytes.len();
    }

    fn into_string(self) -> String {
        let mut text = String::from_utf8_lossy(&self.bytes).into_owned();
        if self.truncated {
            text.push_str(TRUNCATED);
        }
        text
    }
}

fn capture_command(
    command: Command,
    timeout: Duration,
    cancelled: &AtomicBool,
) -> Result<ProcessCapture, String> {
    capture_command_with_mode(command, timeout, cancelled, None)
}

fn capture_command_with_mode(
    mut command: Command,
    timeout: Duration,
    cancelled: &AtomicBool,
    mut cargo_output: Option<CargoBuildOutput>,
) -> Result<ProcessCapture, String> {
    if cancelled.load(Ordering::Relaxed) {
        return Err("Запуск отменён".to_string());
    }
    let diagnostic_dir =
        std::path::absolute(command.get_current_dir().unwrap_or(Path::new(".")))
            .map_err(|err| format!("Не удалось определить рабочий каталог команды: {}", err))?;
    command.current_dir(&diagnostic_dir);
    let command_text = format!("{:?}", command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let started = Instant::now();
    let mut tree = ProcessTree::prepare(&mut command);
    let mut child = command
        .spawn()
        .map_err(|err| format!("Не удалось запустить {}: {}", command_text, err))?;
    tree.attach(&child);

    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();
    let mut stdout_capture = CaptureBuffer::default();
    let mut stderr_capture = CaptureBuffer::default();
    let mut drain = |cargo_output: &mut Option<CargoBuildOutput>| {
        let out_ready = pump_pipe(&mut stdout, |bytes| match cargo_output {
            Some(cargo) => cargo.push(bytes, &mut stdout_capture),
            None => stdout_capture.push(bytes),
        });
        let err_ready = pump_pipe(&mut stderr, |bytes| stderr_capture.push(bytes));
        out_ready || err_ready
    };

    let outcome = loop {
        if cancelled.load(Ordering::Relaxed) {
            break Err("Запуск отменён".to_string());
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok((Some(status), false)),
            Ok(None) => {
                let ready = drain(&mut cargo_output);
                let deadline = match cargo_output
                    .as_ref()
                    .and_then(|output| output.runtime_started)
                {
                    Some(runtime_started) => {
                        (runtime_started + RUN_TIMEOUT).min(started + timeout + RUN_TIMEOUT)
                    }
                    None => started + timeout,
                };
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break Ok((None, true));
                }
                if !ready {
                    thread::sleep(POLL_INTERVAL.min(remaining));
                }
            }
            Err(err) => break Err(format!("Ошибка ожидания процесса: {}", err)),
        }
    };

    // Kill managed descendants even after the leader exits. Never wait for
    // pipe EOF: a descendant outside the process group/job may hold a writer.
    tree.terminate();
    let cleanup_started = Instant::now();
    let mut status = outcome.as_ref().ok().and_then(|(status, _)| *status);
    if status.is_none() {
        let _ = child.kill();
        while cleanup_started.elapsed() < CLEANUP_TIMEOUT {
            match child.try_wait() {
                Ok(Some(exit_status)) => {
                    status = Some(exit_status);
                    break;
                }
                Ok(None) => thread::sleep(POLL_INTERVAL),
                Err(_) => break,
            }
        }
    }
    let (_, timed_out) = outcome?;
    while cleanup_started.elapsed() < CLEANUP_TIMEOUT && drain(&mut cargo_output) {}
    if let Some(cargo) = cargo_output {
        cargo.flush_plain_output(&mut stdout_capture);
    }

    Ok(ProcessCapture {
        command: command_text,
        diagnostic_dir,
        stdout: stdout_capture.into_string(),
        stderr: stderr_capture.into_string(),
        status,
        timed_out,
        duration_ms: started.elapsed().as_millis(),
    })
}

#[cfg(unix)]
use std::os::fd::AsRawFd as PipeHandle;
#[cfg(windows)]
use std::os::windows::io::{AsRawHandle as PipeHandle, FromRawHandle, OwnedHandle};

// With one reader per pipe, bytes reported as available cannot disappear
// between the readiness check and read. No reader threads or blocking joins.
fn pump_pipe<P: Read + PipeHandle>(pipe: &mut Option<P>, mut on_bytes: impl FnMut(&[u8])) -> bool {
    let Some(reader) = pipe.as_mut() else {
        return false;
    };
    let mut buffer = [0; 16 * 1024];
    match read_ready(reader, &mut buffer) {
        Ok(Some(count)) if count > 0 => {
            on_bytes(&buffer[..count]);
            true
        }
        Ok(None) => false,
        Err(err) if err.kind() == io::ErrorKind::Interrupted => false,
        _ => {
            *pipe = None;
            false
        }
    }
}

#[cfg(unix)]
fn read_ready(
    reader: &mut (impl Read + PipeHandle),
    buffer: &mut [u8],
) -> io::Result<Option<usize>> {
    let mut fd = libc::pollfd {
        fd: reader.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `fd` is a valid single-element array; timeout zero never waits.
    match unsafe { libc::poll(&mut fd, 1, 0) } {
        0 => Ok(None),
        -1 => Err(io::Error::last_os_error()),
        _ if fd.revents & libc::POLLIN != 0 => reader.read(buffer).map(Some),
        _ => Ok(Some(0)),
    }
}

#[cfg(windows)]
fn read_ready(
    reader: &mut (impl Read + PipeHandle),
    buffer: &mut [u8],
) -> io::Result<Option<usize>> {
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Pipes::PeekNamedPipe;

    let mut available = 0;
    // SAFETY: reader owns a valid pipe handle; only `available` is an output.
    if unsafe {
        PeekNamedPipe(
            reader.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut available,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if available == 0 {
        return Ok(None);
    }
    let count = (available as usize).min(buffer.len());
    reader.read(&mut buffer[..count]).map(Some)
}

#[derive(Default)]
struct ProcessTree {
    #[cfg(unix)]
    group: Option<libc::pid_t>,
    #[cfg(windows)]
    job: Option<OwnedHandle>,
}

impl ProcessTree {
    #[cfg(unix)]
    fn prepare(command: &mut Command) -> Self {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
        Self::default()
    }

    #[cfg(windows)]
    fn prepare(_command: &mut Command) -> Self {
        use std::{mem::size_of_val, ptr::null};
        use windows_sys::Win32::System::JobObjects::{
            CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };

        // SAFETY: null arguments create an unnamed, non-inheritable job.
        let handle = unsafe { CreateJobObjectW(null(), null()) };
        if handle.is_null() {
            return Self::default();
        }
        // SAFETY: the successful call above transfers ownership of the handle.
        let job = unsafe { OwnedHandle::from_raw_handle(handle) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: the buffer has the layout and size required by this job information class.
        if unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            )
        } == 0
        {
            return Self::default();
        }
        Self { job: Some(job) }
    }

    #[cfg(unix)]
    fn attach(&mut self, child: &Child) {
        self.group = libc::pid_t::try_from(child.id())
            .ok()
            .filter(|pid| *pid > 0);
    }

    #[cfg(windows)]
    fn attach(&mut self, child: &Child) {
        use windows_sys::Win32::System::JobObjects::AssignProcessToJobObject;
        // Best effort: std spawns the child running, and an enclosing job may
        // forbid nesting. Pipe polling and the direct-child kill still apply.
        if let Some(job) = &self.job {
            // SAFETY: both handles remain valid for this call.
            if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0
            {
                self.job = None;
            }
        }
    }

    fn terminate(&mut self) {
        #[cfg(unix)]
        if let Some(group) = self.group.take() {
            // SAFETY: a negative nonzero PID addresses the child's process group.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
        #[cfg(windows)]
        drop(self.job.take()); // KILL_ON_JOB_CLOSE terminates all assigned processes.
    }
}

impl Drop for ProcessTree {
    fn drop(&mut self) {
        self.terminate();
    }
}

fn combine_stages(stages: Vec<(&str, ProcessCapture)>) -> RunOutput {
    let mut commands = Vec::new();
    let mut stdout_sections = Vec::new();
    let mut stderr_sections = Vec::new();
    let mut success = true;
    let mut timed_out = false;
    let mut duration_ms = 0u128;
    let mut status_code = None;
    let mut diagnostics = Vec::new();

    for (label, stage) in stages {
        commands.push(format!("{}: {}", label, stage.command));
        if !stage.stdout.is_empty() {
            stdout_sections.push(format!("[{}]\n{}", label, stage.stdout));
        }
        if !stage.stderr.is_empty() {
            for mut diagnostic in parse_compiler_diagnostics(&stage.stderr) {
                diagnostic.file = diagnostic.file.and_then(|file| {
                    if file
                        .to_str()
                        .is_some_and(|name| name.starts_with('<') && name.ends_with('>'))
                    {
                        return None;
                    }
                    let absolute = stage.diagnostic_dir.join(file);
                    absolute.is_absolute().then_some(absolute)
                });
                diagnostics.push(diagnostic);
            }
            stderr_sections.push(format!("[{}]\n{}", label, stage.stderr));
        }
        success &= stage.succeeded();
        timed_out |= stage.timed_out;
        duration_ms += stage.duration_ms;
        status_code = stage.status.and_then(|status| status.code());
    }

    let stderr = stderr_sections.join("\n");
    RunOutput {
        command: commands.join("\n"),
        stdout: stdout_sections.join("\n"),
        stderr,
        status_code,
        success,
        timed_out,
        duration_ms,
        diagnostics,
    }
}

/// Разбирает диагностические сообщения rustc/cargo, gcc/g++ и Python.
pub fn parse_compiler_diagnostics(stderr: &str) -> Vec<CompilerDiagnostic> {
    let rust_header = Regex::new(r"^(error(?:\[[^]]+\])?|warning|note):\s*(.*)$").unwrap();
    let rust_location = Regex::new(r"^\s*-->\s+(.+):(\d+):(\d+)\s*$").unwrap();
    let gcc =
        Regex::new(r"^(.+):(\d+):(\d+):\s*(fatal error|error|warning|note):\s*(.*)$").unwrap();
    let python = Regex::new(r#"^\s*File "([^"]+)", line (\d+)"#).unwrap();

    let mut result = Vec::new();
    let mut pending_rust: Option<(DiagnosticSeverity, String)> = None;
    let lines: Vec<&str> = stderr.lines().collect();
    let traceback_message = lines.iter().enumerate().rev().find_map(|(index, line)| {
        let trimmed = line.trim();
        (!trimmed.is_empty() && !trimmed.starts_with("File ") && !trimmed.starts_with('^'))
            .then(|| (index, trimmed.chars().take(1024).collect::<String>()))
    });

    for (index, line) in lines.iter().enumerate() {
        if result.len() >= 1024 {
            break;
        }
        if let Some(caps) = rust_header.captures(line.trim()) {
            let severity = severity_from_label(caps.get(1).map(|m| m.as_str()).unwrap_or("note"));
            let message = caps
                .get(2)
                .map(|m| m.as_str())
                .unwrap_or_default()
                .to_string();
            pending_rust = Some((severity, message));
            continue;
        }

        if let Some(caps) = rust_location.captures(line) {
            let (severity, message) = pending_rust.take().unwrap_or((
                DiagnosticSeverity::Error,
                "Ошибка компиляции Rust".to_string(),
            ));
            result.push(CompilerDiagnostic {
                file: caps.get(1).map(|m| PathBuf::from(m.as_str())),
                line: parse_usize(caps.get(2).map(|m| m.as_str())),
                column: parse_usize(caps.get(3).map(|m| m.as_str())),
                severity,
                message,
            });
            continue;
        }

        if let Some(caps) = gcc.captures(line) {
            result.push(CompilerDiagnostic {
                file: caps.get(1).map(|m| PathBuf::from(m.as_str())),
                line: parse_usize(caps.get(2).map(|m| m.as_str())),
                column: parse_usize(caps.get(3).map(|m| m.as_str())),
                severity: severity_from_label(caps.get(4).map(|m| m.as_str()).unwrap_or("error")),
                message: caps
                    .get(5)
                    .map(|m| m.as_str())
                    .unwrap_or_default()
                    .to_string(),
            });
            continue;
        }

        if let Some(caps) = python.captures(line) {
            let message = traceback_message
                .as_ref()
                .filter(|(line_index, _)| *line_index > index)
                .map(|(_, message)| message.clone())
                .unwrap_or_else(|| "Ошибка выполнения Python".to_string());
            result.push(CompilerDiagnostic {
                file: caps.get(1).map(|m| PathBuf::from(m.as_str())),
                line: parse_usize(caps.get(2).map(|m| m.as_str())),
                column: 1,
                severity: DiagnosticSeverity::Error,
                message,
            });
        }
    }

    result
}

fn severity_from_label(label: &str) -> DiagnosticSeverity {
    if label.starts_with("warning") {
        DiagnosticSeverity::Warning
    } else if label.starts_with("note") {
        DiagnosticSeverity::Note
    } else {
        DiagnosticSeverity::Error
    }
}

fn parse_usize(value: Option<&str>) -> usize {
    value.and_then(|raw| raw.parse().ok()).unwrap_or(1).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caps_capture_and_marks_overflow() {
        let mut capture = CaptureBuffer::default();
        capture.push(&vec![b'x'; CAPTURE_LIMIT]);
        capture.push(b"discarded");
        let output = capture.into_string();
        assert_eq!(output.len(), CAPTURE_LIMIT + TRUNCATED.len());
        assert!(output.ends_with(TRUNCATED));
    }

    #[test]
    fn cargo_build_marker_switches_to_runtime_output_across_chunks() {
        let mut cargo = CargoBuildOutput::default();
        let mut output = CaptureBuffer::default();
        cargo.push(
            b"{\"reason\":\"compiler-artifact\"}\n{\"reason\":\"build-",
            &mut output,
        );
        assert!(cargo.runtime_started.is_none());
        cargo.push(
            b"finished\",\"success\":true}\nprogram output\n",
            &mut output,
        );
        assert!(cargo.runtime_started.is_some());
        assert_eq!(output.into_string(), "program output\n");
    }

    #[test]
    fn resolves_each_diagnostic_against_its_stage_directory() {
        let base = std::env::current_dir().unwrap();
        let make_capture = |directory: &str, stderr: &str| ProcessCapture {
            command: String::new(),
            diagnostic_dir: base.join(directory),
            stdout: String::new(),
            stderr: stderr.to_string(),
            status: None,
            timed_out: false,
            duration_ms: 0,
        };
        let output = combine_stages(vec![
            (
                "one",
                make_capture("first", "error: broken\n --> src/demo.rs:1:2"),
            ),
            (
                "two",
                make_capture("second", "src/demo.rs:3:4: error: broken"),
            ),
        ]);
        assert_eq!(
            output.diagnostics[0].file,
            Some(base.join("first/src/demo.rs"))
        );
        assert_eq!(
            output.diagnostics[1].file,
            Some(base.join("second/src/demo.rs"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn returns_after_leader_exit_despite_inherited_pipes() {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 30 & printf done"]);
        let started = Instant::now();
        let output =
            capture_command(command, Duration::from_secs(2), &AtomicBool::new(false)).unwrap();
        assert!(output.succeeded());
        assert_eq!(output.stdout, "done");
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn parses_rustc_diagnostics() {
        let stderr = "error[E0425]: cannot find value `x` in this scope\n --> src/main.rs:7:9\n  |\n7 | println!(\"{}\", x);\n";
        let diagnostics = parse_compiler_diagnostics(stderr);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].line, 7);
        assert_eq!(diagnostics[0].column, 9);
        assert_eq!(diagnostics[0].severity, DiagnosticSeverity::Error);
        assert!(diagnostics[0].message.contains("cannot find value"));
    }

    #[test]
    fn parses_gcc_and_cpp_diagnostics() {
        let stderr = "main.cpp:12:5: error: expected ';' before '}' token\nmain.cpp:3:1: warning: unused variable\n";
        let diagnostics = parse_compiler_diagnostics(stderr);
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].line, 12);
        assert_eq!(diagnostics[1].severity, DiagnosticSeverity::Warning);
    }

    #[test]
    fn parses_python_traceback_location() {
        let stderr = "Traceback (most recent call last):\n  File \"demo.py\", line 4, in <module>\n    value = 1 / 0\nZeroDivisionError: division by zero\n";
        let diagnostics = parse_compiler_diagnostics(stderr);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].line, 4);
        assert!(diagnostics[0].message.contains("ZeroDivisionError"));
    }

    #[test]
    fn finds_nearest_cargo_manifest() {
        let root = std::env::temp_dir().join(format!(
            "ideeditor_runner_manifest_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let nested = root.join("src").join("nested");
        fs::create_dir_all(&nested).unwrap();
        fs::write(root.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
        let source = nested.join("main.rs");
        fs::write(&source, "fn main() {}\n").unwrap();

        assert_eq!(find_cargo_manifest(&source), Some(root.join("Cargo.toml")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn supported_extensions_are_detected_case_insensitively() {
        assert!(is_supported_source(Path::new("main.RS")));
        assert!(is_supported_source(Path::new("script.py")));
        assert!(is_supported_source(Path::new("script.PYW")));
        assert!(is_supported_source(Path::new("Cargo.toml")));
        assert!(!is_supported_source(Path::new("notes.md")));
    }

    #[test]
    fn python_runner_forces_utf8_output_when_interpreter_is_available() {
        #[cfg(target_os = "windows")]
        let python_available = Command::new("py")
            .args(["-3", "--version"])
            .output()
            .is_ok()
            || Command::new("python").arg("--version").output().is_ok();
        #[cfg(not(target_os = "windows"))]
        let python_available = Command::new("python3").arg("--version").output().is_ok()
            || Command::new("python").arg("--version").output().is_ok();

        if !python_available {
            return;
        }

        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("unicode_output.pyw");
        fs::write(temp.path().join("message.txt"), "Python успешно запущен").unwrap();
        fs::write(
            &script,
            "from pathlib import Path\nprint(Path('message.txt').read_text(encoding='utf-8'))\n",
        )
        .unwrap();
        let output = run_source_file(&script).unwrap();

        assert!(output.success);
        assert!(output.stdout.contains("Python успешно запущен"));
        assert!(!output.stdout.contains('�'));
    }
}
