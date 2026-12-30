mod config;
mod daemon;
mod render;
mod ui;

use config::send_ipc;

fn main() {
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("--daemon") => {
            if let Err(e) = daemon::run_daemon() {
                eprintln!("rcrosshair daemon error: {e}");
                std::process::exit(1);
            }
        }
        Some("--toggle") => {
            let _ = send_ipc("toggle");
        }
        Some("--show") => {
            let _ = send_ipc("show");
        }
        Some("--hide") => {
            let _ = send_ipc("hide");
        }
        Some("--reload") => {
            let _ = send_ipc("reload");
        }
        Some("--quit") => {
            let _ = send_ipc("quit");
        }
        Some("--help" | "-h") => {
            println!(
                "rcrosshair - Lightweight Wayland crosshair overlay\n\
                 Usage:\n\
                   rcrosshair            Open UI & start overlay\n\
                   rcrosshair --daemon   Run lightweight overlay daemon only\n\
                   rcrosshair --toggle   Toggle overlay visibility\n\
                   rcrosshair --show     Show overlay\n\
                   rcrosshair --hide     Hide overlay\n\
                   rcrosshair --reload   Reload config\n\
                   rcrosshair --quit     Quit overlay daemon"
            );
        }
        _ => ui::run_ui(),
    }
}
