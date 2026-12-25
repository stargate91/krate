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
    let Ok(content) = std::fs::read_to_string(lock_path) else {
        return false;
    };
    let mut lines = content.lines();
    let Some(port) = lines.next().and_then(|p| p.trim().parse::<u16>().ok()) else {
        return false;
    };
    let Some(token) = lines.next().map(str::trim) else {
        return false;
    };
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let mut line = format!("{token}\t{}", u8::from(append));
    for p in paths {
        line.push('\t');
        line.push_str(&p.to_string_lossy().replace(['\t', '\n', '\r'], " "));
    }
    line.push('\n');
    if stream.write_all(line.as_bytes()).is_err() {
        return false;
    }
    let mut resp = String::new();
    let mut reader = BufReader::new(stream);
    reader.read_line(&mut resp).is_ok() && resp.trim() == "OK"
}

pub fn start_ipc_server(lock_path: &Path) -> Option<SingleInstanceIpc> {
    let listener = TcpListener::bind("127.0.0.1:0").ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = format!(
        "{:x}{:x}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1)
    );
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(lock_path, format!("{port}\n{token}\n")).ok()?;

    let (tx, rx) = mpsc::channel::<(Vec<PathBuf>, bool)>();
    let ui_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let ui_ctx_clone = Arc::clone(&ui_ctx);

    let _ = std::thread::Builder::new()
        .name("krate-ipc".to_string())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_ok() {
                    let mut parts = line.trim_end_matches(['\r', '\n']).split('\t');
                    let got_tok = parts.next().unwrap_or("");
                    if got_tok == token {
                        let append = parts.next().unwrap_or("0") == "1";
                        let paths: Vec<PathBuf> = parts
                            .filter(|s| !s.is_empty())
                            .map(PathBuf::from)
                            .filter(|p| p.exists())
                            .collect();
                        let _ = tx.send((paths, append));
                        if let Ok(guard) = ui_ctx_clone.lock()
                            && let Some(ref c) = *guard
                        {
                            c.request_repaint();
                        }
                        let mut stream = reader.into_inner();
                        let _ = stream.write_all(b"OK\n");
                    }
                }
            }
        });

    Some((rx, ui_ctx))
}

