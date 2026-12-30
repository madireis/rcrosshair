use crate::config::{CANVAS_SIZE, CrosshairConfig};
use crate::render::render_overlay_argb;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixListener;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer::WlBuffer,
    wl_compositor::WlCompositor,
    wl_registry::WlRegistry,
    wl_region::WlRegion,
    wl_shm::{Format, WlShm},
    wl_shm_pool::WlShmPool,
    wl_surface::WlSurface,
};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1},
    zwlr_layer_surface_v1::{self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1},
};

struct OverlayState {
    config: CrosshairConfig,
    configured: bool,
    surface: WlSurface,
    layer_surface: ZwlrLayerSurfaceV1,
    shm_file: fs::File,
    _pool: WlShmPool,
    buffer: WlBuffer,
    conn: Connection,
}

impl OverlayState {
    fn redraw(&mut self) {
        if !self.configured {
            return;
        }
        let pixels = render_overlay_argb(&self.config);
        let _ = self.shm_file.seek(SeekFrom::Start(0));
        let _ = self.shm_file.write_all(&pixels);
        let _ = self.shm_file.flush();

        self.surface.attach(Some(&self.buffer), 0, 0);
        self.surface
            .damage_buffer(0, 0, CANVAS_SIZE as i32, CANVAS_SIZE as i32);
        self.surface.commit();
        let _ = self.conn.flush();
    }
}

struct AppData {
    overlay: Arc<Mutex<OverlayState>>,
    running: Arc<AtomicBool>,
}

impl Dispatch<WlRegistry, GlobalListContents> for AppData {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: wayland_client::protocol::wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for AppData {
    fn event(
        state: &mut Self,
        proxy: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                proxy.ack_configure(serial);
                if let Ok(mut ov) = state.overlay.lock() {
                    ov.configured = true;
                    ov.redraw();
                }
            }
            zwlr_layer_surface_v1::Event::Closed => {
                state.running.store(false, Ordering::SeqCst);
            }
            _ => {}
        }
    }
}

delegate_noop!(AppData: ignore WlCompositor);
delegate_noop!(AppData: ignore WlSurface);
delegate_noop!(AppData: ignore WlRegion);
delegate_noop!(AppData: ignore WlShm);
delegate_noop!(AppData: ignore WlShmPool);
delegate_noop!(AppData: ignore WlBuffer);
delegate_noop!(AppData: ignore ZwlrLayerShellV1);

pub fn run_daemon() -> Result<(), Box<dyn std::error::Error>> {
    let conn = Connection::connect_to_env()?;
    let (globals, mut event_queue) = registry_queue_init::<AppData>(&conn)?;
    let qh = event_queue.handle();

    let compositor: WlCompositor = globals.bind(&qh, 1..=6, ())?;
    let shm: WlShm = globals.bind(&qh, 1..=1, ())?;
    let layer_shell: ZwlrLayerShellV1 = globals.bind(&qh, 1..=4, ())?;

    let surface = compositor.create_surface(&qh, ());
    // Empty input region => 100% click-through
    let empty_region = compositor.create_region(&qh, ());
    surface.set_input_region(Some(&empty_region));
    empty_region.destroy();

    let layer_surface = layer_shell.get_layer_surface(
        &surface,
        None,
        Layer::Overlay,
        "rcrosshair".to_string(),
        &qh,
        (),
    );
    layer_surface.set_size(CANVAS_SIZE, CANVAS_SIZE);
    layer_surface.set_anchor(Anchor::empty());
    layer_surface.set_exclusive_zone(-1);
    layer_surface.set_keyboard_interactivity(KeyboardInteractivity::None);
    surface.commit();

    let byte_size = (CANVAS_SIZE * CANVAS_SIZE * 4) as i32;
    let shm_path = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
        .join(format!("rcrosshair-shm-{}", std::process::id()));

    let shm_file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&shm_path)?;
    shm_file.set_len(byte_size as u64)?;
    let _ = fs::remove_file(&shm_path);

    let pool = shm.create_pool(shm_file.as_fd(), byte_size, &qh, ());
    let buffer = pool.create_buffer(
        0,
        CANVAS_SIZE as i32,
        CANVAS_SIZE as i32,
        (CANVAS_SIZE * 4) as i32,
        Format::Argb8888,
        &qh,
        (),
    );

    let config = CrosshairConfig::load();
    let overlay = Arc::new(Mutex::new(OverlayState {
        config,
        configured: false,
        surface,
        layer_surface,
        shm_file,
        _pool: pool,
        buffer,
        conn: conn.clone(),
    }));

    let running = Arc::new(AtomicBool::new(true));
    let sock_path = CrosshairConfig::socket_path();
    let _ = fs::remove_file(&sock_path);
    let listener = UnixListener::bind(&sock_path)?;

    let ov_ipc = Arc::clone(&overlay);
    let run_ipc = Arc::clone(&running);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if !run_ipc.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut stream) = stream else { continue };
            let mut cmd = String::new();
            if stream.read_to_string(&mut cmd).is_err() {
                continue;
            }
            let cmd = cmd.trim();
            match cmd {
                "reload" => {
                    if let Ok(mut ov) = ov_ipc.lock() {
                        ov.config = CrosshairConfig::load();
                        ov.redraw();
                    }
                    let _ = stream.write_all(b"ok\n");
                }
                "toggle" => {
                    if let Ok(mut ov) = ov_ipc.lock() {
                        ov.config.visible = !ov.config.visible;
                        let _ = ov.config.save();
                        ov.redraw();
                    }
                    let _ = stream.write_all(b"ok\n");
                }
                "show" => {
                    if let Ok(mut ov) = ov_ipc.lock() {
                        ov.config.visible = true;
                        let _ = ov.config.save();
                        ov.redraw();
                    }
                    let _ = stream.write_all(b"ok\n");
                }
                "hide" => {
                    if let Ok(mut ov) = ov_ipc.lock() {
                        ov.config.visible = false;
                        let _ = ov.config.save();
                        ov.redraw();
                    }
                    let _ = stream.write_all(b"ok\n");
                }
                "ping" => {
                    let _ = stream.write_all(b"pong\n");
                }
                "quit" => {
                    run_ipc.store(false, Ordering::SeqCst);
                    let _ = stream.write_all(b"bye\n");
                    let _ = fs::remove_file(CrosshairConfig::socket_path());
                    std::process::exit(0);
                }
                _ => {
                    let _ = stream.write_all(b"unknown\n");
                }
            }
        }
    });

    let mut app_data = AppData {
        overlay: Arc::clone(&overlay),
        running: Arc::clone(&running),
    };

    while running.load(Ordering::SeqCst) {
        event_queue.blocking_dispatch(&mut app_data)?;
    }

    let _ = fs::remove_file(&sock_path);
    Ok(())
}
