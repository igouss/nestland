#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModifierKey {
    Ctrl,
    Alt,
    Shift,
    Logo,
    CapsLock,
    NumLock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Modifiers {
    bits: u8,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { bits: 0 };

    const fn bit(key: ModifierKey) -> u8 {
        match key {
            ModifierKey::Ctrl => 1,
            ModifierKey::Alt => 1 << 1,
            ModifierKey::Shift => 1 << 2,
            ModifierKey::Logo => 1 << 3,
            ModifierKey::CapsLock => 1 << 4,
            ModifierKey::NumLock => 1 << 5,
        }
    }

    #[must_use]
    pub const fn with(self, key: ModifierKey) -> Modifiers {
        Modifiers {
            bits: self.bits | Modifiers::bit(key),
        }
    }

    #[must_use]
    pub const fn contains(self, key: ModifierKey) -> bool {
        self.bits & Modifiers::bit(key) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub evdev_code: u32,
    pub pressed: Pressed,
    pub modifiers: Modifiers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollSource {
    Wheel,
    Finger,
    Continuous,
    WheelTilt,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    pub horizontal: f64,
    pub vertical: f64,
    pub source: ScrollSource,
    pub v120: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Key(Key),
    PointerMotion { x: f64, y: f64 },
    PointerButton { evdev_code: u32, pressed: Pressed },
    PointerScroll(Scroll),
    PointerLeft,
    FocusGained,
    FocusLost,
}
