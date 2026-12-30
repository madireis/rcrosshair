use crate::config::{CrosshairConfig, Shape, send_ipc};
use crate::render::render_crosshair;
use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, CheckButton, ColorDialog,
    ColorDialogButton, DrawingArea, DropDown, FileDialog, FileFilter, Label, Orientation, Scale,
    ScrolledWindow, StringList, Switch,
};
use std::cell::RefCell;
use std::process::{Command, Stdio};
use std::rc::Rc;

const PREVIEW_SIZE: i32 = 140;

fn ensure_daemon_running() {
    if send_ipc("ping").is_ok() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = Command::new(exe)
            .arg("--daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        for _ in 0..20 {
            std::thread::sleep(std::time::Duration::from_millis(25));
            if send_ipc("ping").is_ok() {
                break;
            }
        }
    }
}

fn slider_row(
    label_text: &str,
    min: f64,
    max: f64,
    step: f64,
    initial: f64,
) -> (GtkBox, Scale) {
    let row = GtkBox::new(Orientation::Horizontal, 8);
    let lbl = Label::new(Some(label_text));
    lbl.set_width_chars(15);
    lbl.set_xalign(0.0);

    let scale = Scale::with_range(Orientation::Horizontal, min, max, step);
    scale.set_value(initial);
    scale.set_draw_value(true);
    scale.set_digits(if step < 1.0 { 1 } else { 0 });
    scale.set_hexpand(true);

    row.append(&lbl);
    row.append(&scale);
    (row, scale)
}

