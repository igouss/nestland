use nestland::keyboard::{self, Chord, ChordError, Forwarder, Held, KeyOut, Modifier, ModifierSet, Out};

const CTRL: u32 = 29;
const ALT: u32 = 56;
const SHIFT: u32 = 42;
const RIGHT_SHIFT: u32 = 54;
const G: u32 = 34;
const A: u32 = 30;

fn chord() -> Chord {
    Chord::parse(Chord::DEFAULT).expect("default chord")
}

fn only(modifiers: &[Modifier]) -> Held {
    Held {
        modifiers: modifiers.iter().copied().collect(),
        ..Held::default()
    }
}

fn ctrl_alt() -> Held {
    only(&[Modifier::Ctrl, Modifier::Alt])
}

fn forward(code: u32, pressed: bool, held: Held) -> Out {
    Out::Forward(KeyOut { code, pressed, held })
}

#[test]
fn the_default_chord_is_ctrl_alt_g() {
    assert_eq!(
        chord(),
        Chord {
            modifiers: ctrl_alt().modifiers,
            key: G
        }
    );
}

#[test]
fn a_chord_accepts_super_and_named_keys() {
    assert_eq!(
        Chord::parse("Super+Escape"),
        Ok(Chord {
            modifiers: ModifierSet::NONE.with(Modifier::Logo),
            key: 1
        })
    );
}

#[test]
fn a_chord_without_ctrl_alt_or_super_is_refused() {
    assert_eq!(Chord::parse("shift+g"), Err(ChordError::NeedsModifier));
}

#[test]
fn a_chord_with_an_unknown_modifier_is_refused() {
    assert_eq!(
        Chord::parse("hyper+g"),
        Err(ChordError::UnknownModifier("hyper".into()))
    );
}

#[test]
fn a_chord_with_an_unknown_key_is_refused() {
    assert_eq!(Chord::parse("ctrl+blah"), Err(ChordError::UnknownKey("blah".into())));
}

#[test]
fn an_empty_chord_names_no_key() {
    assert_eq!(Chord::parse(""), Err(ChordError::UnknownKey(String::new())));
}

#[test]
fn letters_map_to_their_evdev_codes() {
    assert_eq!(
        ["q", "a", "z", "m"].map(keyboard::key_code),
        [Some(16), Some(30), Some(44), Some(50)]
    );
}

#[test]
fn digits_map_to_their_evdev_codes() {
    assert_eq!(["1", "9", "0"].map(keyboard::key_code), [Some(2), Some(10), Some(11)]);
}

#[test]
fn function_keys_map_to_their_evdev_codes() {
    assert_eq!(
        ["f1", "f10", "f11", "f12"].map(keyboard::key_code),
        [Some(59), Some(68), Some(87), Some(88)]
    );
}

#[test]
fn out_of_range_function_keys_have_no_code() {
    assert_eq!(["f0", "f13", "fx"].map(keyboard::key_code), [None, None, None]);
}

#[test]
fn key_names_ignore_case() {
    assert_eq!(keyboard::key_code("PageDown"), Some(109));
}

#[test]
fn modifier_keys_map_to_their_modifier() {
    assert_eq!(
        [29, 97, 56, 42, 54, 125, 126, 100].map(keyboard::modifier_of),
        [
            Some(Modifier::Ctrl),
            Some(Modifier::Ctrl),
            Some(Modifier::Alt),
            Some(Modifier::Shift),
            Some(Modifier::Shift),
            Some(Modifier::Logo),
            Some(Modifier::Logo),
            None
        ]
    );
}

#[test]
fn the_chord_matches_only_with_exactly_its_modifiers() {
    let extra: Held = only(&[Modifier::Ctrl, Modifier::Alt, Modifier::Shift]);
    assert_eq!(
        [
            chord().matches(G, ctrl_alt()),
            chord().matches(G, extra),
            chord().matches(A, ctrl_alt())
        ],
        [true, false, false]
    );
}

#[test]
fn locks_do_not_stop_the_chord() {
    let locked: Held = Held {
        caps_lock: true,
        num_lock: true,
        ..ctrl_alt()
    };
    assert!(chord().matches(G, locked));
}

#[test]
fn a_press_is_forwarded() {
    let mut forwarder: Forwarder = Forwarder::default();
    assert_eq!(
        forwarder.key(chord(), A, true, Held::default()),
        vec![forward(A, true, Held::default())]
    );
}

