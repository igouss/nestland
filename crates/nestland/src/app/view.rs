use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, Context, Corners, CursorStyle, DevicePixels, DispatchPhase, Div, Edges, Entity,
    FocusHandle, InteractiveElement as _, IntoElement, KeyCodeEvent, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseExitEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Render, ScrollWheelEvent, Size, Stateful,
    Styled as _, SurfaceOptions, SurfaceSource, Window, canvas, div, point, px, rgb, size,
};
use gpui_wgpu::wgpu;
use nestland_host::buffers::BufferId;

use super::{Area, CHROME, CursorShape, Imported, Nest, TOOLBAR_HEIGHT};
use crate::presentation::Screen;

const TEXT: u32 = 0xd8_d0_e8;
const ENTRY: u32 = 0x1a_13_26;
const ENTRY_FOCUSED: u32 = 0x3a_2c_55;
const OPAQUE: bool = true;
pub const NEST_CORNER_RADIUS: f32 = 8.0;
const BUTTONS: [MouseButton; 3] = [MouseButton::Left, MouseButton::Right, MouseButton::Middle];

type Shown = Option<(Arc<wgpu::Texture>, (u32, u32))>;
type Overlay = Option<(Arc<wgpu::Texture>, (u32, u32), (f64, f64))>;

fn device_size(width: u32, height: u32) -> Size<DevicePixels> {
    size(
        DevicePixels(i32::try_from(width).unwrap_or(i32::MAX)),
        DevicePixels(i32::try_from(height).unwrap_or(i32::MAX)),
    )
}

fn paint_cursor(bounds: Bounds<Pixels>, overlay: Overlay, window: &mut Window) {
    let Some((texture, (width, height), (x, y))) = overlay else {
        return;
    };
    let scale: f32 = window.scale_factor();
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    let target: Bounds<Pixels> = Bounds {
        origin: point(
            bounds.origin.x + px(x as f32 / scale),
            bounds.origin.y + px(y as f32 / scale),
        ),
        size: size(px(width as f32 / scale), px(height as f32 / scale)),
    };
    window.paint_surface_with(
        target,
        SurfaceSource::Texture {
            texture,
            size: device_size(width, height),
        },
        SurfaceOptions::default(),
    );
}

fn paint_nest(bounds: Bounds<Pixels>, shown: Shown, overlay: Overlay, window: &mut Window) {
    let Some((texture, (width, height))) = shown else {
        return;
    };
    let scale: f32 = window.scale_factor();
    #[allow(clippy::cast_precision_loss)]
    let logical: Size<Pixels> = size(px(width as f32 / scale), px(height as f32 / scale));
    let target: Bounds<Pixels> = Bounds {
        origin: point(bounds.origin.x, bounds.origin.y),
        size: logical,
    };
    window.with_content_mask(
        Some(ContentMask {
            bounds,
            fade_out: Edges::default(),
        }),
        |window: &mut Window| {
            window.paint_surface_with(
                target,
                SurfaceSource::Texture {
                    texture,
                    size: device_size(width, height),
                },
                SurfaceOptions {
                    opaque: OPAQUE,
                    corner_radii: Corners::all(px(NEST_CORNER_RADIUS)),
                },
            );
            paint_cursor(bounds, overlay, window);
        },
    );
}

impl Nest {
    fn overlay(&self) -> Overlay {
        match (&self.cursor, self.pointer) {
            (CursorShape::Drawn(cursor), Some((x, y))) => Some((
                cursor.texture.clone(),
                cursor.size,
                (x - f64::from(cursor.hotspot.0), y - f64::from(cursor.hotspot.1)),
            )),
            (CursorShape::Drawn(_) | CursorShape::Platform | CursorShape::Hidden, _) => None,
        }
    }

    fn cursor_style(&self) -> CursorStyle {
        match self.cursor {
            CursorShape::Platform => CursorStyle::Arrow,
            CursorShape::Hidden | CursorShape::Drawn(_) => CursorStyle::None,
        }
    }

