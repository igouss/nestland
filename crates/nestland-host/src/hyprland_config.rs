use std::fmt::Write as _;

const TEMPLATE: &str = include_str!("../hyprland.lua.in");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Rgb {
        Rgb { red, green, blue }
    }

    #[must_use]
    pub fn hex(self) -> String {
        format!("{:02x}{:02x}{:02x}", self.red, self.green, self.blue)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale(f64);

impl Scale {
    pub const ONE: Scale = Scale(1.0);
    const MAX: f64 = 10.0;

    #[must_use]
    pub fn new(value: f64) -> Option<Scale> {
        (value.is_finite() && value > 0.0 && value <= Scale::MAX).then_some(Scale(value))
    }

    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct XkbNames {
    pub rules: String,
    pub model: String,
    pub layout: String,
    pub variant: String,
    pub options: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepeatInfo {
    pub rate_per_second: u16,
    pub delay_ms: u16,
}

impl Default for RepeatInfo {
    fn default() -> RepeatInfo {
        RepeatInfo {
            rate_per_second: 25,
            delay_ms: 600,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct KeyboardConfig {
    pub names: XkbNames,
    pub repeat: RepeatInfo,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HyprlandConfig {
    pub scale: Scale,
    pub background: Rgb,
    pub keyboard: KeyboardConfig,
}

impl HyprlandConfig {
    #[must_use]
    pub fn render(&self) -> String {
        let names: &XkbNames = &self.keyboard.names;
        TEMPLATE
            .replace("@SCALE@", &self.scale.get().to_string())
            .replace("@BACKGROUND@", &self.background.hex())
            .replace("@KB_RULES@", &lua_string(&names.rules))
            .replace("@KB_MODEL@", &lua_string(&names.model))
            .replace("@KB_LAYOUT@", &lua_string(&names.layout))
            .replace("@KB_VARIANT@", &lua_string(&names.variant))
            .replace("@KB_OPTIONS@", &lua_string(&names.options))
            .replace("@REPEAT_RATE@", &self.keyboard.repeat.rate_per_second.to_string())
            .replace("@REPEAT_DELAY@", &self.keyboard.repeat.delay_ms.to_string())
    }
}

#[must_use]
pub fn lua_string(text: &str) -> String {
    let mut quoted: String = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for byte in text.bytes() {
        match byte {
            b'"' => quoted.push_str("\\\""),
            b'\\' => quoted.push_str("\\\\"),
            0x20..=0x7e => quoted.push(char::from(byte)),
            0..=0x1f | 0x7f..=0xff => {
                let _ = write!(quoted, "\\{byte:03}");
            }
        }
    }
    quoted.push('"');
    quoted
}
