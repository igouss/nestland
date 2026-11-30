use nestland::cli::{self, CliError, DEFAULT_BACKGROUND, Options, Parsed, Tiling};

fn args(text: &[&str]) -> Vec<String> {
    text.iter().map(|arg: &&str| (*arg).to_owned()).collect()
}

fn run(text: &[&str]) -> Options {
    match cli::parse(&args(text)) {
        Ok(Parsed::Run(options)) => options,
        other => panic!("expected options, got {other:?}"),
    }
}

#[test]
fn no_arguments_give_the_defaults() {
    assert_eq!(
        run(&[]),
        Options {
            size: None,
            exec: Vec::new(),
            tilings: vec![Tiling::Linear, Tiling::XTiled, Tiling::YTiled, Tiling::YTiledCcs],
            background: DEFAULT_BACKGROUND,
            escape_chord: "ctrl+alt+g".into(),
        }
    );
}

#[test]
fn help_asks_for_the_usage() {
    assert_eq!(cli::parse(&args(&["--help"])), Ok(Parsed::Help));
}

#[test]
fn a_size_is_width_by_height() {
    assert_eq!(run(&["--size", "800x600"]).size, Some((800, 600)));
}

#[test]
fn a_size_without_an_x_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--size", "800"])),
        Err(CliError::BadSize("800".into()))
    );
}

#[test]
fn a_zero_size_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--size", "0x600"])),
        Err(CliError::BadSize("0x600".into()))
    );
}

#[test]
fn a_size_over_the_maximum_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--size", "16385x600"])),
        Err(CliError::BadSize("16385x600".into()))
    );
}

#[test]
fn one_exec_is_kept() {
    assert_eq!(run(&["--exec", "foot"]).exec, vec!["foot".to_owned()]);
}

#[test]
fn several_execs_keep_their_order() {
    assert_eq!(
        run(&["--exec", "foot", "--exec", "foot -e top"]).exec,
        vec!["foot".to_owned(), "foot -e top".to_owned()]
    );
}

#[test]
fn a_modifier_replaces_the_default_offer() {
    assert_eq!(run(&["--modifier", "y-tiled-ccs"]).tilings, vec![Tiling::YTiledCcs]);
}

#[test]
fn a_repeated_modifier_is_offered_once() {
    assert_eq!(
        run(&["--modifier", "linear", "--modifier", "x-tiled", "--modifier", "linear"]).tilings,
        vec![Tiling::Linear, Tiling::XTiled]
    );
}

#[test]
fn an_unknown_modifier_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--modifier", "z"])),
        Err(CliError::BadTiling("z".into()))
    );
}

#[test]
fn a_background_is_hex_rgb() {
    assert_eq!(run(&["--background", "3c9a56"]).background, (0x3c, 0x9a, 0x56));
}

#[test]
fn a_background_may_start_with_a_hash() {
    assert_eq!(run(&["--background", "#0a0b0c"]).background, (0x0a, 0x0b, 0x0c));
}

#[test]
fn a_short_background_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--background", "fff"])),
        Err(CliError::BadColour("fff".into()))
    );
}

#[test]
fn a_non_hex_background_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--background", "gg0000"])),
        Err(CliError::BadColour("gg0000".into()))
    );
}

#[test]
fn an_escape_chord_is_kept_as_text() {
    assert_eq!(run(&["--escape-chord", "super+escape"]).escape_chord, "super+escape");
}

#[test]
fn a_flag_without_its_value_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--exec"])),
        Err(CliError::MissingValue("--exec".into()))
    );
}

#[test]
fn an_unknown_flag_is_refused() {
    assert_eq!(cli::parse(&args(&["--fast"])), Err(CliError::Unknown("--fast".into())));
}

#[test]
fn each_tiling_has_its_drm_modifier() {
    assert_eq!(
        Tiling::ALL.map(Tiling::drm_modifier),
        [0, 0x0100_0000_0000_0001, 0x0100_0000_0000_0002, 0x0100_0000_0000_0004]
    );
}

#[test]
fn the_largest_size_is_accepted() {
    assert_eq!(run(&["--size", "16384x16384"]).size, Some((16384, 16384)));
}

#[test]
fn a_height_over_the_maximum_is_refused() {
    assert_eq!(
        cli::parse(&args(&["--size", "600x16385"])),
        Err(CliError::BadSize("600x16385".into()))
    );
}

#[test]
fn errors_say_what_was_wrong() {
    assert_eq!(
        [
            CliError::MissingValue("--exec".into()),
            CliError::BadSize("9".into()),
            CliError::BadTiling("z".into()),
            CliError::BadColour("q".into()),
            CliError::Unknown("--x".into()),
        ]
        .map(|error: CliError| error.to_string()),
        [
            "--exec needs a value".to_owned(),
            "--size wants WIDTHxHEIGHT, got \"9\"".to_owned(),
            "--modifier wants one of linear, x-tiled, y-tiled, y-tiled-ccs, got \"z\"".to_owned(),
            "--background wants RRGGBB, got \"q\"".to_owned(),
            "unknown argument \"--x\"".to_owned(),
        ]
    );
}
