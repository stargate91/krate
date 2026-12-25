#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use eframe::egui;
use krate::core::settings::parse_cli_args;
use krate::ui::KrateApp;

fn build_app_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let in_border = x < 2 || x >= size - 2 || y < 2 || y >= size - 2;
            let is_k = ((7..=10).contains(&x) && (7..=24).contains(&y))
                || ((11..=23).contains(&x)
                    && ((x as isize - 11 - (15 - y as isize)).abs() <= 1 && y <= 16))
                || ((11..=23).contains(&x)
                    && ((x as isize - 11 - (y as isize - 15)).abs() <= 1 && y >= 15));
            if in_border {
                rgba[idx] = 68;
                rgba[idx + 1] = 132;
                rgba[idx + 2] = 208;
                rgba[idx + 3] = 255;
            } else if is_k {
                rgba[idx] = 240;
                rgba[idx + 1] = 244;
                rgba[idx + 2] = 250;
                rgba[idx + 3] = 255;
            } else {
                rgba[idx] = 26;
                rgba[idx + 1] = 34;
                rgba[idx + 2] = 48;
                rgba[idx + 3] = 255;
            }
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn instance_lock_path() -> PathBuf {
    if let Some(portable) = krate::core::settings::detect_portable_dir() {
        return portable.join("krate_data").join("instance.port");
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("krate").join("instance.port");
    }
    #[cfg(not(windows))]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".cache").join("krate").join("instance.port");
    }
    std::env::temp_dir().join("krate_instance.port")
}

fn try_forward_to_running_instance(lock_path: &Path, paths: &[PathBuf], append: bool) -> bool {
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

type SingleInstanceIpc = (
    mpsc::Receiver<(Vec<PathBuf>, bool)>,
    Arc<Mutex<Option<egui::Context>>>,
);

fn start_ipc_server(lock_path: &Path) -> Option<SingleInstanceIpc> {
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

fn main() -> eframe::Result<()> {
    let cli = parse_cli_args(std::env::args_os().skip(1));
    let lock_path = instance_lock_path();

    if try_forward_to_running_instance(&lock_path, &cli.paths, cli.append) {
        return Ok(());
    }

    let ipc_bundle = start_ipc_server(&lock_path);
    let persistence_path = krate::core::settings::detect_portable_dir().map(|d| d.join("krate_data"));

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Krate — Audio Tag Editor")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([860.0, 560.0])
            .with_icon(build_app_icon())
            .with_drag_and_drop(true),
        persistence_path,
        ..Default::default()
    };

    let initial_paths = cli.paths;
    let initial_append = cli.append;
    let res = eframe::run_native(
        "krate",
        native_options,
        Box::new(move |cc| {
            let mut app = KrateApp::new(cc);
            if let Some((rx, ctx_slot)) = ipc_bundle {
                if let Ok(mut guard) = ctx_slot.lock() {
                    *guard = Some(cc.egui_ctx.clone());
                }
                app.ipc_rx = Some(rx);
            }
            if !initial_paths.is_empty() {
                app.scan_paths(initial_paths, initial_append);
            } else if app.settings.reload_last_folder_on_startup
                && let Some(last) = app.settings.last_folder.clone()
            {
                let p = PathBuf::from(last);
                if p.exists() {
                    app.scan_paths(vec![p], false);
                }
            }
            Ok(Box::new(app))
        }),
    );

    let _ = std::fs::remove_file(&lock_path);
    res
}
