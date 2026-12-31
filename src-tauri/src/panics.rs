//! Panics on the app's own threads (#579). A packaged app has no terminal, so Rust's default
//! stderr report is lost; without these, a panicked session worker left no trace anywhere, and a
//! dead reader left the capture looking live while nothing flowed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;

use tauri::{AppHandle, Emitter};

use crate::diagnostics::{Component, Kind};
use crate::session::{stop_session, CAPTURE_STOPPED};

/// The diagnostics message for a panic: the thread, the location and the message, folded to one
/// line (the same shape as the helpers' #346 hook).
pub fn message(thread: &str, location: Option<(&str, u32, u32)>, reason: &str) -> String {
    let reason = reason.replace(['\n', '\r'], " ");
    match location {
        Some((file, line, column)) => {
            format!("panic in thread '{thread}' at {file}:{line}:{column}: {reason}")
        }
        None => format!("panic in thread '{thread}': {reason}"),
    }
}

/// Records every panic on any app thread as one `app thread panic` diagnostics line. The
/// previous hook still runs.
pub fn install_hook(app: AppHandle) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let payload = info.payload();
        let reason = payload
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_string());
        let thread = thread::current();
        let text = message(
            thread.name().unwrap_or("<unnamed>"),
            info.location().map(|l| (l.file(), l.line(), l.column())),
            &reason,
        );
        crate::app::fault(
            &app,
            Component::Capture,
            Kind::Internal,
            "app thread panic",
            &text,
        );
        previous(info);
    }));
}

/// Ends the session when the reader thread unwinds from a panic. Without it the dead reader
/// leaves the helper writing to a pipe nobody reads, the stop flag false and the "Betty is
/// listening" indicator red, with no audio flowing. A stop already requested (the session was
/// ended, or a newer one replaced it) is left alone.
pub struct EndOnPanic {
    app: AppHandle,
    stop: Arc<AtomicBool>,
}

impl EndOnPanic {
    pub fn new(app: &AppHandle, stop: &Arc<AtomicBool>) -> Self {
        Self {
            app: app.clone(),
            stop: stop.clone(),
        }
    }
}

impl Drop for EndOnPanic {
    fn drop(&mut self) {
        if !thread::panicking() || self.stop.load(Ordering::SeqCst) {
            return;
        }
        // A second panic while unwinding would abort the app, so this teardown is contained.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = self.app.emit("capture-error", CAPTURE_STOPPED);
            stop_session(&self.app, true);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::message;

    #[test]
    fn message_is_one_line_with_thread_and_location() {
        assert_eq!(
            message("worker", Some(("src/session.rs", 12, 5)), "bad\nthing"),
            "panic in thread 'worker' at src/session.rs:12:5: bad thing"
        );
        assert_eq!(
            message("<unnamed>", None, "x"),
            "panic in thread '<unnamed>': x"
        );
    }
}
