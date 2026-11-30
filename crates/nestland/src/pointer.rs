#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[must_use]
pub fn evdev_button(button: Button) -> u32 {
    match button {
        Button::Left => 0x110,
        Button::Right => 0x111,
        Button::Middle => 0x112,
        Button::Back => 0x113,
        Button::Forward => 0x114,
    }
}

pub const LINES_PER_NOTCH: f32 = 3.0;
pub const VALUE_PER_NOTCH: f64 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollOut {
    pub horizontal: f64,
    pub vertical: f64,
    pub v120: Option<(i32, i32)>,
}

fn v120(notches: f64) -> i32 {
    #[allow(clippy::cast_possible_truncation)]
    let value: i32 = (notches * 120.0)
        .round()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
    value
}

#[must_use]
pub fn from_lines(x: f32, y: f32) -> ScrollOut {
    let notches = |lines: f32| -> f64 { -f64::from(lines) / f64::from(LINES_PER_NOTCH) };
    let (horizontal, vertical) = (notches(x), notches(y));
    ScrollOut {
        horizontal: horizontal * VALUE_PER_NOTCH,
        vertical: vertical * VALUE_PER_NOTCH,
        v120: Some((v120(horizontal), v120(vertical))),
    }
}

#[must_use]
pub fn from_pixels(x: f32, y: f32, scale: f32) -> ScrollOut {
    ScrollOut {
        horizontal: -f64::from(x) * f64::from(scale),
        vertical: -f64::from(y) * f64::from(scale),
        v120: None,
    }
}
