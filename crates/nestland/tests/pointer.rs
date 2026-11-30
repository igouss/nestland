use nestland::pointer::{self, Button, ScrollOut};

#[test]
fn buttons_map_to_their_evdev_codes() {
    assert_eq!(
        [
            Button::Left,
            Button::Right,
            Button::Middle,
            Button::Back,
            Button::Forward
        ]
        .map(pointer::evdev_button),
        [0x110, 0x111, 0x112, 0x113, 0x114]
    );
}

#[test]
fn no_lines_scroll_nothing() {
    assert_eq!(
        pointer::from_lines(0.0, 0.0),
        ScrollOut {
            horizontal: 0.0,
            vertical: 0.0,
            v120: Some((0, 0)),
        }
    );
}

#[test]
fn one_notch_up_in_gpui_lines_is_one_notch_down_the_wayland_axis() {
    assert_eq!(
        pointer::from_lines(0.0, 3.0),
        ScrollOut {
            horizontal: 0.0,
            vertical: -15.0,
            v120: Some((0, -120)),
        }
    );
}

#[test]
fn many_notches_sideways_scale_both_values() {
    assert_eq!(
        pointer::from_lines(-6.0, 0.0),
        ScrollOut {
            horizontal: 30.0,
            vertical: 0.0,
            v120: Some((240, 0)),
        }
    );
}

#[test]
fn pixel_scrolls_are_negated_and_scaled_to_device_pixels() {
    assert_eq!(
        pointer::from_pixels(2.0, -4.0, 2.0),
        ScrollOut {
            horizontal: -4.0,
            vertical: 8.0,
            v120: None,
        }
    );
}
