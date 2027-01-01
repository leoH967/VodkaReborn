use super::*;

// umu probes our Wine Z: argument as a Unix path. Keep passing that argument
// for GE's stdout and exit status. Only clarify the exact probe for the
// verified core, without claiming that the guest has actually started.
#[cfg(target_os = "linux")]
fn proton_core(command: &Command) -> Option<PathBuf> {
    let value = |name: &str| command.get_envs().find(|(key, _)| *key == name)?.1;
    if value("VODKA_RUNNER")? != "proton" {
        return None;
    }
    Some(PathBuf::from(value("VODKA_EXPECTED_CORE")?))
}

#[cfg(target_os = "linux")]
fn clarify_umu_probe(line: &mut Line, core: &Path) {
    if line.source == "stderr"
        && let Some(path) = line.text.strip_prefix("WARNING: Executable not found: Z:")
        && core.is_absolute()
        && core.file_name().is_some_and(|name| name == "vodka-reborn.exe")
        && core.to_str().is_some_and(|native| native.replace('/', "\\") == path)
        && core.symlink_metadata().is_ok_and(|m| m.is_file())
        && File::open(core).is_ok()
    {
        line.text = "umu could not check the Wine path. The launcher verified vodka-reborn.exe on Linux.".into();
    }
}

const MAX_LAUNCHER_LOG_BYTES: u64 = 5 * 1024 * 1024;

fn open_launcher_log(logs: &Path) -> std::io::Result<File> {
    fs::create_dir_all(logs)?;
    let path = logs.join("launcher.log");
    if path
        .metadata()
        .is_ok_and(|meta| meta.len() > MAX_LAUNCHER_LOG_BYTES)
    {
        // Rename replaces the previous backup. If a reader blocks rotation,
        // keep appending to the existing log without losing either file.
        let _ = fs::rename(&path, logs.join("launcher.log.1"));
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// Warns in Logs before Play / Prepare Shaders when foreign
/// files (such as Victory/ReVictory or LarpCity shader packs) are mixed into
/// Vodka Reborn's `shader-replace/` folder.
pub(super) fn warn_foreign_shaders(config: &Config, root: &Path, output: &mut Output) {
    let Some(dir) = crate::pcsetup::resolve_shader_replace_dir(config, root) else {
        return;
    };
    let audit = crate::pcsetup::audit_shader_replace(&dir);
    if audit.foreign_files.is_empty() {
        return;
    }
    let marker = if audit.has_victory_marker {
        " (Victory / ReVictory shader pack detected)"
    } else {
        ""
    };
    output.note(format!(
        "Warning: found {} foreign file(s) in shader-replace{marker}. Foreign shader packs can cause missing pipelines or a black 3D world. Open System → Health → Remove foreign shaders to clean it.",
        audit.foreign_files.len(),
    ));
}

fn warn_shader_pack_mismatch(config: &Config, root: &Path, output: &mut Output) {
    if let Some(detail) = crate::pcsetup::shader_pack_warning(config, root, env!("VODKA_BUILD_ID")) {
        output.note(format!("Warning: {detail}"));
    }
}

pub(super) struct RunReport {
    pub(super) exit: ExitStatus,
    pub(super) pid: u32,
    pub(super) started: u64,
    pub(super) unknown_prepare: bool,
    pub(super) compatibility_mode: bool,
    pub(super) diagnostics: Diagnostics,
}

// Reserve the operation without holding the state mutex across setup, I/O
// or process waits. Early errors and worker completion both release it.
struct Operation(Runner);

impl Status {
    fn starting(kind: Kind) -> Self {
        Self {
            kind,
            active: true,
            message: String::new(),
            done: None,
            total: None,
            failed: false,
            cancelled: false,
            startup_error: None,
            crash: None,
        }
    }
}

impl Operation {
    // Consuming both the guard and status limits the worker to one final event.
    // Keep the slot reserved until that event has been published.
    fn finish(self, mut status: Status, message: String, emit: impl FnOnce(&Status)) {
        status.active = false;
        status.message = message;
        emit(&status);
    }
}

impl Drop for Operation {
    fn drop(&mut self) {
        *self.0.active.lock().unwrap() = Active::default();
    }
}

#[derive(Debug)]
struct Cancelled;
impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Operation canceled")
    }
}
impl std::error::Error for Cancelled {}

/// Ends the attempt as failed if its worker thread panics before ending it,
/// so the report does not show it still running.
struct EndOnPanic {
    history: Arc<Mutex<crate::diagnostics::History>>,
    attempt: u32,
}

impl Drop for EndOnPanic {
    fn drop(&mut self) {
        if thread::panicking() {
            let why = "The launcher stopped this operation after an internal error.";
            self.history
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .end(
                    self.attempt,
                    crate::diagnostics::Outcome::Failed(why.into()),
                );
        }
    }
}

impl Runner {
    fn reserve(&self, kind: Kind) -> Result<Operation> {
        let mut active = self.active.lock().unwrap();
        ensure!(active.kind.is_none(), "An operation is already running");
        *active = Active {
            kind: Some(kind),
            cancelled: false,
            native_activation_sealed: false,
        };
        Ok(Operation(self.clone()))
    }

    fn check_cancelled(&self) -> Result<()> {
        ensure!(!self.active.lock().unwrap().cancelled, Cancelled);
        Ok(())
    }

    pub fn busy(&self) -> bool {
        self.active.lock().unwrap().kind.is_some()
    }

    pub fn stop(&self) -> Result<()> {
        let mut active = self.active.lock().unwrap();
        if active.kind.is_some() && !active.native_activation_sealed {
            active.cancelled = true;
        }
        Ok(())
    }

    fn seal_native_activation(&self) -> Result<()> {
        let mut active = self.active.lock().unwrap();
        ensure!(active.kind == Some(Kind::Shaders) && !active.native_activation_sealed,
            "No Native activation transaction to commit");
        ensure!(!active.cancelled, Cancelled);
        active.native_activation_sealed = true;
        Ok(())
    }