#[test]
fn a_release_of_a_forwarded_press_is_forwarded() {
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), A, true, Held::default());
    assert_eq!(
        forwarder.key(chord(), A, false, Held::default()),
        vec![forward(A, false, Held::default())]
    );
}

#[test]
fn a_release_without_its_press_is_dropped() {
    let mut forwarder: Forwarder = Forwarder::default();
    assert_eq!(forwarder.key(chord(), A, false, Held::default()), Vec::new());
}

#[test]
fn a_repeated_press_is_dropped() {
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), A, true, Held::default());
    assert_eq!(forwarder.key(chord(), A, true, Held::default()), Vec::new());
}

#[test]
fn the_chord_releases_the_held_modifiers_and_returns_focus() {
    let ctrl: Held = only(&[Modifier::Ctrl]);
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), CTRL, true, Held::default());
    forwarder.key(chord(), ALT, true, ctrl);
    assert_eq!(
        forwarder.key(chord(), G, true, ctrl_alt()),
        vec![
            forward(ALT, false, ctrl_alt()),
            forward(CTRL, false, ctrl),
            Out::ReturnFocus
        ]
    );
}

#[test]
fn after_the_chord_nothing_is_pressed() {
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), CTRL, true, Held::default());
    forwarder.key(chord(), G, true, ctrl_alt());
    assert_eq!(forwarder.pressed(), &[] as &[u32]);
}

#[test]
fn releasing_nothing_sends_nothing() {
    let mut forwarder: Forwarder = Forwarder::default();
    assert_eq!(forwarder.release_all(Held::default()), Vec::new());
}

#[test]
fn releasing_one_key_sends_its_release() {
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), A, true, Held::default());
    assert_eq!(
        forwarder.release_all(Held::default()),
        vec![forward(A, false, Held::default())]
    );
}

#[test]
fn a_modifier_stays_held_while_its_twin_is_still_pressed() {
    let shift: Held = only(&[Modifier::Shift]);
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), SHIFT, true, Held::default());
    forwarder.key(chord(), RIGHT_SHIFT, true, shift);
    assert_eq!(
        forwarder.release_all(shift),
        vec![forward(RIGHT_SHIFT, false, shift), forward(SHIFT, false, shift)]
    );
}

#[test]
fn held_without_drops_only_that_modifier() {
    assert_eq!(ctrl_alt().without(Modifier::Ctrl), only(&[Modifier::Alt]));
}

#[test]
fn a_modifier_set_reports_each_modifier() {
    let all: ModifierSet = Modifier::ALL.into_iter().collect();
    assert_eq!(Modifier::ALL.map(|modifier: Modifier| all.has(modifier)), [true; 4]);
}

#[test]
fn an_empty_modifier_set_has_no_modifier() {
    assert_eq!(
        Modifier::ALL.map(|modifier: Modifier| ModifierSet::NONE.has(modifier)),
        [false; 4]
    );
}

#[test]
fn removing_every_modifier_empties_the_set() {
    let all: ModifierSet = Modifier::ALL.into_iter().collect();
    assert!(Modifier::ALL.into_iter().fold(all, ModifierSet::without).is_empty());
}

#[test]
fn a_set_with_one_modifier_is_not_empty() {
    assert!(!ModifierSet::NONE.with(Modifier::Shift).is_empty());
}

#[test]
fn adding_a_modifier_twice_keeps_it() {
    assert!(
        ModifierSet::NONE
            .with(Modifier::Alt)
            .with(Modifier::Alt)
            .has(Modifier::Alt)
    );
}

#[test]
fn a_pressed_key_is_remembered() {
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), A, true, Held::default());
    assert_eq!(forwarder.pressed(), &[A]);
}

#[test]
fn a_released_key_is_forgotten() {
    let mut forwarder: Forwarder = Forwarder::default();
    forwarder.key(chord(), A, true, Held::default());
    forwarder.key(chord(), G, true, Held::default());
    forwarder.key(chord(), A, false, Held::default());
    assert_eq!(forwarder.pressed(), &[G]);
}

#[test]
fn chord_errors_say_what_was_wrong() {
    assert_eq!(
        [
            ChordError::UnknownModifier("hyper".into()),
            ChordError::UnknownKey("blah".into()),
            ChordError::NeedsModifier,
        ]
        .map(|error: ChordError| error.to_string()),
        [
            "unknown modifier \"hyper\" (ctrl, alt, shift, super)".to_owned(),
            "unknown key \"blah\"".to_owned(),
            "the escape chord needs ctrl, alt or super".to_owned(),
        ]
    );
}
