use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use eframe::egui;

pub type SingleInstanceIpc = (
    mpsc::Receiver<(Vec<PathBuf>, bool)>,
    Arc<Mutex<Option<egui::Context>>>,
);

pub fn try_forward_to_running_instance(lock_path: &Path, paths: &[PathBuf], append: bool) -> bool {
    let content = match std::fs::read_to_string(lock_path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return false,
        Err(e) => {
            tracing::warn!(path = %lock_path.display(), error = %e, "Failed to read instance lock file");
            return false;
        }
    };
    let mut lines = content.lines();
    let Some(port) = lines.next().and_then(|p| p.trim().parse::<u16>().ok()) else {
        tracing::warn!(path = %lock_path.display(), "Malformed port in instance lock file");
        return false;
    };
    let Some(token) = lines.next().map(str::trim) else {
        tracing::warn!(path = %lock_path.display(), "Missing token in instance lock file");
        return false;
    };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = match TcpStream::connect_timeout(&addr, Duration::from_millis(250)) {
        Ok(s) => s,
        Err(e) => {
            tracing::debug!(%addr, error = %e, "Existing instance lock unreachable; starting fresh instance");
            return false;
        }
    };
    if let Err(e) = stream.set_read_timeout(Some(Duration::from_millis(400))) {
        tracing::debug!(error = %e, "Failed to set IPC client read timeout");
    }
    let mut line = format!("{token}\t{}", u8::from(append));
    for p in paths {
        line.push('\t');
        line.push_str(&p.to_string_lossy().replace(['\t', '\n', '\r'], " "));
    }
    line.push('\n');
    if let Err(e) = stream.write_all(line.as_bytes()) {
        tracing::warn!(error = %e, "Failed to write IPC forwarding message");
        return false;
    }
    let mut resp = String::new();
    let mut reader = BufReader::new(stream);
    match reader.read_line(&mut resp) {
        Ok(_) => resp.trim() == "OK",
        Err(e) => {
            tracing::warn!(error = %e, "Failed to read IPC forwarding acknowledgement");
            false
        }
    }
}

pub fn start_ipc_server(lock_path: &Path) -> Option<SingleInstanceIpc> {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!(error = %e, "Failed to bind single-instance IPC socket");
            return None;
        }
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => {
            tracing::warn!(error = %e, "Failed to query IPC socket local address");
            return None;
        }
    };
    let token = format!(
        "{:x}{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1)
    );
    if let Some(parent) = lock_path.parent()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        tracing::warn!(path = %parent.display(), error = %e, "Failed to create IPC lock directory");
        return None;
    }
    if let Err(e) = std::fs::write(lock_path, format!("{port}\n{token}\n")) {
        tracing::warn!(path = %lock_path.display(), error = %e, "Failed to write IPC lock file");
        return None;
    }

    let (tx, rx) = mpsc::channel::<(Vec<PathBuf>, bool)>();
    let ui_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let ui_ctx_clone = Arc::clone(&ui_ctx);

    if let Err(e) = std::thread::Builder::new()
        .name("krate-ipc".to_string())
        .spawn(move || {
            for incoming in listener.incoming() {
                let stream = match incoming {
                    Ok(s) => s,
                    Err(e) => {
                        tracing::warn!(error = %e, "IPC listener accept failed");
                        continue;
                    }
                };
                if let Err(e) = stream.set_read_timeout(Some(Duration::from_secs(2))) {
                    tracing::debug!(error = %e, "Failed to set IPC server read timeout");
                }
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) => continue,
                    Ok(_) => {
                        let mut parts = line.trim_end_matches(['\r', '\n']).split('\t');
                        let got_tok = parts.next().unwrap_or("");
                        if got_tok == token {
                            let append = parts.next().unwrap_or("0") == "1";
                            let paths: Vec<PathBuf> = parts
                                .filter(|s| !s.is_empty())
                                .map(PathBuf::from)
                                .filter(|p| p.exists())
                                .collect();
                            if let Err(e) = tx.send((paths, append)) {
                                tracing::warn!(error = %e, "IPC channel receiver dropped");
                                break;
                            }
                            match ui_ctx_clone.lock() {
                                Ok(guard) => {
                                    if let Some(ref c) = *guard {
                                        c.request_repaint();
                                    }
                                }
                                Err(e) => {
                                    tracing::error!(error = %e, "IPC ui_ctx mutex poisoned");
                                }
                            }
                            let mut stream = reader.into_inner();
                            if let Err(e) = stream.write_all(b"OK\n") {
                                tracing::debug!(error = %e, "Failed to write IPC OK response");
                            }
                        } else {
                            tracing::warn!("Rejected IPC connection with invalid token");
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "Failed to read IPC payload line");
                    }
                }
            }
        })
    {
        tracing::error!(error = %e, "Failed to spawn IPC listener thread");
        return None;
    }

    Some((rx, ui_ctx))
}

