# Vendored crates and patches

Third-party crates the app needs to change live in `vendor/`, each first
committed exactly as published on crates.io (the commit names the package and
its sha256, which matches `Cargo.lock`), then patched one commit per change.
`[patch.crates-io]` in the workspace manifest points at them. They keep their
own licences and comments; the workspace lints, rustfmt and the no-comments
gate cover `crates/` only (`exclude = ["vendor"]`).

| Crate | Version | sha256 of the crates.io package (as in `Cargo.lock`) |
|---|---|---|
| wgpu-hal | 29.0.4 | 97ace1c17727311c22a46e4e3faf56ea6de81af99dcc839bdfb54857b94d448d |
| gpui-ce | 0.3.0 | 7691a905fc9b283228c14b9b5ca93d002be88e203aa5878746152210b33c8dbf |
| gpui_ce_linux | 0.3.0 | e471c10455ec436ba6d9a41f2e08db60576283ccd1f51a844e4d72810a297e28 |
| gpui_ce_render | 0.3.0 | 3b326f0a39d3ca9c3e40efa3156bf4d371158e1c2281258bb6dafd97a6f321ca |
| gpui_ce_wgpu | 0.3.0 | d3168d4877f63a3e4a36dce067dd3c19d6df5604be3ac0d357da2aedc9e44db0 |

`git diff` against the commit that vendored a crate shows every change made to
it. To drop a patch: revert its commit (or, once upstream ships it, delete the
vendored crate and its `[patch.crates-io]` line), then run `./gates.sh`; the
check named in its row turns red if the patch was still needed. Patches that
add API the app uses (`KeyCodeEvent`, `SurfaceOptions`, `CursorStyle::None`,
`texture_from_raw_foreign`) need the app's call sites changed with them.

The vendored crates are path dependencies, so rustc prints their own warnings
(gpui_ce_wgpu 0.3.0 has a future-incompatibility warning about its recursion
limit); `-D warnings` applies to the workspace members only.

| Patch | Crate | Files | Why | Check that fails without it | Upstream status |
|---|---|---|---|---|---|
| Enable VK_EXT_image_drm_format_modifier when the device supports it | wgpu-hal 29.0.4 | `src/vulkan/adapter.rs` | importing a dma-buf with an explicit DRM format modifier (X-, Y-tiled, CCS, and LINEAR through the modifier path) needs the extension on the device GPUI creates; wgpu-hal 30 enables it the same way | the app refuses to start when GPUI's device lacks the extension, so every frame test in `crates/nestland/tests` fails | not submitted; already in wgpu-hal 30 (drop when gpui-ce moves to wgpu 30) |
| Report physical key codes as `KeyCodeEvent` on Wayland | gpui-ce 0.3.0, gpui_ce_linux 0.3.0 | gpui-ce `src/interactive.rs` (new event and `PlatformInput::KeyCode`), `src/window.rs` (dispatch); gpui_ce_linux `src/linux/wayland/client.rs` (emit it for every `wl_keyboard.key`) | GPUI's key events carry only the translated keystroke and never report modifier keys, so an app that forwards the keyboard to a nested compositor cannot send evdev codes, modifier keys or AltGr; the event carries the evdev code, the direction and the modifier and lock state before the key | the app does not compile without `KeyCodeEvent`; with key forwarding disabled `crates/nestland/tests/typing.rs` `text_typed_into_the_app_reaches_the_nested_client` fails | not submitted |
| Opaque surfaces: `SurfaceOptions { opaque }` and `Surface::opaque` | gpui-ce 0.3.0, gpui_ce_render 0.3.0, gpui_ce_wgpu 0.3.0 | gpui-ce `src/scene.rs` (`PaintSurface::opaque`), `src/window.rs` (`paint_surface_with`), `src/elements/surface.rs` (`SurfaceOptions`, `Surface::opaque`); gpui_ce_render `src/shaders/filters.rs`, `src/shaders/interface.rs` (uniform `opaque` in place of a padding word); gpui_ce_wgpu `src/wgpu_renderer/surfaces.rs`, `surfaces/macos.rs` | the surface shader used the texture's fourth channel as alpha; for `XRGB8888` that byte is padding with an undefined value (Hyprland's frames blended to the wrong colour), so the app had to paint an opaque backdrop behind the surface | `crates/nestland/tests/frames.rs`: with `opaque: false` the nest shows (102, 185, 147) instead of its background (60, 154, 86) | not submitted |
| Acquire imported textures from the foreign queue family on first use | wgpu-hal 29.0.4 | `src/vulkan/mod.rs` (`Texture::foreign_acquire`), `src/vulkan/device.rs` (`Device::texture_from_raw_foreign`, `DeviceShared::foreign_queue_family`), `src/vulkan/command.rs` (`transition_textures`), `src/vulkan/adapter.rs` (enable `VK_EXT_queue_family_foreign`), `src/vulkan/swapchain/native.rs` | wgpu-core inserts a texture created from HAL in the `UNINITIALIZED` state, so its first barrier starts from `UNDEFINED` with no queue family transfer; the driver may then discard the contents and the compression state of an imported dma-buf, which corrupted each Y-tiled CCS buffer's first use. The first barrier of a texture made with `texture_from_raw_foreign` instead acquires it from `VK_QUEUE_FAMILY_FOREIGN_EXT` (`VK_QUEUE_FAMILY_EXTERNAL` without the extension) starting from the layout the caller names, as wlroots does for client dma-bufs. wgpu-core already marks such a texture initialised, so it needs no change | `crates/nestland/tests/first_frames.rs` `ccs_first_frames_*`: without the patch three black frames (the first use of each of Hyprland's three CCS buffers) precede the nest's colour instead of Hyprland's own one | not submitted |
| Clip surfaces to rounded corners | gpui-ce 0.3.0, gpui_ce_render 0.3.0, gpui_ce_wgpu 0.3.0 | gpui-ce `src/scene.rs` (`PaintSurface::corner_radii`), `src/window.rs`, `src/elements/surface.rs` (`SurfaceOptions::corner_radii`, the element's style radii); gpui_ce_render `src/shaders/filters.rs` (antialiased rounded-rectangle coverage), `src/shaders/interface.rs` (uniform `corner_radii` in place of four padding words); gpui_ce_wgpu `src/wgpu_renderer/surfaces.rs`, `surfaces/macos.rs` | surfaces ignored corner radii (`surface.rs` said "Corner radii are not applied yet"), so a rounded container could not clip a video or nested frame | `crates/nestland/tests/frames.rs` `the_nest_has_rounded_corners`: without the patch the corner pixel shows the nest's colour instead of the chrome | not submitted |
| `CursorStyle::None` hides the pointer on Wayland | gpui-ce 0.3.0, gpui_ce_linux 0.3.0 | gpui-ce `src/platform.rs` (new variant); gpui_ce_linux `src/linux/wayland/client.rs` (`wl_pointer.set_cursor` with no surface on enter, on a style change and after a typing hide), `src/linux/wayland.rs`, `src/linux/platform.rs` (the other back ends show the default cursor) | an element that draws its own cursor, such as the nested compositor's, had no way to hide GPUI's pointer over it, so two cursors showed | `crates/nestland/tests/cursor.rs` `over_the_nest_the_apps_own_pointer_is_hidden`: the outer compositor receives the app's arrow (a cursor buffer) instead of a hidden cursor | not submitted |
