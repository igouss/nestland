use gpui::{
    Context, KeyCodeEvent, KeyDownEvent, MouseButton, NavigationDirection, Pixels, Point, ScrollDelta,
    ScrollWheelEvent, Window,
};
use nestland_host::input::{Input, Key, ModifierKey, Modifiers, Pressed, Scroll, ScrollSource};

use super::{CursorShape, Nest};
use crate::bridge::ToHost;
use crate::geometry::{self, DeviceSize};
use crate::keyboard::{Held, KeyOut, Modifier, Out};
use crate::pointer::{self, Button, ScrollOut};

fn held(event: &KeyCodeEvent) -> Held {
    Held {
        modifiers: [
            (event.modifiers.control, Modifier::Ctrl),
            (event.modifiers.alt, Modifier::Alt),
            (event.modifiers.shift, Modifier::Shift),
            (event.modifiers.platform, Modifier::Logo),
        ]
        .into_iter()
        .filter_map(|(on, modifier): (bool, Modifier)| on.then_some(modifier))
        .collect(),
        caps_lock: event.capslock.on,
        num_lock: event.num_lock,
    }
}

fn modifiers(held: Held) -> Modifiers {
    [
        (held.modifiers.has(Modifier::Ctrl), ModifierKey::Ctrl),
        (held.modifiers.has(Modifier::Alt), ModifierKey::Alt),
        (held.modifiers.has(Modifier::Shift), ModifierKey::Shift),
        (held.modifiers.has(Modifier::Logo), ModifierKey::Logo),
        (held.caps_lock, ModifierKey::CapsLock),
        (held.num_lock, ModifierKey::NumLock),
    ]
    .iter()
    .filter(|(on, _): &&(bool, ModifierKey)| *on)
    .fold(Modifiers::NONE, |all: Modifiers, (_, key): &(bool, ModifierKey)| {
        all.with(*key)
    })
}

fn key_input(out: KeyOut) -> Input {
    Input::Key(Key {
        evdev_code: out.code,
        pressed: if out.pressed { Pressed::Down } else { Pressed::Up },
        modifiers: modifiers(out.held),
    })
}

fn button(button: MouseButton) -> Button {
    match button {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        MouseButton::Navigate(NavigationDirection::Back) => Button::Back,
        MouseButton::Navigate(NavigationDirection::Forward) => Button::Forward,
    }
}

impl Nest {
    pub(super) fn focus_gained(&mut self) {
        self.send(ToHost::Input(Input::FocusGained));
    }

    pub(super) fn focus_lost(&mut self) {
        let outs: Vec<Out> = self.forwarder.release_all(Held::default());
        self.forward(outs, None);
        self.send(ToHost::Input(Input::FocusLost));
    }

    fn forward(&mut self, outs: Vec<Out>, mut window: Option<(&mut Window, &mut Context<Nest>)>) {
        for out in outs {
            match out {
                Out::Forward(key) => self.send(ToHost::Input(key_input(key))),
                Out::ReturnFocus => {
                    eprintln!("nestland: the escape chord returned the keyboard to the app");
                    if let Some((window, cx)) = window.as_mut() {
                        window.focus(&self.entry_focus, cx);
                    }
                }
            }
        }
    }

    pub(super) fn key_code(&mut self, event: &KeyCodeEvent, window: &mut Window, cx: &mut Context<Nest>) {
        let outs: Vec<Out> = self.forwarder.key(self.chord, event.code, event.pressed, held(event));
        self.forward(outs, Some((window, cx)));
    }

    pub(super) fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<Nest>) {
        if matches!(self.cursor, CursorShape::Drawn(_)) {
            cx.notify();
        }
        let Some(area) = self.area.get() else {
            return;
        };
        let Some((width, height)) = self.shown_size() else {
            return;
        };
        let local: Point<Pixels> = position - area.bounds.origin;
        let scale: f32 = area.scale;
        let shown: DeviceSize = DeviceSize { width, height };
        #[allow(clippy::cast_precision_loss)]
        let element: (f32, f32) = (width as f32 / scale, height as f32 / scale);
        match geometry::to_output((f32::from(local.x), f32::from(local.y)), element, shown) {
            Some((x, y)) => {
                self.pointer = Some((x, y));
                self.send(ToHost::Input(Input::PointerMotion { x, y }));
            }
            None => self.pointer_left(),
        }
    }

    pub(super) fn pointer_left(&mut self) {
        if self.pointer.take().is_some() {
            self.send(ToHost::Input(Input::PointerLeft));
        }
    }

    pub(super) fn pointer_button(&mut self, mouse_button: MouseButton, down: bool) {
        if self.pointer.is_none() {
            return;
        }
        self.send(ToHost::Input(Input::PointerButton {
            evdev_code: pointer::evdev_button(button(mouse_button)),
            pressed: if down { Pressed::Down } else { Pressed::Up },
        }));
    }

    pub(super) fn scrolled(&mut self, event: &ScrollWheelEvent, scale: f32) {
        if self.pointer.is_none() {
            return;
        }
        let (out, source): (ScrollOut, ScrollSource) = match event.delta {
            ScrollDelta::Lines(lines) => (pointer::from_lines(lines.x, lines.y), ScrollSource::Wheel),
            ScrollDelta::Pixels(pixels) => (
                pointer::from_pixels(f32::from(pixels.x), f32::from(pixels.y), scale),
                ScrollSource::Finger,
            ),
        };
        self.send(ToHost::Input(Input::PointerScroll(Scroll {
            horizontal: out.horizontal,
            vertical: out.vertical,
            source,
            v120: out.v120,
        })));
    }

    pub(super) fn entry_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Nest>) {
        let modified: bool = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        match event.keystroke.key.as_str() {
            "enter" => {
                let command: String = std::mem::take(&mut self.entry);
                if !command.trim().is_empty() {
                    self.send(ToHost::Launch(command));
                }
            }
            "backspace" => {
                self.entry.pop();
            }
            "escape" => window.focus(&self.surface_focus, cx),
            _ if modified => {}
            _ => {
                if let Some(text) = event.keystroke.key_char.as_deref() {
                    self.entry.push_str(text);
                }
            }
        }
        cx.notify();
    }
}