    pub fn start(
        &self,
        app: AppHandle,
        base: &Path,
        config: Config,
        kind: Kind,
        changes: Values,
        quick_play: bool,
    ) -> Result<()> {
        let operation = self.reserve(kind)?;
        // Counted before any check, so an attempt that never started shows too.
        let attempt = self.history.lock().unwrap().begin(kind);
        let mut slot = Some(operation);
        let result = self.launch(
            &mut slot, attempt, app, base, config, kind, changes, quick_play,
        );
        if let Err(error) = &result {
            // Still reserved: no other attempt can begin before this one ends.
            self.end_before_launch(attempt, error);
        }
        drop(slot);
        result
    }

    /// Ends an attempt that stopped before its process ran. A Stop during the
    /// checks is not a failure, so the last failed attempt stays in the report.
    fn end_before_launch(&self, attempt: u32, error: &anyhow::Error) {
        let outcome = if error.is::<Cancelled>() {
            crate::diagnostics::Outcome::Stopped
        } else {
            crate::diagnostics::Outcome::Failed(format!("{error:#}"))
        };
        self.history.lock().unwrap().end(attempt, outcome);
    }

    #[allow(clippy::too_many_arguments)]
    fn launch(
        &self,
        slot: &mut Option<Operation>,
        attempt: u32,
        app: AppHandle,
        base: &Path,
        config: Config,
        kind: Kind,
        changes: Values,
        quick_play: bool,
    ) -> Result<()> {
        config.validate()?;
        crate::platform::ready(base)?;
        let mut config = config;
        let ctx = LaunchContext::new(&mut config, kind)?;
        let root = runtime_dir(&config.paths.larp_exe)?;
        #[cfg(windows)]
        if quick_play && kind == Kind::Play {
            self.check_cancelled()?;
            crate::runtimes::quick_play_preload(&root, &config, &crate::hardware::detect())?;
            self.check_cancelled()?;
        }
        let launcher = crate::shortcut::launcher_path(&app)?;
        let installation = crate::instance::lock_runner(&app, &root, &launcher)?;
        let hardware = crate::hardware::detect();
        let vendor = hardware.vendor_id;
        let nvidia = configure_for_vendor(&mut config, kind, vendor)?;
        self.check_cancelled()?;
        let mut first = planned(&ctx, &config, &root, kind, false)?;
        self.check_cancelled()?;
        let overrides = if kind == Kind::Play {
            let changes = ctx.settings_changes(&config, changes);
            Some(settings::save(&config.paths.data_dir, &changes)?)
        } else {
            None
        };
        self.history
            .lock()
            .unwrap()
            .snapshot(attempt, &config.launch, overrides.as_ref());
        let log = open_launcher_log(&base.join("logs"))?;
        let mut output = Output {
            installation,
            app,
            log,
            history: self.history.clone(),
            status: Status::starting(kind),
            attempt,
        };
        let base = base.to_owned();
        let user_details = std::env::var_os(gpu_details::SWITCH);
        if gpu_details::apply(&mut first, kind, &config.launch, &base, user_details.as_deref()) {
            output.note("Light GPU crash details are on for this run (LARP_D3D12_DRED=hw) because an earlier one ended in a graphics failure. You can turn this off in Settings → Advanced.");
            output
                .history
                .lock()
                .unwrap()
                .adjusted(attempt, "LARP_D3D12_DRED=hw (after a graphics failure)");
        }
        let runner = self.clone();
        let operation = slot.take().expect("start reserved the operation");
        output.message(format!("Starting {}", kind.label()));
        let ends = EndOnPanic {
            history: self.history.clone(),
            attempt,
        };
        thread::spawn(move || {
            // Dropped before the operation is released, even on a panic.
            let _ends = ends;
            output.note(format!(
                "{} • {}",
                kind.label(),
                config.paths.larp_exe.display()
            ));
            if quick_play
                && let Some(warning) = crate::quick_play::pairing_warning(&config.paths.larp_exe)
            {
                output.note(warning);
            }
            for line in crate::diagnostics::startup_gpu_lines(&hardware) {
                output.note(line);
            }
            for line in crate::diagnostics::startup_memory_lines(&hardware) {
                output.note(line);
            }
            let result = runner.run(&ctx, first, &config, &root, nvidia, &mut output);
            if kind == Kind::Play
                && config.launch.auto_minimize
                && let Some(window) = output.app.get_webview_window("main")
            {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            let cancelled = runner.active.lock().unwrap().cancelled;
            // A signal delivery or wait error is a failure even after Stop.
            output.status.cancelled =
                cancelled && result.as_ref().err().is_none_or(|e| e.is::<Cancelled>());
            if kind == Kind::Play
                && !output.status.cancelled
                && result.as_ref().is_ok_and(|report| report.exit.success())
            {
                gpu_details::after_run(&base, &config.launch, user_details.as_deref(), None);
            }
            let message = if output.status.cancelled {
                if kind == Kind::Play {
                    "Game stopped".into()
                } else {
                    "Operation canceled".into()
                }
            } else {
                match result {
                    Ok(report)
                        if crate::platform::WRAPPED
                            && kind == Kind::Shaders
                            && report.diagnostics.preparation.cache_error =>
                    {
                        output.status.failed = true;
                        report
                            .diagnostics
                            .preparation
                            .outcome(&config.launch.prepare_mode)
                            .1
                    }
                    Ok(report) if report.exit.success() && report.compatibility_mode => {
                        "Shader translation finished in compatibility mode".into()
                    }
                    Ok(report)
                        if kind == Kind::Shaders
                            && report.exit.success()
                            && crate::platform::WRAPPED =>
                    {
                        let (failed, message) = report
                            .diagnostics
                            .preparation
                            .outcome(&config.launch.prepare_mode);
                        output.status.failed = failed;
                        message
                    }
                    Ok(report)
                        if (report.exit.success()
                            && report.diagnostics.preparation.incomplete())
                            || (report.exit.code() == Some(1)
                                && report.diagnostics.preparation.cache_error) =>
                    {
                        output.status.failed = true;
                        if let Some(total) = report.diagnostics.preparation.no_shaders {
                            output.status.done = Some(total);
                            output.status.total = Some(total);
                        }
                        "Shader preparation incomplete".into()
                    }
                    Ok(report) if report.exit.success() => format!("{} finished", kind.label()),
                    Ok(report) if kind == Kind::Profile && report.exit.code() == Some(3) => {
                        "NVIDIA shader profile needs no changes".into()
                    }
                    Ok(report) => {
                        output.status.failed = true;
                        if kind == Kind::Profile && report.exit.code() == Some(2) {
                            "NVIDIA shader profile requires administrator rights".into()
                        } else {
                            let (message, startup_error, mut crash) =
                                diagnose_exit(kind, &report, &root, &config.paths.data_dir, vendor);
                            if let Some(crash) = &mut crash
                                && gpu_details::after_run(
                                    &base,
                                    &config.launch,
                                    user_details.as_deref(),
                                    Some(crash.id),
                                )
                            {
                                crash.details_follow();
                            }
                            output.status.startup_error = startup_error;
                            output.status.crash = crash;
                            if let Some(hint) =
                                report.diagnostics.archive_hint(kind, report.exit.code())
                            {
                                output.note(message);
                                hint.to_owned()
                            } else {
                                message
                            }
                        }
                    }
                    Err(error) => {
                        output.status.failed = true;
                        format!("{error:#}")
                    }
                }
            };
            output.note(&message);
            let outcome = if output.status.cancelled {
                crate::diagnostics::Outcome::Stopped
            } else if output.status.failed {
                crate::diagnostics::Outcome::Failed(message.clone())
            } else {
                crate::diagnostics::Outcome::Finished
            };
            output.history.lock().unwrap().end(attempt, outcome);
            operation.finish(output.status, message, |status| {
                let _ = output.app.emit("process-status", status);
            });
        });
        Ok(())
    }

    fn run(
        &self,
        ctx: &LaunchContext,
        mut first: Command,
        config: &Config,
        root: &Path,
        nvidia: bool,
        output: &mut Output,
    ) -> Result<RunReport> {
        let kind = output.status.kind;
        if apply_truekeys_compat(
            &mut first,
            kind,
            &config.paths.game_dir,
            ctx.mouse_override().as_deref(),
        ) {
            output.note(
                "TrueKeys files detected. Selected game-window mouse input for this launch (LARP_MOUSE_RAW_THREAD=0).",
            );
            output
                .history
                .lock()
                .unwrap()
                .adjusted(output.attempt, "LARP_MOUSE_RAW_THREAD=0 (TrueKeys)");
        }
        if matches!(kind, Kind::Play | Kind::Shaders) {
            crate::pcsetup::repair_bundled_promoted_sidecars(config, root);
            warn_foreign_shaders(config, root, output);
            warn_shader_pack_mismatch(config, root, output);
        }
        if kind == Kind::Play {
            let bindings = &config.paths.bindings;
            if !bindings.as_os_str().is_empty() && !bindings.exists() {
                output.note(format!(
                    "Saved key bindings file {} is missing. Using default bindings location.",
                    bindings.display()
                ));
            }
            if nvidia {
                ensure_nvprofile(&config.paths.larp_exe, root, output);
            }
        }
        let report = self.execute(
            first,
            output,
            kind == Kind::Play && config.launch.auto_minimize,
        )?;
        if kind == Kind::Profile
            && report.exit.code() == Some(2)
            && !self.active.lock().unwrap().cancelled
        {
            output.message("Applying NVIDIA shader profile (UAC prompt)…");
            if run_nvprofile_elevated(&config.paths.larp_exe, root) {
                let recheck = planned(ctx, config, root, kind, false)?;
                return self.execute(recheck, output, false);
            }
        }
        if self.should_translate(kind, &report, &config.launch.prepare_mode)? {
            output.status.done = None;
            output.status.total = None;
            output.message("Translating shaders in compatibility mode");
            output.note("This runtime uses translate. Compatibility mode may leave the gameplay cache unchanged.");
            self.check_cancelled()?;
            let fallback = planned(ctx, config, root, kind, true)?;
            let mut report = self.execute(fallback, output, false)?;
            report.compatibility_mode = true;
            return Ok(report);
        }
        Ok(report)
    }

    pub(super) fn should_translate(
        &self,
        kind: Kind,
        report: &RunReport,
        mode: &str,
    ) -> Result<bool> {
        if kind != Kind::Shaders || report.exit.success() || self.active.lock().unwrap().cancelled {
            return Ok(false);
        }
        if report.diagnostics.preparation.console_rejected {
            anyhow::bail!(
                "The selected vodka-reborn.exe is from an older release that does not support --console. Choose the bundled vodka-reborn.exe in Settings → Launcher → Folders → Vodka Reborn core."
            );
        }
        if report.unknown_prepare {
            ensure!(
                mode != "balanced",
                "Balanced requires a newer Vodka Reborn core. Update or choose Fast or Full."
            );
        }
        Ok(report.unknown_prepare)
    }

    fn execute(
        &self,
        command: Command,
        output: &mut Output,
        minimize_window: bool,
    ) -> Result<RunReport> {
        self.check_cancelled()?;
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        #[cfg(target_os = "linux")]
        let core = proton_core(&command);
        let mut running = crate::platform::RunningChild::spawn(command, &mut output.installation)?;
        let mut playtime = crate::playtime::Session::start(
            &output.app.state::<crate::Launcher>().base,
            output.status.kind,
            crate::platform::WRAPPED,
            Instant::now(),
        );
        // The Unix wrapper's PID cannot identify a guest crash record.
        let pid = if !crate::platform::WRAPPED {
            running.child.id()
        } else {
            0
        };
        let stdout = running.child.stdout.take().unwrap();
        let stderr = running.child.stderr.take().unwrap();

        if output.status.kind == Kind::Play {
            output.message(if !crate::platform::WRAPPED {
                "Game running"
            } else {
                "Starting the Linux runner"
            });
            if !crate::platform::WRAPPED
                && minimize_window
                && let Some(window) = output.app.get_webview_window("main")
            {
                let _ = window.minimize();
            }
        } else if output.status.kind == Kind::Profile {
            output.message("Applying NVIDIA shader profile");
        } else if !output.status.message.starts_with("Translating") {
            output.message("Preparing shaders");
        }
        let (send, receive) = mpsc::sync_channel(256);
        let error_send = send.clone();
        thread::spawn(move || read_lines(stdout, "stdout", send));
        thread::spawn(move || read_lines(stderr, "stderr", error_send));
        let mut unknown_prepare = false;
        let mut diagnostics = Diagnostics::default();
        let mut guest_started = false;
        let mut log_file: Option<PathBuf> = None;
        let mut exit = None;
        let mut disconnected = false;
        let mut exited_at = None;
        while exit.is_none() || !disconnected {
            let mut lines = Vec::new();
            match receive.recv_timeout(Duration::from_millis(60)) {
                Ok(line) => lines.push(line),
                Err(mpsc::RecvTimeoutError::Disconnected) => disconnected = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            for _ in 0..255 {
                match receive.try_recv() {
                    Ok(line) => lines.push(line),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            let mut update = None;
            for line in &mut lines {
                #[cfg(target_os = "linux")]
                if let Some(core) = &core {
                    clarify_umu_probe(line, core);
                }
                let lower = line.text.to_ascii_lowercase();
                if crate::platform::WRAPPED
                    && !guest_started
                    && output.status.kind == Kind::Play
                    && (lower.contains("larp_gpu::") || lower.contains("larp_loader::"))
                {
                    guest_started = true;
                    if let Some(session) = &mut playtime {
                        session.guest_started(Instant::now());
                    }
                    output.message("Game running");
                    if minimize_window && let Some(window) = output.app.get_webview_window("main") {
                        let _ = window.minimize();
                    }
                }
                diagnostics.observe(output.status.kind, line, &lower);
                if crate::platform::WRAPPED && output.status.kind == Kind::Shaders {
                    if log_file.is_none()
                        && let Some(path) = line.text.strip_prefix("Vodka Reborn log: ")
                    {
                        let trimmed = path.trim();
                        if !trimmed.is_empty() {
                            log_file = Some(PathBuf::from(trimmed));
                        }
                    }
                    diagnostics.preparation.combined(line);
                }
                unknown_prepare |= unsupported_preparation(&lower);
                if output.status.kind == Kind::Shaders {
                    if let Some((done, total)) = progress(&line.text) {
                        output.status.done = Some(done);
                        output.status.total = Some(total);
                        update = Some(line.text.clone());
                    } else if lower.starts_with("containers ") || lower.starts_with("programs ") {
                        update = Some(line.text.clone());
                    }
                }
            }
            if !lines.is_empty() {
                output.lines(&lines);
            }
            if let Some(message) = update {
                output.message(message);
            }
            if exit.is_none() {
                let cancelled = self.active.lock().unwrap().cancelled;
                let polled = running.poll(cancelled);
                // Finish at the last poll, before draining inherited pipes or returning an error.
                if let Some(session) = &mut playtime
                    && session.observe(Instant::now(), &polled)
                {
                    let _ = output.app.emit("playtime-changed", ());
                }
                exit = match polled {
                    Ok(status) => status,
                    Err(error) => {
                        // A failed signal must surface promptly. Keep a reaper
                        // even when the runner outlives the operation.
                        thread::spawn(move || {
                            let _ = running.child.wait();
                        });
                        return Err(error);
                    }
                };
                if exit.is_some() {
                    output.installation.reaped();
                    exited_at = Some(Instant::now());
                }
            }
            if lines.is_empty()
                && exited_at.is_some_and(|time| time.elapsed() > Duration::from_secs(1))
            {
                break;
            }
            if disconnected && exit.is_none() {
                thread::sleep(Duration::from_millis(60));
            }
        }
        if crate::platform::WRAPPED
            && output.status.kind == Kind::Shaders
            && let Some(path) = log_file.as_deref()
        {
            diagnostics.preparation.observe_log_file(path, started);
        }
        Ok(RunReport {
            exit: exit.unwrap(),
            pid,
            started,
            unknown_prepare,
            compatibility_mode: false,
            diagnostics,
        })
    }
}

#[cfg(target_os = "linux")]
#[test]
fn umu_probe_requires_the_exact_readable_proton_core() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Games & Tools");
    fs::create_dir(&root).unwrap();
    let core = root.join("vodka-reborn.exe");
    let mut command = Command::new("bash");
    command.env("VODKA_EXPECTED_CORE", &core).env("VODKA_RUNNER", "wine");
    assert!(proton_core(&command).is_none());
    command.env("VODKA_RUNNER", "proton");
    assert_eq!(proton_core(&command).as_ref(), Some(&core));
    let warning = format!(
        "WARNING: Executable not found: Z:{}",
        core.to_str().unwrap().replace('/', "\\")
    );
    let check = |source, text: &str| {
        let mut line = Line { source, text: text.into() };
        clarify_umu_probe(&mut line, &core);
        line.text
    };
    assert_eq!(check("stderr", &warning), warning);
    fs::write(&core, b"fixture").unwrap();
    assert!(check("stderr", &warning).contains("verified vodka-reborn.exe"));
    assert_eq!(check("stdout", &warning), warning);
    for other in [
        warning.replace("Games", "Other"),
        format!("{warning}.bak"),
        format!("title said: {warning}"),
    ] {
        assert_eq!(check("stderr", &other), other);
    }
    fs::remove_file(&core).unwrap();
    std::os::unix::fs::symlink("/dev/null", &core).unwrap();
    assert_eq!(check("stderr", &warning), warning);
}

#[test]
fn oversized_launcher_log_replaces_the_previous_backup_before_append() {
    let temp = tempfile::tempdir().unwrap();
    let logs = temp.path().join("logs");
    fs::create_dir(&logs).unwrap();
    File::create(logs.join("launcher.log"))
        .unwrap()
        .set_len(MAX_LAUNCHER_LOG_BYTES + 1)
        .unwrap();
    let backup = logs.join("launcher.log.1");
    fs::write(&backup, b"previous backup").unwrap();
    open_launcher_log(&logs)
        .unwrap()
        .write_all(b"new session")
        .unwrap();
    assert_eq!(
        fs::metadata(backup).unwrap().len(),
        MAX_LAUNCHER_LOG_BYTES + 1
    );
    assert_eq!(fs::read(logs.join("launcher.log")).unwrap(), b"new session");
}

#[test]
fn launcher_log_at_or_below_the_limit_is_preserved() {
    let temp = tempfile::tempdir().unwrap();
    let logs = temp.path();
    for size in [1, MAX_LAUNCHER_LOG_BYTES] {
        File::create(logs.join("launcher.log"))
            .unwrap()
            .set_len(size)
            .unwrap();
        open_launcher_log(logs).unwrap().write_all(b"!").unwrap();
        assert_eq!(
            fs::metadata(logs.join("launcher.log")).unwrap().len(),
            size + 1
        );
        assert!(!logs.join("launcher.log.1").exists());
    }
}

#[test]
fn failed_rotation_still_appends_to_the_launcher_log() {
    let temp = tempfile::tempdir().unwrap();
    let logs = temp.path();
    File::create(logs.join("launcher.log"))
        .unwrap()
        .set_len(MAX_LAUNCHER_LOG_BYTES + 1)
        .unwrap();
    fs::create_dir(logs.join("launcher.log.1")).unwrap();
    open_launcher_log(logs).unwrap().write_all(b"!").unwrap();
    assert_eq!(
        fs::metadata(logs.join("launcher.log")).unwrap().len(),
        MAX_LAUNCHER_LOG_BYTES + 2
    );
}

#[test]
fn a_cancelled_reservation_does_not_cancel_the_next_operation() {
    let runner = Runner::default();
    let guard = runner.reserve(Kind::Shaders).unwrap();
    assert!(runner.reserve(Kind::Play).is_err());
    runner.stop().unwrap();
    assert!(runner.check_cancelled().is_err());
    assert!(runner.busy());
    drop(guard);
    runner.stop().unwrap();
    let _next = runner.reserve(Kind::Play).unwrap();
    assert!(runner.check_cancelled().is_ok());
}

#[test]
fn a_stop_during_the_checks_keeps_the_last_failed_attempt() {
    let temp = tempfile::tempdir().unwrap();
    let runner = Runner::default();
    let report = |runner: &Runner| {
        let history = runner.history.lock().unwrap();
        crate::diagnostics::report_for_tests(&Config::default(), temp.path(), &history)
    };
    let mut launch = Config::default().launch;
    launch.console = "series-x".into();
    {
        let mut history = runner.history.lock().unwrap();
        let first = history.begin(Kind::Play);
        history.snapshot(first, &launch, None);
        let crashed = "The graphics driver stopped responding.".into();
        history.end(first, crate::diagnostics::Outcome::Failed(crashed));
    }

    // Stop lands while the next Play is still being checked.
    let operation = runner.reserve(Kind::Play).unwrap();
    let second = runner.history.lock().unwrap().begin(Kind::Play);
    runner.stop().unwrap();
    runner.end_before_launch(second, &runner.check_cancelled().unwrap_err());
    drop(operation);
    let text = report(&runner);
    assert!(text.contains("Latest attempt: #2 Play, started "));
    assert!(text.contains(", stopped from the launcher\n"));
    assert!(text.contains("Last failed attempt: #1 Play, "));
    assert!(text.contains("failed: The graphics driver stopped responding.\n"));
    assert!(text.contains("  Launch settings: as current except console=\"series-x\"\n"));

    // A real error before the process starts is still a failure.
    let operation = runner.reserve(Kind::Play).unwrap();
    let third = runner.history.lock().unwrap().begin(Kind::Play);
    runner.end_before_launch(third, &anyhow::anyhow!("Saving settings: denied"));
    drop(operation);
    let text = report(&runner);
    assert!(text.contains(", failed: Saving settings: denied\n"));
    assert!(text.contains("Latest attempt: #3 Play, ") && !text.contains("#1 Play"));
}

#[test]
fn a_worker_panic_ends_its_attempt_as_failed() {
    let temp = tempfile::tempdir().unwrap();
    let runner = Runner::default();
    let attempt = runner.history.lock().unwrap().begin(Kind::Play);
    // A worker that ends normally leaves the outcome to its own end.
    drop(EndOnPanic {
        history: runner.history.clone(),
        attempt,
    });
    let ends = EndOnPanic {
        history: runner.history.clone(),
        attempt,
    };
    let worker = thread::spawn(move || {
        let _ends = ends;
        panic!("worker bug");
    });
    assert!(worker.join().is_err());
    // The panic ended it; a later end does not change that.
    let later = crate::diagnostics::Outcome::Finished;
    runner.history.lock().unwrap().end(attempt, later);
    let history = runner.history.lock().unwrap();
    let text = crate::diagnostics::report_for_tests(&Config::default(), temp.path(), &history);
    let failed = ", failed: The launcher stopped this operation after an internal error.\n";
    assert!(text.contains("Latest attempt: #1 Play, ") && text.contains(failed));
    assert!(!text.contains("still running") && !text.contains(", finished"));
}

#[test]
fn terminal_event_precedes_release_even_after_stop() {
    let runner = Runner::default();
    for cancelled in [false, true] {
        let guard = runner.reserve(Kind::Play).unwrap();
        let mut status = Status::starting(Kind::Play);
        if cancelled {
            runner.stop().unwrap();
        }
        status.cancelled = runner.active.lock().unwrap().cancelled;
        let mut events = Vec::new();
        guard.finish(status, "finished".into(), |s| {
            assert!(runner.busy());
            assert!(runner.reserve(Kind::Shaders).is_err());
            events.push(serde_json::to_value(s).unwrap());
        });
        assert!(!runner.busy());
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["active"], false);
        assert_eq!(events[0]["cancelled"], cancelled);
        assert_eq!(events[0]["message"], "finished");
    }
}


// EngineHook is a separate renderer, not a Classic LaunchContext or a retry.
// Its run shares the launcher operation/install lock but never writes Classic
// settings, repairs Classic shaders, imports saves, or applies a Classic mod.
impl Runner {
    #[cfg(windows)]
    pub fn start_enginehook(
        &self,
        app: AppHandle,
        base: &Path,
        config: Config,
        options: crate::enginehook::Options,
        action: crate::enginehook::Action,
    ) -> Result<()> {
        #[cfg(feature = "native-menu-private-review")]
        {
            return self.start_private_menu_review(app, base, config, options, action);
        }
        #[cfg(not(feature = "native-menu-private-review"))]
        {
        use crate::enginehook::{self, Action};
        let kind = if matches!(action, Action::Prepare | Action::Prewarm | Action::FullKnown | Action::Update) {
            Kind::Shaders
        } else {
            Kind::Play
        };
        let op = self.reserve(kind)?;
        let mut plan = enginehook::prepare_plan(base, &config, &options, action)?;
        self.check_cancelled()?;
        let launcher = crate::shortcut::launcher_path(&app)?;
        let mut installation = crate::instance::lock_runner(&app, &plan.paths.runtime, &launcher)?;
        let capability_note=plan.admit_product_with_probe(&mut installation,||self.check_cancelled())?;
        plan.configure()?;
        let log = open_launcher_log(&plan.paths.logs())?;
        self.check_cancelled()?;
        let attempt = self.history.lock().unwrap().begin(kind);
        let mut output = Output {
            installation,
            app,
            log,
            history: self.history.clone(),
            status: Status::starting(kind),
            attempt,
        };
        output.message(format!("Starting Native {action:?} (isolated)"));
        output.note(
            "Native experimental backend. Classic files and settings are not changed.",
        );
        if let Some(note)=capability_note {
            output.note(note);
            let _=output.log.sync_data(); // same owned pre-spawn log; evidence-only, not an admission gate
        }
        let runner = self.clone();
        let ends = EndOnPanic {
            history: self.history.clone(),
            attempt,
        };
        thread::spawn(move || {
            let _ends = ends;
            let result = runner.execute_enginehook(&mut plan, &mut output);
            let cancelled = runner.active.lock().unwrap().cancelled;
            output.status.cancelled = cancelled;
            let message = match result {
                Ok(()) => {
                    if action == Action::Update {
                        "Native runtime updated; existing converted data kept".into()
                    } else if action == Action::FullKnown {
                        if let Some(summary)=plan.full_known_summary(){summary}else{
                            output.status.failed=true;
                            "Native full-known coverage result missing; no success recorded".into()
                        }
                    } else if action == Action::Prewarm {
                        "Native shader and pipeline prewarm finished".into()
                    } else if action == Action::Prepare {
                        if plan.setup_prewarm_skipped(){
                            "Native data ready; optional pipeline precompilation skipped. New pipelines may compile during play.".into()
                        }else{"Native preparation finished".into()}
                    } else {
                        "Native process finished".into()
                    }
                }
                Err(e) => {
                    output.status.failed = !cancelled;
                    format!("{e:#}")
                }
            };
            output.note(&message);
            let outcome = if cancelled {
                crate::diagnostics::Outcome::Stopped
            } else if output.status.failed {
                crate::diagnostics::Outcome::Failed(message.clone())
            } else {
                crate::diagnostics::Outcome::Finished
            };
            output.history.lock().unwrap().end(attempt, outcome);
            op.finish(output.status, message, |s| {
                let _ = output.app.emit("process-status", s);
            });
        });
        Ok(())
        }
    }
    // Same IPC and Play/Stop lifecycle as the actual launcher; the pinned
    // private supervisor owns the Title Job and restoration. Never wrap it
    // in an outer kill-on-close Job or terminate it before its own cleanup.
    #[cfg(all(windows, feature = "native-menu-private-review"))]
    fn start_private_menu_review(
        &self, app: AppHandle, base: &Path, config: Config,
        options: crate::enginehook::Options, action: crate::enginehook::Action,
    ) -> Result<()> {
        use crate::enginehook::private_menu_review as review;
        ensure!(action == crate::enginehook::Action::Play, "Private menu review supports Play Native only");
        let op = self.reserve(Kind::Play)?;
        self.check_cancelled()?;
        let launcher = crate::shortcut::launcher_path(&app)?;
        let installation = crate::instance::lock_runner(&app, review::lock_root(), &launcher)?;
        let session = review::Session::create(base, &config, &options, action)?;
        let log = open_launcher_log(&review::logs_root()?)?;
        self.check_cancelled()?;
        let attempt = self.history.lock().unwrap().begin(Kind::Play);
        let mut output = Output {
            installation, app, log, history:self.history.clone(),
            status:Status::starting(Kind::Play), attempt,
        };
        output.message("Starting…");
        let runner = self.clone();
        let ends = EndOnPanic { history:self.history.clone(), attempt };
        thread::spawn(move || {
            let _ends = ends;
            let result = runner.execute_private_menu_review(&session, &mut output);
            let message = match result {
                Ok(done) => {
                    output.status.failed=done.failed;
                    output.status.cancelled=done.cancelled;
                    done.message
                }
                Err(e) => {
                    // Never disguise an unverified restoration or failed
                    // startup as successful cancellation.
                    output.status.failed=true;
                    output.status.cancelled=false;
                    format!("Private menu review failed: {e:#}")
                }
            };
            output.note(&message);
            let outcome = if output.status.failed {
                crate::diagnostics::Outcome::Failed(message.clone())
            } else if output.status.cancelled {
                crate::diagnostics::Outcome::Stopped
            } else { crate::diagnostics::Outcome::Finished };
            output.history.lock().unwrap().end(attempt, outcome);
            op.finish(output.status, message, |s| { let _ = output.app.emit("process-status", s); });
        });
        Ok(())
    }
    #[cfg(all(windows, feature = "native-menu-private-review"))]
    fn execute_private_menu_review(
        &self, session:&crate::enginehook::private_menu_review::Session,
        output:&mut Output,
    ) -> Result<crate::enginehook::private_menu_review::Completion> {
        // A Stop while the child is not yet running is recorded in the same
        // request first. The supervisor checks the marker before launch.
        if self.active.lock().unwrap().cancelled { session.cancel()?; }
        let cmd=session.command()?;
        // Installation lease, but deliberately no enclosing Job::spawn.
        // The wrapper receives the request and launches/manages its own Job.
        let mut child=output.installation.spawn(cmd).context("Starting exact private Native menu supervisor")?;
        let (send, receive)=mpsc::sync_channel(256);
        if let Some(stdout)=child.stdout.take() {
            let tx=send.clone(); thread::spawn(move||read_lines(stdout,"stdout",tx));
        }
        if let Some(stderr)=child.stderr.take() {
            let tx=send.clone(); thread::spawn(move||read_lines(stderr,"stderr",tx));
        }
        drop(send);
        let mut sent=false;
        let mut last_stop_try=Instant::now()-Duration::from_secs(1);
        let mut exit=None;
        let mut disconnected=false;
        let mut ended=None;
        loop {
            if !sent && self.active.lock().unwrap().cancelled && last_stop_try.elapsed()>=Duration::from_secs(1) {
                last_stop_try=Instant::now();
                match session.cancel() {
                    Ok(()) => { sent=true; output.note("Stop requested; waiting for private supervisor restoration."); }
                    Err(e) => { output.note(format!("Could not record private Stop yet; waiting/retrying without killing the supervisor: {e:#}")); }
                }
            }
            let mut lines=Vec::new();
            if !disconnected {
                match receive.recv_timeout(Duration::from_millis(100)) {
                    Ok(line)=>lines.push(line),
                    Err(mpsc::RecvTimeoutError::Disconnected)=>disconnected=true,
                    Err(mpsc::RecvTimeoutError::Timeout)=>{},
                }
                for _ in 0..255 {
                    match receive.try_recv() {
                        Ok(line)=>lines.push(line),
                        Err(mpsc::TryRecvError::Disconnected)=>{disconnected=true;break;},
                        Err(mpsc::TryRecvError::Empty)=>break,
                    }
                }
            } else { thread::sleep(Duration::from_millis(100)); }
            if !lines.is_empty(){output.lines(&lines);}
            if exit.is_none() {
                match child.try_wait() {
                    Ok(Some(status))=>{exit=Some(status);ended=Some(Instant::now());},
                    Ok(None)=>{},
                    Err(e)=>{output.note(format!("Private supervisor wait check failed; retaining ownership: {e:#}"));thread::sleep(Duration::from_secs(1));}
                }
            }
            if exit.is_some() && (disconnected || ended.is_some_and(|t|t.elapsed()>Duration::from_secs(1))) { break; }
        }
        let done=session.finish(exit.context("Missing private supervisor exit")?)?;
        // Only a matching actual restoration result releases the child
        // receipt; failure leaves the lease's recovery evidence intact.
        output.installation.reaped();
        Ok(done)
    }
    #[cfg(not(windows))]
    pub fn start_enginehook(
        &self,
        _app: AppHandle,
        _base: &Path,
        _config: Config,
        _options: crate::enginehook::Options,
        _action: crate::enginehook::Action,
    ) -> Result<()> {
        anyhow::bail!("Native preview is Windows-only")
    }
    #[cfg(windows)]
    fn execute_enginehook(
        &self,
        plan: &mut crate::enginehook::Plan,
        output: &mut Output,
    ) -> Result<()> {
        use crate::enginehook::{self, Action};
        self.check_cancelled()?;
        if plan.action == Action::Update {
            output.message("Verifying and staging pinned Native runtime");
            plan.stage_update(|| self.check_cancelled())?;
            self.check_cancelled()?;
        }
        let cmd = plan
            .command
            .take()
            .context("Native command already consumed")?;
        let (mut job, mut child) = enginehook::Job::spawn(cmd, &mut output.installation)?;
        let stdout = child.stdout.take().context("Missing Native stdout")?;
        let stderr = child.stderr.take().context("Missing Native stderr")?;
        let (send, receive) = mpsc::sync_channel(256);
        let errors = send.clone();
        thread::spawn(move || read_lines(stdout, "stdout", send));
        thread::spawn(move || read_lines(stderr, "stderr", errors));
        output.message(match plan.action {
            Action::Prepare => "Preparing required Native data, then optional pipeline precompilation (on by default)",
            Action::Prewarm => "Checking Native assets and prewarming shaders and pipelines",
            Action::FullKnown => "Verifying existing data, then precompiling all known applicable shaders and pipelines",
            Action::Update if plan.verify_only_update() => "Verifying existing Native data (no shader or pipeline prewarm)",
            Action::Update => "Checking prepared Native data and warming updated pipelines",
            Action::Play => "Native starting",
            Action::Benchmark => "Native benchmark starting",
        });
        let mut done = false;
        let skip_supported=plan.setup_pipeline_skip_supported();
        let mut setup_evidence=enginehook::SetupPipelineEvidence::default();
        let mut exit = None;
        let mut disconnected = false;
        let mut stop_at = None;
        let mut reason: Option<String> = None;
        let mut last_pressure = Instant::now() - Duration::from_secs(1);
        let mut force = false;
        let mut tree_done = false;
        let mut last_exit = None;
        while !tree_done || !disconnected {
            let mut lines = Vec::new();
            match receive.recv_timeout(Duration::from_millis(100)) {
                Ok(line) => lines.push(line),
                Err(mpsc::RecvTimeoutError::Disconnected) => disconnected = true,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            for _ in 0..255 {
                match receive.try_recv() {
                    Ok(line) => lines.push(line),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                }
            }
            for line in &lines {
                if let Some(note)=plan.observe_product_output(&line.text) {
                    output.note(&note);
                }
                if line.source == "stdout" && reason.is_none()
                    && let Err(e) = plan.consume_native_output(&line.text)
                {
                    reason = Some(format!("Native optional warmup/reuse verification failed: {e:#}"));
                    self.stop()?;
                }
                if skip_supported&&line.source=="stdout"&&setup_evidence.observe(&line.text) {
                    output.message("Optional Native pipeline precompilation. Stop in the Native preparation window to skip it and finish setup; launcher Cancel still stops setup.");
                    output.note("Required Native conversion and translated-shader stage ended. Optional pipeline precompilation is running; Stop in its own window skips it, not all setup.");
                }
                if line.source == "stdout" && enginehook::prewarm_done(&line.text) {
                    done = true;
                }
                if line.text.contains("preparation    stopped;") {
                    done = false;
                }
                if line
                    .text
                    .contains("settings: enginehook-settings.ini not used")
                    && reason.is_none()
                {
                    reason=Some("Native renderer refused the isolated settings file; refusing default/automatic conversion workers.".into());
                    self.stop()?;
                }
            }
            if !lines.is_empty() {
                output.lines(&lines);
            }
            if !tree_done {
                if plan.action.uses_supervised_resource_limits()
                    && last_pressure.elapsed() >= Duration::from_secs(1) {
                    last_pressure = Instant::now();
                    let stop = match enginehook::pressure(&plan.paths.root) {
                        Ok(p) => p.stop_reason().map(str::to_owned),
                        Err(e) => Some(format!("Cannot verify Native resource headroom: {e:#}")),
                    };
                    if let Some(stop) = stop
                        && reason.is_none()
                    {
                        reason = Some(stop.clone());
                        output.note(if plan.verify_only_update(){
                            format!("Native verification safety stop: {stop}. Existing data and runtime selection remain; no conversion or prewarm requested.")
                        }else if plan.action==Action::FullKnown {
                            format!("Native safety stop: {stop}. Successfully warmed keys may be retained; no conversion requested.")
                        } else {format!("Native safety stop: {stop}. Partial conversion will be retained.")});
                        self.stop()?;
                    }
                }
                let cancel = self.active.lock().unwrap().cancelled;
                if cancel {
                    let at = *stop_at.get_or_insert_with(Instant::now);
                    if !force && at.elapsed() < Duration::from_secs(15) {
                        job.request_close();
                    } else if !force {
                        output.note("Native process did not stop within the grace period; closing its isolated job.");
                        job.kill()?;
                        force = true;
                    }
                }
                if exit.is_none() {
                    exit = child.try_wait()?;
                }
                if exit.is_some() && !job.active()? {
                    tree_done = true;
                    output.installation.reaped();
                    last_exit = Some(Instant::now());
                }
            }
            if tree_done && last_exit.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
                break;
            }
            if disconnected && !tree_done {
                thread::sleep(Duration::from_millis(100));
            }
        }
        let cancelled = self.active.lock().unwrap().cancelled;
        if let Some(reason) = reason {
            if plan.action==Action::FullKnown {
                plan.verify_full_known_preserved().with_context(||format!("Native safety stop: {reason}; could not confirm unchanged prepared data"))?;
                anyhow::bail!("Native safety stop: {reason}. Full-known precompile not completed; prepared data and selected runtime retained.");
            }
            anyhow::bail!("Native safety stop: {reason}. Partial data kept.");
        }
        let exit = exit.context("Native process exit missing")?;
        if let Some(summary)=plan.product_runtime_summary(){output.note(&summary);}
        // The stock native window's own Cancel can be accepted as a
        // converted-only setup result only after its real optional-stage
        // terminal line, a clean exit, full pipe drain and reaped owned job.
        // Never reinterpret an outer Stop, resource stop, forced close or
        // damaged stream (and never claim the old full-prewarm marker).
        if skip_supported&&!done&&!cancelled&&!force&&exit.success()&&tree_done&&disconnected
            && let Some(progress)=setup_evidence.skipped_after_conversion()
        {
            plan.complete_skipped_setup(progress,||self.check_cancelled(),||self.seal_native_activation())
                .with_context(||format!("Native optional setup skip verification failed ({exit})"))?;
            output.note("Native converted data verified; optional pipeline precompilation skipped (not a warm-cache completion).");
        }else{
            plan.complete(exit.success(), done, cancelled, || self.check_cancelled(), || self.seal_native_activation())
                .with_context(|| format!("Native exited ({exit})"))?;
        }
        if plan.verify_only_update(){
            output.note("Native update verified the existing compatible converted stores; shader/pipeline precompilation was not performed.");
        }
        Ok(())
    }
}


#[cfg(test)]
#[test]
fn native_activation_cancel_gate_is_linearized() {
    let runner = Runner::default();
    {
        let _op = runner.reserve(Kind::Shaders).unwrap();
        runner.stop().unwrap();
        assert!(runner.seal_native_activation().is_err());
    }
    {
        let _op = runner.reserve(Kind::Shaders).unwrap();
        runner.seal_native_activation().unwrap();
        runner.stop().unwrap();
        assert!(!runner.active.lock().unwrap().cancelled);
    }
    {
        let _op = runner.reserve(Kind::Shaders).unwrap();
        runner.stop().unwrap();
        assert!(runner.active.lock().unwrap().cancelled);
    }
}
