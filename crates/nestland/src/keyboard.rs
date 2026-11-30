use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Logo,
}

impl Modifier {
    pub const ALL: [Modifier; 4] = [Modifier::Ctrl, Modifier::Alt, Modifier::Shift, Modifier::Logo];

    const fn bit(self) -> u8 {
        match self {
            Modifier::Ctrl => 1,
            Modifier::Alt => 1 << 1,
            Modifier::Shift => 1 << 2,
            Modifier::Logo => 1 << 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ModifierSet {
    bits: u8,
}

impl ModifierSet {
    pub const NONE: ModifierSet = ModifierSet { bits: 0 };

    #[must_use]
    pub const fn with(self, modifier: Modifier) -> ModifierSet {
        ModifierSet {
            bits: self.bits | modifier.bit(),
        }
    }

    #[must_use]
    pub const fn without(self, modifier: Modifier) -> ModifierSet {
        ModifierSet {
            bits: self.bits & !modifier.bit(),
        }
    }

    #[must_use]
    pub const fn has(self, modifier: Modifier) -> bool {
        self.bits & modifier.bit() != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.bits == 0
    }
}

impl FromIterator<Modifier> for ModifierSet {
    fn from_iter<I: IntoIterator<Item = Modifier>>(modifiers: I) -> ModifierSet {
        modifiers.into_iter().fold(ModifierSet::NONE, ModifierSet::with)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Held {
    pub modifiers: ModifierSet,
    pub caps_lock: bool,
    pub num_lock: bool,
}

impl Held {
    #[must_use]
    pub fn without(self, modifier: Modifier) -> Held {
        Held {
            modifiers: self.modifiers.without(modifier),
            ..self
        }
    }
}

#[must_use]
pub fn modifier_of(code: u32) -> Option<Modifier> {
    match code {
        29 | 97 => Some(Modifier::Ctrl),
        56 => Some(Modifier::Alt),
        42 | 54 => Some(Modifier::Shift),
        125 | 126 => Some(Modifier::Logo),
        _ => None,
    }
}

const NAMED_KEYS: [(&str, u32); 22] = [
    ("escape", 1),
    ("esc", 1),
    ("tab", 15),
    ("return", 28),
    ("enter", 28),
    ("space", 57),
    ("backspace", 14),
    ("delete", 111),
    ("insert", 110),
    ("home", 102),
    ("end", 107),
    ("pageup", 104),
    ("pagedown", 109),
    ("up", 103),
    ("down", 108),
    ("left", 105),
    ("right", 106),
    ("pause", 119),
    ("scrolllock", 70),
    ("print", 99),
    ("menu", 139),
    ("grave", 41),
];

const LETTER_ROWS: [(&str, u32); 3] = [("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];
const FUNCTION_KEYS: [u32; 12] = [59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 87, 88];

#[must_use]
pub fn key_code(name: &str) -> Option<u32> {
    let name: String = name.to_ascii_lowercase();
    if let Some((_, code)) = NAMED_KEYS.iter().find(|(key, _): &&(&str, u32)| *key == name) {
        return Some(*code);
    }
    let mut chars: std::str::Chars<'_> = name.chars();
    match (chars.next(), chars.next()) {
        (Some(letter), None) if letter.is_ascii_lowercase() => {
            LETTER_ROWS.iter().find_map(|(row, first): &(&str, u32)| {
                row.find(letter)
                    .and_then(|index: usize| u32::try_from(index).ok())
                    .map(|index: u32| first + index)
            })
        }
        (Some('0'), None) => Some(11),
        (Some(digit @ '1'..='9'), None) => digit.to_digit(10).map(|value: u32| value + 1),
        (Some('f'), Some(_)) => name[1..]
            .parse::<usize>()
            .ok()
            .and_then(|number: usize| FUNCTION_KEYS.get(number.checked_sub(1)?).copied()),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: ModifierSet,
    pub key: u32,
}

impl Chord {
    pub const DEFAULT: &str = "ctrl+alt+g";

    pub fn parse(text: &str) -> Result<Chord, ChordError> {
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (key, names) = parts
            .split_last()
            .ok_or_else(|| ChordError::UnknownKey(text.to_owned()))?;
        let mut modifiers: ModifierSet = ModifierSet::NONE;
        for name in names {
            let modifier: Modifier = match name.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Modifier::Ctrl,
                "alt" => Modifier::Alt,
                "shift" => Modifier::Shift,
                "super" | "logo" | "mod4" => Modifier::Logo,
                other => return Err(ChordError::UnknownModifier(other.to_owned())),
            };
            modifiers = modifiers.with(modifier);
        }
        let key: u32 = key_code(key).ok_or_else(|| ChordError::UnknownKey((*key).to_owned()))?;
        if modifiers.without(Modifier::Shift).is_empty() {
            return Err(ChordError::NeedsModifier);
        }
        Ok(Chord { modifiers, key })
    }

    #[must_use]
    pub fn matches(self, code: u32, held: Held) -> bool {
        code == self.key && held.modifiers == self.modifiers
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordError {
    UnknownModifier(String),
    UnknownKey(String),
    NeedsModifier,
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChordError::UnknownModifier(name) => write!(f, "unknown modifier {name:?} (ctrl, alt, shift, super)"),
            ChordError::UnknownKey(name) => write!(f, "unknown key {name:?}"),
            ChordError::NeedsModifier => f.write_str("the escape chord needs ctrl, alt or super"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyOut {
    pub code: u32,
    pub pressed: bool,
    pub held: Held,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Forward(KeyOut),
    ReturnFocus,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Forwarder {
    pressed: Vec<u32>,
}

impl Forwarder {
    #[must_use]
    pub fn pressed(&self) -> &[u32] {
        &self.pressed
    }

    pub fn key(&mut self, chord: Chord, code: u32, pressed: bool, held: Held) -> Vec<Out> {
        match (pressed, self.pressed.contains(&code)) {
            (true, _) if chord.matches(code, held) => {
                let mut out: Vec<Out> = self.release_all(held);
                out.push(Out::ReturnFocus);
                out
            }
            (true, true) | (false, false) => Vec::new(),
            (true, false) => {
                self.pressed.push(code);
                vec![Out::Forward(KeyOut { code, pressed, held })]
            }
            (false, true) => {
                self.pressed.retain(|key: &u32| *key != code);
                vec![Out::Forward(KeyOut { code, pressed, held })]
            }
        }
    }

    pub fn release_all(&mut self, held: Held) -> Vec<Out> {
        let mut held: Held = held;
        let mut out: Vec<Out> = Vec::with_capacity(self.pressed.len());
        while let Some(code) = self.pressed.pop() {
            out.push(Out::Forward(KeyOut {
                code,
                pressed: false,
                held,
            }));
            if let Some(modifier) = modifier_of(code)
                && !self
                    .pressed
                    .iter()
                    .any(|other: &u32| modifier_of(*other) == Some(modifier))
            {
                held = held.without(modifier);
            }
        }
        out
    }
}
