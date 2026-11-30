# Vendored crates and patches

Third-party crates the app needs to change live in `vendor/`, each first
committed exactly as published on crates.io (the commit names the package and
its sha256, which matches `Cargo.lock`), then patched one commit per change.
`[patch.crates-io]` in the workspace manifest points at them. They keep their
own licences and comments; the workspace lints, rustfmt and the no-comments
gate cover `crates/` only (`exclude = ["vendor"]`).

To drop a patch: revert its commit (or, once upstream ships it, delete the
vendored crate and its `[patch.crates-io]` line), then run `./gates.sh`; the
check named in its row turns red if the patch was still needed.

| Patch | Crate | Files | Why | Check that fails without it | Upstream status |
|---|---|---|---|---|---|
| Enable VK_EXT_image_drm_format_modifier when the device supports it | wgpu-hal 29.0.4 | `src/vulkan/adapter.rs` | importing a dma-buf with an explicit DRM format modifier (X-, Y-tiled, CCS, and LINEAR through the modifier path) needs the extension on the device GPUI creates; wgpu-hal 30 enables it the same way | the app refuses to start when GPUI's device lacks the extension, so every frame test in `crates/nestland/tests` fails | not submitted; already in wgpu-hal 30 (drop when gpui-ce moves to wgpu 30) |
| Report physical key codes as `KeyCodeEvent` on Wayland | gpui-ce 0.3.0, gpui_ce_linux 0.3.0 | gpui-ce `src/interactive.rs` (new event and `PlatformInput::KeyCode`), `src/window.rs` (dispatch); gpui_ce_linux `src/linux/wayland/client.rs` (emit it for every `wl_keyboard.key`) | GPUI's key events carry only the translated keystroke and never report modifier keys, so an app that forwards the keyboard to a nested compositor cannot send evdev codes, modifier keys or AltGr; the event carries the evdev code, the direction and the modifier and lock state before the key | `crates/nestland/tests/keyboard.rs`: typed text never reaches the nested client | not submitted |
| Opaque surfaces: `SurfaceOptions { opaque }` and `Surface::opaque` | gpui-ce 0.3.0, gpui_ce_render 0.3.0, gpui_ce_wgpu 0.3.0 | gpui-ce `src/scene.rs` (`PaintSurface::opaque`), `src/window.rs` (`paint_surface_with`), `src/elements/surface.rs` (`SurfaceOptions`, `Surface::opaque`); gpui_ce_render `src/shaders/filters.rs`, `src/shaders/interface.rs` (uniform `opaque` in place of a padding word); gpui_ce_wgpu `src/wgpu_renderer/surfaces.rs`, `surfaces/macos.rs` | the surface shader used the texture's fourth channel as alpha; for `XRGB8888` that byte is padding with an undefined value (Hyprland's frames blended to the wrong colour), so the app had to paint an opaque backdrop behind the surface | `crates/nestland/tests/frames.rs`: with `opaque: false` the nest shows (102, 185, 147) instead of its background (60, 154, 86) | not submitted |