    fn schedule_painted(&mut self, window: &mut Window, cx: &mut Context<Nest>) {
        let Screen::Pending { next, .. } = self.screen else {
            return;
        };
        if self.painting == Some(next) || !self.imported.contains_key(&next) {
            return;
        }
        self.painting = Some(next);
        let entity: Entity<Nest> = cx.entity();
        window.on_next_frame(move |_window: &mut Window, cx: &mut App| {
            entity.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| nest.painted(next, cx));
        });
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Nest>) -> Div {
        let entry_focused: bool = self.entry_focus.is_focused(window);
        let entity: Entity<Nest> = cx.entity();
        let caret: &str = if entry_focused { "|" } else { "" };
        div()
            .h(px(TOOLBAR_HEIGHT))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(12.0))
            .child(format!("nestland | {}", self.status_line()))
            .child(
                div()
                    .id("launch")
                    .track_focus(&self.entry_focus)
                    .flex_1()
                    .h(px(24.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .bg(rgb(if entry_focused { ENTRY_FOCUSED } else { ENTRY }))
                    .child(if self.entry.is_empty() && !entry_focused {
                        "launch: type a command, Enter runs it in the nest".to_owned()
                    } else {
                        format!("{}{caret}", self.entry)
                    })
                    .on_key_down(move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
                        entity.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| {
                            nest.entry_key(event, window, cx);
                        });
                    })
                    .on_mouse_down(MouseButton::Left, {
                        let focus = self.entry_focus.clone();
                        move |_: &MouseDownEvent, window: &mut Window, cx: &mut App| window.focus(&focus, cx)
                    }),
            )
    }
}

impl Render for Nest {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Nest>) -> impl IntoElement {
        self.schedule_painted(window, cx);
        let shown: Shown = self
            .shown()
            .map(|(_, imported): (BufferId, &Imported)| (imported.texture.clone(), imported.size));
        let overlay: Overlay = self.overlay();
        let cursor_style: CursorStyle = self.cursor_style();
        let area: Rc<Cell<Option<Area>>> = self.area.clone();
        let entity: Entity<Nest> = cx.entity();
        let keys: Entity<Nest> = cx.entity();
        let exits: Entity<Nest> = cx.entity();
        let focus: FocusHandle = self.surface_focus.clone();
        let mut nest: Stateful<Div> = div()
            .id("nest")
            .flex_1()
            .relative()
            .cursor(cursor_style)
            .on_mouse_move(
                cx.listener(|nest: &mut Nest, event: &MouseMoveEvent, _window: &mut Window, cx| {
                    nest.pointer_moved(event.position, cx);
                }),
            )
            .on_scroll_wheel(
                cx.listener(|nest: &mut Nest, event: &ScrollWheelEvent, window: &mut Window, _cx| {
                    nest.scrolled(event, window.scale_factor());
                }),
            );
        for mouse_button in BUTTONS {
            nest = nest
                .on_mouse_down(
                    mouse_button,
                    cx.listener(
                        move |nest: &mut Nest, event: &MouseDownEvent, window: &mut Window, cx| {
                            window.focus(&nest.surface_focus, cx);
                            nest.pointer_moved(event.position, cx);
                            nest.pointer_button(mouse_button, true);
                        },
                    ),
                )
                .on_mouse_up(
                    mouse_button,
                    cx.listener(move |nest: &mut Nest, _: &MouseUpEvent, _window: &mut Window, _cx| {
                        nest.pointer_button(mouse_button, false);
                    }),
                );
        }
        let toolbar: Div = self.toolbar(window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(CHROME))
            .text_color(rgb(TEXT))
            .child(toolbar)
            .child(
                nest.child(
                    canvas(
                        move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                            window.set_focus_handle(&focus, cx);
                            let observed: Area = Area {
                                bounds,
                                scale: window.scale_factor(),
                            };
                            if area.get() != Some(observed) {
                                area.set(Some(observed));
                                cx.defer(move |cx: &mut App| {
                                    entity.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| {
                                        nest.area_changed(observed, cx);
                                    });
                                });
                            }
                        },
                        move |bounds: Bounds<Pixels>, (): (), window: &mut Window, _cx: &mut App| {
                            window.on_key_event(
                                move |event: &KeyCodeEvent, phase: DispatchPhase, window: &mut Window, cx: &mut App| {
                                    if phase == DispatchPhase::Bubble {
                                        keys.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| {
                                            nest.key_code(event, window, cx);
                                        });
                                    }
                                },
                            );
                            window.on_mouse_event(
                                move |_: &MouseExitEvent, _phase: DispatchPhase, _window: &mut Window, cx: &mut App| {
                                    exits.update(cx, |nest: &mut Nest, _cx: &mut Context<Nest>| nest.pointer_left());
                                },
                            );
                            paint_nest(bounds, shown, overlay, window);
                        },
                    )
                    .size_full(),
                ),
            )
    }
}
