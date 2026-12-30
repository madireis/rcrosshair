# rcrosshair

<img src="assets/icon.svg" width="64" height="64" alt="rcrosshair icon" />

Wayland crosshair overlay in Rust.

![rcrosshair UI](assets/ui.png)

## How it works

- `rcrosshair` opens the GTK4 settings window and starts the overlay daemon.
- `rcrosshair --daemon` runs only the Wayland overlay (`wlr-layer-shell` overlay layer, click-through `wl_shm` buffer).
- Closing the UI with **Hide UI (Keep Overlay)** frees the UI memory while keeping the crosshair on screen.

## Customization

- Shapes: Cross / Star (2–12 arms), T-Shape, Chevron, Box, Dot, Circle, Custom PNG
- Geometry: length, thickness, gap, rotation, center dot, outer ring, X/Y offset
- Appearance: color, opacity, black outline
- Config file: `~/.config/rcrosshair/config.json`

## Requirements

- Wayland compositor with `wlr-layer-shell` (KDE Plasma, Hyprland, Sway, niri, etc.)
- GTK4 (`gtk4`)
- Rust toolchain (`cargo`)

## Build & Install

```bash
cargo build --release
install -Dm755 target/release/rcrosshair ~/.local/bin/rcrosshair
install -Dm644 assets/icon.svg ~/.local/share/icons/hicolor/scalable/apps/rcrosshair.svg
```

## CLI

```text
rcrosshair            Open UI and start overlay
rcrosshair --daemon   Run overlay daemon only
rcrosshair --toggle   Toggle overlay visibility
rcrosshair --show     Show overlay
rcrosshair --hide     Hide overlay
rcrosshair --reload   Reload config
rcrosshair --quit     Quit overlay daemon
```
