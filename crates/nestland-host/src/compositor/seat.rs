use smithay::backend::input::{Axis, AxisSource, ButtonState, KeyState};
use smithay::input::keyboard::{KeyboardHandle, Keycode, ModifiersState};
use smithay::input::pointer::{AxisFrame, ButtonEvent, MotionEvent, PointerHandle};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::SERIAL_COUNTER;
use smithay::wayland::shell::xdg::ToplevelSurface;

use super::Host;
use crate::input::{Input, Key, ModifierKey, Modifiers, Pressed, Scroll, ScrollSource};

impl Host {
    pub(crate) fn input(&mut self, input: Input) {
        match input {
            Input::Key(key) => self.key(key),
            Input::PointerMotion { x, y } => self.motion(x, y),
            Input::PointerButton { evdev_code, pressed } => self.button(evdev_code, pressed),
            Input::PointerScroll(scroll) => self.scroll(scroll),
            Input::PointerLeft => self.pointer_left(),
            Input::FocusGained => self.set_focus(true),
            Input::FocusLost => self.set_focus(false),
        }
    }

    fn key(&mut self, key: Key) {
        let keyboard: KeyboardHandle<Host> = self.keyboard.clone();
        let code: Keycode = Keycode::new(key.evdev_code + 8);
        let state: KeyState = match key.pressed {
            Pressed::Down => KeyState::Pressed,
            Pressed::Up => KeyState::Released,
        };
        let ((), key_changed) = keyboard.input_intercept::<(), _>(self, code, state, |_, _, _| ());
        let wanted: Modifiers = key.modifiers;
        let mut modifiers: ModifiersState = keyboard.modifier_state();
        modifiers.ctrl = wanted.contains(ModifierKey::Ctrl);
        modifiers.alt = wanted.contains(ModifierKey::Alt);
        modifiers.shift = wanted.contains(ModifierKey::Shift);
        modifiers.logo = wanted.contains(ModifierKey::Logo);
        modifiers.caps_lock = wanted.contains(ModifierKey::CapsLock);
        modifiers.num_lock = wanted.contains(ModifierKey::NumLock);
        let modifiers_changed: bool = keyboard.set_modifier_state(modifiers) != 0;
        let time: u32 = self.now_ms();
        keyboard.input_forward(
            self,
            code,
            state,
            SERIAL_COUNTER.next_serial(),
            time,
            key_changed || modifiers_changed,
        );
    }

    fn motion(&mut self, x: f64, y: f64) {
        let Some(surface) = self.toplevel.as_ref().map(|t: &ToplevelSurface| t.wl_surface().clone()) else {
            return;
        };
        let pointer: PointerHandle<Host> = self.pointer.clone();
        let time: u32 = self.now_ms();
        pointer.motion(
            self,
            Some((surface, (0.0, 0.0).into())),
            &MotionEvent {
                location: (x, y).into(),
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
    }

    fn pointer_left(&mut self) {
        let pointer: PointerHandle<Host> = self.pointer.clone();
        let time: u32 = self.now_ms();
        pointer.motion(
            self,
            None,
            &MotionEvent {
                location: (0.0, 0.0).into(),
                serial: SERIAL_COUNTER.next_serial(),
                time,
            },
        );
        pointer.frame(self);
    }

    fn button(&mut self, evdev_code: u32, pressed: Pressed) {
        let pointer: PointerHandle<Host> = self.pointer.clone();
        let time: u32 = self.now_ms();
        pointer.button(
            self,
            &ButtonEvent {
                serial: SERIAL_COUNTER.next_serial(),
                time,
                button: evdev_code,
                state: match pressed {
                    Pressed::Down => ButtonState::Pressed,
                    Pressed::Up => ButtonState::Released,
                },
            },
        );
        pointer.frame(self);
    }

    fn scroll(&mut self, scroll: Scroll) {
        let pointer: PointerHandle<Host> = self.pointer.clone();
        let source: AxisSource = match scroll.source {
            ScrollSource::Wheel => AxisSource::Wheel,
            ScrollSource::Finger => AxisSource::Finger,
            ScrollSource::Continuous => AxisSource::Continuous,
            ScrollSource::WheelTilt => AxisSource::WheelTilt,
        };
        let mut frame: AxisFrame = AxisFrame::new(self.now_ms())
            .source(source)
            .value(Axis::Horizontal, scroll.horizontal)
            .value(Axis::Vertical, scroll.vertical);
        if let Some((horizontal, vertical)) = scroll.v120 {
            frame = frame.v120(Axis::Horizontal, horizontal).v120(Axis::Vertical, vertical);
        }
        pointer.axis(self, frame);
        pointer.frame(self);
    }

    fn set_focus(&mut self, focused: bool) {
        self.focused = focused;
        let target: Option<WlSurface> = if focused {
            self.toplevel.as_ref().map(|t: &ToplevelSurface| t.wl_surface().clone())
        } else {
            None
        };
        let keyboard: KeyboardHandle<Host> = self.keyboard.clone();
        keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
    }
}
