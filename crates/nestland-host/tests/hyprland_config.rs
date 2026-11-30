use nestland_host::geometry::OutputSize;
use nestland_host::hyprland_config::{HyprlandConfig, KeyboardConfig, RepeatInfo, Rgb, Scale, XkbNames, lua_string};

fn rendered(scale: f64, keyboard: KeyboardConfig) -> String {
    HyprlandConfig {
        scale: Scale::new(scale).expect("scale"),
        background: Rgb::new(0x0a, 0xbc, 0xff),
        keyboard,
    }
    .render()
}

#[test]
fn the_background_is_written_as_rgb_hex() {
    assert!(rendered(1.0, KeyboardConfig::default()).contains("background_color         = \"rgb(0abcff)\""));
}

#[test]
fn the_scale_is_written_into_the_monitor_block() {
    assert!(rendered(1.5, KeyboardConfig::default()).contains("scale    = 1.5,"));
}

#[test]
fn the_layout_is_written_as_a_lua_string() {
    let keyboard: KeyboardConfig = KeyboardConfig {
        names: XkbNames {
            layout: "us,fr".into(),
            ..XkbNames::default()
        },
        repeat: RepeatInfo::default(),
    };
    assert!(rendered(1.0, keyboard).contains("kb_layout    = \"us,fr\","));
}

#[test]
fn the_repeat_rate_is_written() {
    let keyboard: KeyboardConfig = KeyboardConfig {
        names: XkbNames::default(),
        repeat: RepeatInfo {
            rate_per_second: 33,
            delay_ms: 250,
        },
    };
    assert!(rendered(1.0, keyboard).contains("repeat_rate  = 33,"));
}

#[test]
fn the_repeat_delay_is_written() {
    let keyboard: KeyboardConfig = KeyboardConfig {
        names: XkbNames::default(),
        repeat: RepeatInfo {
            rate_per_second: 33,
            delay_ms: 250,
        },
    };
    assert!(rendered(1.0, keyboard).contains("repeat_delay = 250,"));
}

#[test]
fn no_placeholder_survives_rendering() {
    assert!(!rendered(1.0, KeyboardConfig::default()).contains('@'));
}

#[test]
fn a_lua_string_escapes_quotes() {
    assert_eq!(lua_string("a\"b"), "\"a\\\"b\"");
}

#[test]
fn a_lua_string_escapes_backslashes() {
    assert_eq!(lua_string("a\\b"), "\"a\\\\b\"");
}

#[test]
fn a_lua_string_escapes_control_bytes_as_decimal() {
    assert_eq!(lua_string("a\nb"), "\"a\\010b\"");
}

#[test]
fn an_empty_lua_string_is_two_quotes() {
    assert_eq!(lua_string(""), "\"\"");
}

#[test]
fn a_zero_scale_is_refused() {
    assert_eq!(Scale::new(0.0), None);
}

#[test]
fn a_scale_above_ten_is_refused() {
    assert_eq!(Scale::new(10.5), None);
}

#[test]
fn a_scale_of_ten_is_accepted() {
    assert_eq!(Scale::new(10.0).map(Scale::get), Some(10.0));
}

#[test]
fn a_nan_scale_is_refused() {
    assert_eq!(Scale::new(f64::NAN), None);
}

#[test]
fn a_zero_width_is_refused() {
    assert_eq!(OutputSize::new(0, 10), None);
}

#[test]
fn a_side_of_the_maximum_is_accepted() {
    assert_eq!(
        OutputSize::new(OutputSize::MAX_SIDE, 1).map(OutputSize::width),
        Some(OutputSize::MAX_SIDE)
    );
}

#[test]
fn a_side_above_the_maximum_is_refused() {
    assert_eq!(OutputSize::new(1, OutputSize::MAX_SIDE + 1), None);
}

#[test]
fn an_output_size_keeps_its_height() {
    assert_eq!(OutputSize::new(3, 7).map(OutputSize::height), Some(7));
}
