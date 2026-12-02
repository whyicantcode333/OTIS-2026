use regex::Regex;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, ExitStatus, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const COMPILE_TIMEOUT: Duration = Duration::from_secs(60);
const RUN_TIMEOUT: Duration = Duration::from_secs(10);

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
    worker: Option<JoinHandle<()>>,
}

impl BackgroundRunner {
    pub fn new<F>(on_ready: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        let (request_tx, request_rx) = mpsc::channel::<RunRequest>();
        let (response_tx, response_rx) = mpsc::channel::<RunResponse>();
        let worker = thread::Builder::new()
            .name("ideeditor-compiler-worker".to_string())
            .spawn(move || {
                while let Ok(request) = request_rx.recv() {
                    let response = RunResponse {
                        doc_id: request.doc_id,
                        result: run_source_file(&request.file_path),
                    };
                    if response_tx.send(response).is_err() {
                        break;
                    }
                    on_ready();
                }
            })
            .expect("Не удалось запустить фоновый поток компилятора");

        Self {
            request_tx: Some(request_tx),
            response_rx,
            worker: Some(worker),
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
        self.request_tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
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
        return run_cargo_project(path);
    }

    let extension = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| "Невозможно определить тип файла без расширения".to_string())?;

    match extension.as_str() {
        "rs" => {
            if let Some(manifest) = find_cargo_manifest(path) {
                run_cargo_project(&manifest)
            } else {
                run_compiled_source(path, "rustc", &["--edition=2024"], &[])
            }
        }
        "cpp" | "cc" | "cxx" => {
            run_compiled_source(path, "g++", &["-std=c++17"], &["-Wall", "-Wextra"])
        }
        "c" => run_compiled_source(path, "gcc", &["-std=c17"], &["-Wall", "-Wextra"]),
        "py" | "pyw" => run_python(path),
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

fn run_cargo_project(manifest: &Path) -> Result<RunOutput, String> {
    let project_dir = manifest
        .parent()
        .ok_or_else(|| "У Cargo.toml отсутствует родительский каталог".to_string())?;
    let is_editor_itself = cargo_package_name(manifest).as_deref() == Some("ideeditor");

    let mut check = Command::new("cargo");
    check
        .arg("check")
        .arg("--color")
        .arg("never")
        .current_dir(project_dir);
    let check_result = capture_command(check, COMPILE_TIMEOUT)?;
    if !check_result.status.success() || check_result.timed_out || is_editor_itself {
        return Ok(combine_stages(vec![("Проверка Cargo", check_result)]));
    }

    let mut run = Command::new("cargo");
    run.arg("run")
        .arg("--quiet")
        .arg("--color")
        .arg("never")
        .current_dir(project_dir);
    let run_result = capture_command(run, RUN_TIMEOUT)?;
    Ok(combine_stages(vec![
        ("Проверка Cargo", check_result),
        ("Запуск Cargo", run_result),
    ]))
}

fn cargo_package_name(manifest: &Path) -> Option<String> {
    let raw = fs::read_to_string(manifest).ok()?;
    let mut in_package = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_package = trimmed == "[package]";
            continue;
        }
        if in_package
            && let Some(value) = trimmed.strip_prefix("name")
            && let Some(value) = value.trim_start().strip_prefix('=')
        {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn run_compiled_source(
    source: &Path,
    compiler: &str,
    leading_args: &[&str],
    warning_args: &[&str],
) -> Result<RunOutput, String> {
    let executable = temporary_executable_path(source);
    let mut compile = Command::new(compiler);
    compile.args(leading_args).arg(source).args(warning_args);
    if compiler == "rustc" {
        compile.arg("--color").arg("never");
    }
    compile.arg("-o").arg(&executable);

    let compile_result = capture_command(compile, COMPILE_TIMEOUT)?;
    if !compile_result.status.success() || compile_result.timed_out {
        let _ = fs::remove_file(&executable);
        return Ok(combine_stages(vec![("Компиляция", compile_result)]));
    }

    let mut run = Command::new(&executable);
    if let Some(source_dir) = source.parent() {
        run.current_dir(source_dir);
    }
    let run_result = capture_command(run, RUN_TIMEOUT);
    let _ = fs::remove_file(&executable);
    let run_result = run_result?;
    Ok(combine_stages(vec![
        ("Компиляция", compile_result),
        ("Запуск", run_result),
    ]))
}

fn run_python(path: &Path) -> Result<RunOutput, String> {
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
        match capture_command(command, RUN_TIMEOUT) {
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
    stdout: String,
    stderr: String,
    status: ExitStatus,
    timed_out: bool,
    duration_ms: u128,
}

fn capture_command(mut command: Command, timeout: Duration) -> Result<ProcessCapture, String> {
    let command_text = format!("{:?}", command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let started = Instant::now();
    let mut child = command
        .spawn()
        .map_err(|err| format!("Не удалось запустить {}: {}", command_text, err))?;

    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Не удалось перехватить stdout процесса".to_string())?;
    let mut stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Не удалось перехватить stderr процесса".to_string())?;

    let stdout_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout.read_to_end(&mut bytes);
        bytes
    });
    let stderr_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr.read_to_end(&mut bytes);
        bytes
    });

    let (status, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status, false),
            Ok(None) if started.elapsed() < timeout => thread::sleep(Duration::from_millis(25)),
            Ok(None) => {
                let _ = child.kill();
                let status = child
                    .wait()
                    .map_err(|err| format!("Не удалось остановить зависший процесс: {}", err))?;
                break (status, true);
            }
            Err(err) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Ошибка ожидания процесса: {}", err));
            }
        }
    };

    let stdout = stdout_reader
        .join()
        .map_err(|_| "Поток чтения stdout аварийно завершился".to_string())?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "Поток чтения stderr аварийно завершился".to_string())?;

    Ok(ProcessCapture {
        command: command_text,
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        status,
        timed_out,
        duration_ms: started.elapsed().as_millis(),
    })
}

fn combine_stages(stages: Vec<(&str, ProcessCapture)>) -> RunOutput {
    let mut commands = Vec::new();
    let mut stdout_sections = Vec::new();
    let mut stderr_sections = Vec::new();
    let mut success = true;
    let mut timed_out = false;
    let mut duration_ms = 0u128;
    let mut status_code = None;

    for (label, stage) in stages {
        commands.push(format!("{}: {}", label, stage.command));
        if !stage.stdout.is_empty() {
            stdout_sections.push(format!("[{}]\n{}", label, stage.stdout));
        }
        if !stage.stderr.is_empty() {
            stderr_sections.push(format!("[{}]\n{}", label, stage.stderr));
        }
        success &= stage.status.success() && !stage.timed_out;
        timed_out |= stage.timed_out;
        duration_ms += stage.duration_ms;
        status_code = stage.status.code();
    }

    let stderr = stderr_sections.join("\n");
    let diagnostics = parse_compiler_diagnostics(&stderr);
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

    for (index, line) in lines.iter().enumerate() {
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
            let message = lines
                .iter()
                .skip(index + 1)
                .rev()
                .find(|candidate| {
                    let trimmed = candidate.trim();
                    !trimmed.is_empty()
                        && !trimmed.starts_with("File ")
                        && !trimmed.starts_with("^")
                })
                .map(|value| value.trim().to_string())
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
