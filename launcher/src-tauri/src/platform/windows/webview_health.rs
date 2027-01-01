//! The browser can die before JavaScript (including the custom close button)
//! loads. Recovery must not use IPC to the failed browser or replay --play.
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
use windows::{
    Win32::UI::WindowsAndMessaging::*,
    core::{HSTRING, w},
};

static BOOTING: AtomicBool = AtomicBool::new(false);
static CLOSING: std::sync::Mutex<bool> = std::sync::Mutex::new(false);

pub(crate) fn booting() {
    BOOTING.store(true, Ordering::Release);
}

fn lost_page(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> bool {
    matches!(
        kind,
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
            | COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
    )
}

pub(crate) fn watch(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    let timer = app.clone();
    // Covers a browser failure during creation, before registration.
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(25));
        if !BOOTING.load(Ordering::Acquire) {
            recover(timer, true);
        }
    });
    if let Err(err) = window.with_webview(move |view| {
        let handler = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                // SAFETY: a valid out parameter for the lifetime of this callback.
                unsafe { args.ProcessFailedKind(&mut kind)? };
                if lost_page(kind) {
                    let app = app.clone();
                    // Never run a modal message loop inside a WebView2 callback.
                    thread::spawn(move || recover(app, false));
                }
            }
            Ok(())
        }));
        // SAFETY: on the controller's owning thread. WebView2 retains the
        // handler until the single launcher webview is destroyed.
        let mut token = 0;
        if let Err(err) = unsafe {
            view.controller()
                .CoreWebView2()
                .and_then(|web| web.add_ProcessFailed(&handler, &mut token))
        } {
            eprintln!("WebView2 failure handler: {err}");
        }
    }) {
        eprintln!("WebView2 access: {err}");
    }
}

fn recover(app: AppHandle, timeout: bool) {
    // Serialize only recovery workers. A crash during a slow-start prompt must still be delivered.
    let mut closing = CLOSING.lock().unwrap_or_else(|error| error.into_inner());
    if *closing {
        return;
    }
    let state = app.state::<crate::Launcher>();
    let busy = || state.runner.busy() || crate::updater::busy();
    // Never quit a live game or interrupt an update.
    while busy() {
        thread::sleep(Duration::from_secs(1));
    }
    if timeout && BOOTING.load(Ordering::Acquire) {
        return;
    }
    let reason = if timeout {
        "The launcher interface has not started."
    } else {
        "The launcher’s WebView2 process stopped unexpectedly."
    };
    let message = HSTRING::from(format!(
        "{reason}\n\nRetry opens a fresh launcher. Cancel closes it. Unsaved changes may be lost.\n\nIf this repeats, check for overlays such as RivaTuner hooking msedgewebview2.exe."
    ));
    // SAFETY: native, unparented dialog with valid UTF-16 strings. No dependency on the failed browser.
    let answer = unsafe {
        MessageBoxW(
            None,
            &message,
            w!("Vodka Reborn"),
            MB_RETRYCANCEL | MB_ICONWARNING | MB_SETFOREGROUND,
        )
    };
    if timeout && BOOTING.load(Ordering::Acquire) {
        return;
    }
    while busy() || !crate::updater::begin_close() {
        if timeout && BOOTING.load(Ordering::Acquire) {
            return;
        }
        thread::sleep(Duration::from_secs(1));
    }
    *closing = true;

    if answer == IDRETRY {
        let result = crate::shortcut::launcher_path(&app)
            .map_err(anyhow::Error::from)
            .and_then(|exe| crate::instance::restart(&app, &exe));
        if let Err(error) = result {
            crate::startup_failure(&app, error);
            return;
        }
    }
    app.exit(0);
}

#[test]
fn only_main_page_loss_needs_a_new_launcher() {
    assert!(lost_page(
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED
    ));
    assert!(lost_page(
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
    ));
    assert!(!lost_page(
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED
    ));
    assert!(!lost_page(
        COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED
    ));
    assert!(!lost_page(
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE
    ));
}
