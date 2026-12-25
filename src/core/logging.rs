//! Structured logging initialization, panic hook, and secret redaction helpers.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

use crate::core::platform::default_logs_dir;

const LOG_FILE_PREFIX: &str = "krate.log";
const MAX_RETAINED_LOG_FILES: usize = 7;

static PANIC_HOOK_ONCE: Once = Once::new();

/// Guard keeping the non-blocking log writer flushed until process shutdown.
pub struct LogGuard {
    _file_guard: WorkerGuard,
    pub log_dir: PathBuf,
}

/// Initializes structured tracing to a rolling daily log file (and stderr in debug builds).
///
/// Safe to call multiple times; if a global subscriber is already registered, returns `None`.
pub fn init_logging() -> Option<LogGuard> {
    let log_dir = default_logs_dir();
    if let Err(err) = fs::create_dir_all(&log_dir) {
        eprintln!(
            "Failed to create log directory {}: {err}",
            log_dir.display()
        );
        return None;
    }

    prune_old_log_files(&log_dir, MAX_RETAINED_LOG_FILES);

    let file_appender = tracing_appender::rolling::daily(&log_dir, LOG_FILE_PREFIX);
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        if cfg!(debug_assertions) {
            EnvFilter::new("krate=debug,lofty=warn,ureq=warn,eframe=warn")
        } else {
            EnvFilter::new("krate=info,lofty=warn,ureq=warn,eframe=warn")
        }
    });

    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(true)
        .with_thread_names(true);

    let stderr_layer = cfg!(debug_assertions).then(|| {
        tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .with_ansi(true)
            .with_target(true)
    });

    let subscriber = tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .with(stderr_layer);

    if subscriber.try_init().is_err() {
        return None;
    }

    install_panic_hook();

    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        log_dir = %log_dir.display(),
        "Logging initialized"
    );

    Some(LogGuard {
        _file_guard: guard,
        log_dir,
    })
}

/// Installs a panic hook once so uncaught panics on any thread are recorded in the log file.
pub fn install_panic_hook() {
    PANIC_HOOK_ONCE.call_once(|| {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let thread = std::thread::current();
            let thread_name = thread.name().unwrap_or("<unnamed>");
            let location = info
                .location()
                .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
                .unwrap_or_else(|| "<unknown>".to_string());
            let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else {
                "<non-string panic payload>".to_string()
            };

            tracing::error!(
                thread = thread_name,
                location = %location,
                payload = %payload,
                "Unhandled panic"
            );
            default_hook(info);
        }));
    });
}

/// Redacts sensitive query parameters and tokens from URLs or headers before logging.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    for key in ["client=", "token=", "api_key=", "apikey=", "secret="] {
        let mut cursor = 0;
        while cursor < out.len() {
            let lower_tail = out[cursor..].to_ascii_lowercase();
            let Some(rel_start) = lower_tail.find(key) else {
                break;
            };
            let val_start = cursor + rel_start + key.len();
            let val_end = out[val_start..]
                .find(['&', ' ', '"', '\''])
                .map(|offset| val_start + offset)
                .unwrap_or(out.len());
            out.replace_range(val_start..val_end, "***");
            cursor = val_start + 3;
        }
    }
    out
}

fn prune_old_log_files(log_dir: &Path, keep: usize) {
    let Ok(entries) = fs::read_dir(log_dir) else {
        return;
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(|res| res.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with(LOG_FILE_PREFIX) && entry.path().is_file() {
                Some((name, entry.path()))
            } else {
                None
            }
        })
        .collect();

    if files.len() <= keep {
        return;
    }

    files.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = fs::remove_file(path);
    }
}
