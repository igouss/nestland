use nestland_host::input::{Input, Key, ModifierKey, Modifiers, Pressed};

const LETTERS: [u32; 26] = [
    30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44,
];
const DIGITS: [u32; 10] = [11, 2, 3, 4, 5, 6, 7, 8, 9, 10];
pub const KEY_LEFTCTRL: u32 = 29;
pub const KEY_LEFTALT: u32 = 56;
pub const KEY_G: u32 = 34;

fn code(c: char) -> u32 {
    match c {
        'a'..='z' => LETTERS[usize::from(c as u8 - b'a')],
        '0'..='9' => DIGITS[usize::from(c as u8 - b'0')],
        '\n' => 28,
        ' ' => 57,
        '-' => 12,
        '.' => 52,
        '/' => 53,
        other => panic!("no key for {other:?}"),
    }
}

pub fn key(evdev_code: u32, pressed: Pressed, modifiers: Modifiers) -> Input {
    Input::Key(Key {
        evdev_code,
        pressed,
        modifiers,
    })
}

pub fn typed(text: &str) -> Vec<Input> {
    text.chars()
        .flat_map(|c: char| {
            [
                key(code(c), Pressed::Down, Modifiers::NONE),
                key(code(c), Pressed::Up, Modifiers::NONE),
            ]
        })
        .collect()
}

pub fn ctrl_alt_g() -> Vec<Input> {
    let ctrl: Modifiers = Modifiers::NONE.with(ModifierKey::Ctrl);
    let both: Modifiers = ctrl.with(ModifierKey::Alt);
    vec![
        key(KEY_LEFTCTRL, Pressed::Down, Modifiers::NONE),
        key(KEY_LEFTALT, Pressed::Down, ctrl),
        key(KEY_G, Pressed::Down, both),
        key(KEY_G, Pressed::Up, both),
        key(KEY_LEFTALT, Pressed::Up, both),
        key(KEY_LEFTCTRL, Pressed::Up, ctrl),
    ]
}