pub fn run_ui() {
    ensure_daemon_running();

    let app = Application::builder()
        .application_id("org.rcrosshair.app")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();

    app.connect_activate(|app| {
        let cfg = Rc::new(RefCell::new(CrosshairConfig::load()));
        let syncing = Rc::new(RefCell::new(false));

        let win = ApplicationWindow::builder()
            .application(app)
            .title("rcrosshair")
            .icon_name("rcrosshair")
            .default_width(480)
            .default_height(660)
            .build();

        let root = GtkBox::new(Orientation::Vertical, 8);
        root.set_margin_top(10);
        root.set_margin_bottom(10);
        root.set_margin_start(12);
        root.set_margin_end(12);

        // Top bar: Visible switch + Keep Overlay / Quit All
        let top_bar = GtkBox::new(Orientation::Horizontal, 8);
        let vis_lbl = Label::new(Some("Overlay"));
        let vis_switch = Switch::new();
        vis_switch.set_active(cfg.borrow().visible);
        vis_switch.set_valign(Align::Center);

        let spacer = GtkBox::new(Orientation::Horizontal, 0);
        spacer.set_hexpand(true);

        let hide_ui_btn = Button::with_label("Hide UI (Keep Overlay)");
        let quit_all_btn = Button::with_label("Quit All");

        top_bar.append(&vis_lbl);
        top_bar.append(&vis_switch);
        top_bar.append(&spacer);
        top_bar.append(&hide_ui_btn);
        top_bar.append(&quit_all_btn);
        root.append(&top_bar);

        // Preview area
        let preview = DrawingArea::new();
        preview.set_content_width(PREVIEW_SIZE);
        preview.set_content_height(PREVIEW_SIZE);
        preview.set_halign(Align::Center);
        {
            let cfg_p = Rc::clone(&cfg);
            preview.set_draw_func(move |_area, cr, w, h| {
                // Checkerboard dark background
                let tile: i32 = 10;
                for y in (0..h).step_by(tile as usize) {
                    for x in (0..w).step_by(tile as usize) {
                        let even = ((x / tile) + (y / tile)) % 2 == 0;
                        if even {
                            cr.set_source_rgb(0.14, 0.14, 0.16);
                        } else {
                            cr.set_source_rgb(0.20, 0.20, 0.23);
                        }
                        cr.rectangle(x as f64, y as f64, tile as f64, tile as f64);
                        let _ = cr.fill();
                    }
                }

                let size = w.min(h).max(1) as u32;
                let data = render_crosshair(&cfg_p.borrow(), size, true);
                if let Ok(surf) = gtk4::cairo::ImageSurface::create_for_data(
                    data,
                    gtk4::cairo::Format::ARgb32,
                    size as i32,
                    size as i32,
                    (size * 4) as i32,
                ) {
                    let _ = cr.set_source_surface(&surf, 0.0, 0.0);
                    let _ = cr.paint();
                }
            });
        }
        root.append(&preview);

        // Quick Presets
        let preset_box = GtkBox::new(Orientation::Horizontal, 4);
        preset_box.set_halign(Align::Center);
        let p_cross = Button::with_label("Cross");
        let p_dot = Button::with_label("Dot");
        let p_circle = Button::with_label("Circle+Dot");
        let p_t = Button::with_label("T-Cross");
        let p_x = Button::with_label("X-Mark");
        let p_chev = Button::with_label("Chevron");
        let p_box = Button::with_label("Box");
        for b in [&p_cross, &p_dot, &p_circle, &p_t, &p_x, &p_chev, &p_box] {
            preset_box.append(b);
        }
        root.append(&preset_box);

        // Scrollable controls
        let scroll = ScrolledWindow::new();
        scroll.set_vexpand(true);
        let controls = GtkBox::new(Orientation::Vertical, 6);
        controls.set_margin_top(6);
        controls.set_margin_end(6);

        // Shape dropdown
        let shape_row = GtkBox::new(Orientation::Horizontal, 8);
        let shape_lbl = Label::new(Some("Shape"));
        shape_lbl.set_width_chars(15);
        shape_lbl.set_xalign(0.0);
        let shape_labels: Vec<&str> = Shape::ALL.iter().map(|s| s.label()).collect();
        let shape_model = StringList::new(&shape_labels);
        let shape_dd = DropDown::new(Some(shape_model), gtk4::Expression::NONE);
        shape_dd.set_hexpand(true);
        let init_idx = Shape::ALL
            .iter()
            .position(|&s| s == cfg.borrow().shape)
            .unwrap_or(0);
        shape_dd.set_selected(init_idx as u32);
        shape_row.append(&shape_lbl);
        shape_row.append(&shape_dd);
        controls.append(&shape_row);

        let c = cfg.borrow().clone();
        let (arm_row, arm_scale) = slider_row("Arms (Cross)", 2.0, 12.0, 1.0, c.arm_count as f64);
        let (len_row, len_scale) = slider_row("Length", 1.0, 60.0, 0.5, c.length as f64);
        let (thick_row, thick_scale) = slider_row("Thickness", 0.5, 20.0, 0.5, c.thickness as f64);
        let (gap_row, gap_scale) = slider_row("Center Gap", 0.0, 40.0, 0.5, c.gap as f64);
        let (rot_row, rot_scale) = slider_row("Rotation (deg)", 0.0, 360.0, 1.0, c.rotation_deg as f64);

        controls.append(&arm_row);
        controls.append(&len_row);
        controls.append(&thick_row);
        controls.append(&gap_row);
        controls.append(&rot_row);

        // Center dot
        let dot_chk = CheckButton::with_label("Center Dot");
        dot_chk.set_active(c.center_dot);
        controls.append(&dot_chk);
        let (dot_r_row, dot_r_scale) = slider_row("Dot Radius", 0.5, 12.0, 0.2, c.dot_radius as f64);
        controls.append(&dot_r_row);

        // Outer ring
        let ring_chk = CheckButton::with_label("Outer Ring");
        ring_chk.set_active(c.outer_ring);
        controls.append(&ring_chk);
        let (ring_r_row, ring_r_scale) = slider_row("Ring Radius", 2.0, 60.0, 0.5, c.ring_radius as f64);
        let (ring_t_row, ring_t_scale) =
            slider_row("Ring Thickness", 0.5, 12.0, 0.5, c.ring_thickness as f64);
        controls.append(&ring_r_row);
        controls.append(&ring_t_row);

        // Outline
        let out_chk = CheckButton::with_label("Black Outline");
        out_chk.set_active(c.outline);
        controls.append(&out_chk);
        let (out_t_row, out_t_scale) =
            slider_row("Outline Width", 0.5, 6.0, 0.2, c.outline_thickness as f64);
        let (out_o_row, out_o_scale) =
            slider_row("Outline Opacity", 0.1, 1.0, 0.05, c.outline_opacity as f64);
        controls.append(&out_t_row);
        controls.append(&out_o_row);

        // Color & Opacity
        let color_row = GtkBox::new(Orientation::Horizontal, 6);
        let color_lbl = Label::new(Some("Color"));
        color_lbl.set_width_chars(15);
        color_lbl.set_xalign(0.0);
        let color_dialog = ColorDialog::new();
        let color_btn = ColorDialogButton::new(Some(color_dialog));
        color_btn.set_rgba(&gdk::RGBA::new(
            c.color[0] as f32 / 255.0,
            c.color[1] as f32 / 255.0,
            c.color[2] as f32 / 255.0,
            1.0,
        ));
        color_row.append(&color_lbl);
        color_row.append(&color_btn);

        let quick_colors: &[(&str, [u8; 3])] = &[
            ("G", [0, 255, 100]),
            ("C", [0, 240, 255]),
            ("R", [255, 50, 50]),
            ("Y", [255, 230, 0]),
            ("W", [255, 255, 255]),
            ("M", [255, 60, 220]),
        ];
        for &(name, rgb) in quick_colors {
            let b = Button::with_label(name);
            let cfg_c = Rc::clone(&cfg);
            let cb = color_btn.clone();
            let prev = preview.clone();
            b.connect_clicked(move |_| {
                cfg_c.borrow_mut().color = rgb;
                cb.set_rgba(&gdk::RGBA::new(
                    rgb[0] as f32 / 255.0,
                    rgb[1] as f32 / 255.0,
                    rgb[2] as f32 / 255.0,
                    1.0,
                ));
                let _ = cfg_c.borrow().save();
                prev.queue_draw();
                let _ = send_ipc("reload");
            });
            color_row.append(&b);
        }
        controls.append(&color_row);

        let (op_row, op_scale) = slider_row("Opacity", 0.05, 1.0, 0.05, c.opacity as f64);
        let (ox_row, ox_scale) = slider_row("Offset X", -60.0, 60.0, 1.0, c.offset_x as f64);
        let (oy_row, oy_scale) = slider_row("Offset Y", -60.0, 60.0, 1.0, c.offset_y as f64);
        controls.append(&op_row);
        controls.append(&ox_row);
        controls.append(&oy_row);

        // Custom PNG picker
        let png_row = GtkBox::new(Orientation::Horizontal, 8);
        let png_lbl = Label::new(Some("Custom PNG"));
        png_lbl.set_width_chars(15);
        png_lbl.set_xalign(0.0);
        let png_btn = Button::with_label("Choose PNG...");
        let png_path_lbl = Label::new(Some(if c.custom_png_path.is_empty() {
            "(none)"
        } else {
            &c.custom_png_path
        }));
        png_path_lbl.set_ellipsize(gtk4::pango::EllipsizeMode::Start);
        png_path_lbl.set_hexpand(true);
        png_row.append(&png_lbl);
        png_row.append(&png_btn);
        png_row.append(&png_path_lbl);
        controls.append(&png_row);

        let (png_s_row, png_s_scale) =
            slider_row("PNG Size", 8.0, 128.0, 2.0, c.custom_png_size as f64);
        controls.append(&png_s_row);

        scroll.set_child(Some(&controls));
        root.append(&scroll);
        win.set_child(Some(&root));

        // Helper to apply changes & sync daemon
        let apply_change = {
            let cfg = Rc::clone(&cfg);
            let syncing = Rc::clone(&syncing);
            let preview = preview.clone();
            move |f: &dyn Fn(&mut CrosshairConfig)| {
                if *syncing.borrow() {
                    return;
                }
                {
                    let mut c = cfg.borrow_mut();
                    f(&mut c);
                    let _ = c.save();
                }
                preview.queue_draw();
                let _ = send_ipc("reload");
            }
        };

        // Sync UI widgets from config (used by presets)
        let sync_widgets = {
            let cfg = Rc::clone(&cfg);
            let syncing = Rc::clone(&syncing);
            let preview = preview.clone();
            let shape_dd = shape_dd.clone();
            let arm_scale = arm_scale.clone();
            let len_scale = len_scale.clone();
            let thick_scale = thick_scale.clone();
            let gap_scale = gap_scale.clone();
            let rot_scale = rot_scale.clone();
            let dot_chk = dot_chk.clone();
            let dot_r_scale = dot_r_scale.clone();
            let ring_chk = ring_chk.clone();
            let ring_r_scale = ring_r_scale.clone();
            let ring_t_scale = ring_t_scale.clone();
            let out_chk = out_chk.clone();
            move || {
                *syncing.borrow_mut() = true;
                {
                    let c = cfg.borrow();
                    let idx = Shape::ALL.iter().position(|&s| s == c.shape).unwrap_or(0);
                    shape_dd.set_selected(idx as u32);
                    arm_scale.set_value(c.arm_count as f64);
                    len_scale.set_value(c.length as f64);
                    thick_scale.set_value(c.thickness as f64);
                    gap_scale.set_value(c.gap as f64);
                    rot_scale.set_value(c.rotation_deg as f64);
                    dot_chk.set_active(c.center_dot);
                    dot_r_scale.set_value(c.dot_radius as f64);
                    ring_chk.set_active(c.outer_ring);
                    ring_r_scale.set_value(c.ring_radius as f64);
                    ring_t_scale.set_value(c.ring_thickness as f64);
                    out_chk.set_active(c.outline);
                    let _ = c.save();
                }
                *syncing.borrow_mut() = false;
                preview.queue_draw();
                let _ = send_ipc("reload");
            }
        };

        // Connect preset buttons
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_cross.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::Cross;
                    c.arm_count = 4;
                    c.length = 10.0;
                    c.thickness = 2.0;
                    c.gap = 4.0;
                    c.rotation_deg = 0.0;
                    c.center_dot = true;
                    c.outer_ring = false;
                }
                sync();
            });
        }
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_dot.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::DotOnly;
                    c.dot_radius = 2.5;
                    c.outer_ring = false;
                }
                sync();
            });
        }
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_circle.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::CircleOnly;
                    c.ring_radius = 12.0;
                    c.ring_thickness = 2.0;
                    c.center_dot = true;
                    c.dot_radius = 1.8;
                    c.outer_ring = false;
                }
                sync();
            });
        }
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_t.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::TShape;
                    c.length = 10.0;
                    c.thickness = 2.0;
                    c.gap = 4.0;
                    c.rotation_deg = 0.0;
                    c.center_dot = true;
                    c.outer_ring = false;
                }
                sync();
            });
        }
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_x.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::Cross;
                    c.arm_count = 4;
                    c.length = 10.0;
                    c.thickness = 2.0;
                    c.gap = 4.0;
                    c.rotation_deg = 45.0;
                    c.center_dot = false;
                    c.outer_ring = false;
                }
                sync();
            });
        }
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_chev.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::Chevron;
                    c.length = 10.0;
                    c.thickness = 2.0;
                    c.gap = 0.0;
                    c.rotation_deg = 0.0;
                    c.center_dot = false;
                    c.outer_ring = false;
                }
                sync();
            });
        }
        {
            let cfg = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            p_box.connect_clicked(move |_| {
                {
                    let mut c = cfg.borrow_mut();
                    c.shape = Shape::Box;
                    c.length = 6.0;
                    c.thickness = 2.0;
                    c.gap = 8.0;
                    c.rotation_deg = 0.0;
                    c.center_dot = true;
                    c.outer_ring = false;
                }
                sync();
            });
        }

        // Connect widget signals
        {
            let apply = apply_change.clone();
            vis_switch.connect_state_set(move |_, active| {
                apply(&|c| c.visible = active);
                gtk4::glib::Propagation::Proceed
            });
        }
        {
            let apply = apply_change.clone();
            shape_dd.connect_selected_notify(move |dd| {
                let idx = dd.selected() as usize;
                if let Some(&s) = Shape::ALL.get(idx) {
                    apply(&|c| c.shape = s);
                }
            });
        }
        {
            let apply = apply_change.clone();
            arm_scale.connect_value_changed(move |s| {
                let v = s.value().round() as u8;
                apply(&|c| c.arm_count = v);
            });
        }
        {
            let apply = apply_change.clone();
            len_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.length = v);
            });
        }
        {
            let apply = apply_change.clone();
            thick_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.thickness = v);
            });
        }
        {
            let apply = apply_change.clone();
            gap_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.gap = v);
            });
        }
        {
            let apply = apply_change.clone();
            rot_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.rotation_deg = v);
            });
        }
        {
            let apply = apply_change.clone();
            dot_chk.connect_toggled(move |b| {
                let v = b.is_active();
                apply(&|c| c.center_dot = v);
            });
        }
        {
            let apply = apply_change.clone();
            dot_r_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.dot_radius = v);
            });
        }
        {
            let apply = apply_change.clone();
            ring_chk.connect_toggled(move |b| {
                let v = b.is_active();
                apply(&|c| c.outer_ring = v);
            });
        }
        {
            let apply = apply_change.clone();
            ring_r_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.ring_radius = v);
            });
        }
        {
            let apply = apply_change.clone();
            ring_t_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.ring_thickness = v);
            });
        }
        {
            let apply = apply_change.clone();
            out_chk.connect_toggled(move |b| {
                let v = b.is_active();
                apply(&|c| c.outline = v);
            });
        }
        {
            let apply = apply_change.clone();
            out_t_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.outline_thickness = v);
            });
        }
        {
            let apply = apply_change.clone();
            out_o_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.outline_opacity = v);
            });
        }
        {
            let apply = apply_change.clone();
            color_btn.connect_rgba_notify(move |b| {
                let rgba = b.rgba();
                let rgb = [
                    (rgba.red() * 255.0).round() as u8,
                    (rgba.green() * 255.0).round() as u8,
                    (rgba.blue() * 255.0).round() as u8,
                ];
                apply(&|c| c.color = rgb);
            });
        }
        {
            let apply = apply_change.clone();
            op_scale.connect_value_changed(move |s| {
                let v = s.value() as f32;
                apply(&|c| c.opacity = v);
            });
        }
        {
            let apply = apply_change.clone();
            ox_scale.connect_value_changed(move |s| {
                let v = s.value().round() as i32;
                apply(&|c| c.offset_x = v);
            });
        }
        {
            let apply = apply_change.clone();
            oy_scale.connect_value_changed(move |s| {
                let v = s.value().round() as i32;
                apply(&|c| c.offset_y = v);
            });
        }
        {
            let apply = apply_change.clone();
            png_s_scale.connect_value_changed(move |s| {
                let v = s.value().round() as u32;
                apply(&|c| c.custom_png_size = v);
            });
        }
        {
            let win_c = win.clone();
            let cfg_c = Rc::clone(&cfg);
            let sync = sync_widgets.clone();
            let lbl = png_path_lbl.clone();
            png_btn.connect_clicked(move |_| {
                let filter = FileFilter::new();
                filter.set_name(Some("PNG Images"));
                filter.add_mime_type("image/png");
                let filters = gio::ListStore::new::<FileFilter>();
                filters.append(&filter);

                let dialog = FileDialog::builder()
                    .title("Select Crosshair PNG")
                    .filters(&filters)
                    .build();
                let cfg_inner = Rc::clone(&cfg_c);
                let sync_inner = sync.clone();
                let lbl_inner = lbl.clone();
                dialog.open(Some(&win_c), gio::Cancellable::NONE, move |res| {
                    if let Ok(file) = res
                        && let Some(path) = file.path()
                    {
                        let p = path.to_string_lossy().to_string();
                        lbl_inner.set_text(&p);
                        {
                            let mut c = cfg_inner.borrow_mut();
                            c.custom_png_path = p;
                            c.shape = Shape::CustomPng;
                        }
                        sync_inner();
                    }
                });
            });
        }

        // Window action buttons
        {
            let win_c = win.clone();
            hide_ui_btn.connect_clicked(move |_| {
                win_c.close();
            });
        }
        {
            let win_c = win.clone();
            quit_all_btn.connect_clicked(move |_| {
                let _ = send_ipc("quit");
                win_c.close();
            });
        }

        win.present();

        if let Ok(shot_path) = std::env::var("RCROSSHAIR_SCREENSHOT") {
            let win_s = win.clone();
            gtk4::glib::timeout_add_local_once(
                std::time::Duration::from_millis(600),
                move || {
                    let w = win_s.width().max(1) as f64;
                    let h = win_s.height().max(1) as f64;
                    let paintable = gtk4::WidgetPaintable::new(Some(&win_s));
                    let snap = gtk4::Snapshot::new();
                    paintable.snapshot(&snap, w, h);
                    if let (Some(node), Some(renderer)) = (snap.to_node(), win_s.renderer()) {
                        let tex = renderer.render_texture(&node, None);
                        let _ = tex.save_to_png(&shot_path);
                    }
                    let _ = send_ipc("quit");
                    win_s.close();
                },
            );
        }
    });

    app.run_with_args::<&str>(&[]);
}
