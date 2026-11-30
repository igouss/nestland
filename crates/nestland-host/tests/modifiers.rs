use nestland_host::input::{ModifierKey, Modifiers, Pressed, modifier_transitions};

const SHIFT: Modifiers = Modifiers::NONE.with(ModifierKey::Shift);
const CAPS: Modifiers = Modifiers::NONE.with(ModifierKey::CapsLock);

#[test]
fn matching_states_press_nothing() {
    assert_eq!(modifier_transitions(SHIFT, SHIFT), Vec::<(u32, Pressed)>::new());
}

#[test]
fn a_wanted_modifier_is_pressed() {
    assert_eq!(modifier_transitions(Modifiers::NONE, SHIFT), vec![(42, Pressed::Down)]);
}

#[test]
fn an_unwanted_modifier_is_released() {
    assert_eq!(modifier_transitions(SHIFT, Modifiers::NONE), vec![(42, Pressed::Up)]);
}

#[test]
fn a_wanted_lock_is_toggled_on() {
    assert_eq!(
        modifier_transitions(Modifiers::NONE, CAPS),
        vec![(58, Pressed::Down), (58, Pressed::Up)]
    );
}

#[test]
fn an_unwanted_lock_is_toggled_off() {
    assert_eq!(
        modifier_transitions(CAPS, Modifiers::NONE),
        vec![(58, Pressed::Down), (58, Pressed::Up)]
    );
}

#[test]
fn many_modifiers_change_in_a_fixed_order() {
    assert_eq!(
        modifier_transitions(
            Modifiers::NONE.with(ModifierKey::Alt),
            Modifiers::NONE
                .with(ModifierKey::Ctrl)
                .with(ModifierKey::Logo)
                .with(ModifierKey::NumLock)
        ),
        vec![
            (29, Pressed::Down),
            (56, Pressed::Up),
            (125, Pressed::Down),
            (69, Pressed::Down),
            (69, Pressed::Up)
        ]
    );
}

#[test]
fn a_modifier_set_contains_what_was_added() {
    assert!(Modifiers::NONE.with(ModifierKey::Logo).contains(ModifierKey::Logo));
}

#[test]
fn a_modifier_set_lacks_what_was_not_added() {
    assert!(!Modifiers::NONE.with(ModifierKey::Logo).contains(ModifierKey::Alt));
}

#[test]
fn adding_a_modifier_twice_keeps_it() {
    assert!(SHIFT.with(ModifierKey::Shift).contains(ModifierKey::Shift));
}
