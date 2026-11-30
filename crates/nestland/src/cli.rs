use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tiling {
    Linear,
    XTiled,
    YTiled,
    YTiledCcs,
}

impl Tiling {
    pub const ALL: [Tiling; 4] = [Tiling::Linear, Tiling::XTiled, Tiling::YTiled, Tiling::YTiledCcs];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Tiling::Linear => "linear",
            Tiling::XTiled => "x-tiled",
            Tiling::YTiled => "y-tiled",
            Tiling::YTiledCcs => "y-tiled-ccs",
        }
    }

    #[must_use]
    pub fn drm_modifier(self) -> u64 {
        match self {
            Tiling::Linear => 0,
            Tiling::XTiled => 0x0100_0000_0000_0001,
            Tiling::YTiled => 0x0100_0000_0000_0002,
            Tiling::YTiledCcs => 0x0100_0000_0000_0004,
        }
    }

    fn parse(text: &str) -> Option<Tiling> {
        Tiling::ALL.into_iter().find(|tiling: &Tiling| tiling.name() == text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub size: Option<(u32, u32)>,
    pub exec: Vec<String>,
    pub tilings: Vec<Tiling>,
    pub background: (u8, u8, u8),
    pub escape_chord: String,
}

pub const DEFAULT_TILINGS: [Tiling; 3] = [Tiling::Linear, Tiling::XTiled, Tiling::YTiled];
pub const DEFAULT_BACKGROUND: (u8, u8, u8) = (0x10, 0x10, 0x10);

impl Default for Options {
    fn default() -> Options {
        Options {
            size: None,
            exec: Vec::new(),
            tilings: Vec::new(),
            background: DEFAULT_BACKGROUND,
            escape_chord: String::from("ctrl+alt+g"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    Run(Options),
    Help,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliError {
    MissingValue(String),
    BadSize(String),
    BadTiling(String),
    BadColour(String),
    Unknown(String),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CliError::MissingValue(flag) => write!(f, "{flag} needs a value"),
            CliError::BadSize(text) => write!(f, "--size wants WIDTHxHEIGHT, got {text:?}"),
            CliError::BadTiling(text) => write!(
                f,
                "--modifier wants one of linear, x-tiled, y-tiled, y-tiled-ccs, got {text:?}"
            ),
            CliError::BadColour(text) => write!(f, "--background wants RRGGBB, got {text:?}"),
            CliError::Unknown(text) => write!(f, "unknown argument {text:?}"),
        }
    }
}

pub const USAGE: &str = "usage: nestland [--size WxH] [--exec CMD]... [--modifier linear|x-tiled|y-tiled|y-tiled-ccs]... [--background RRGGBB] [--escape-chord CHORD]";

fn size(text: &str) -> Result<(u32, u32), CliError> {
    let bad = || CliError::BadSize(text.to_owned());
    let (width, height) = text.split_once('x').ok_or_else(bad)?;
    let width: u32 = width.parse().map_err(|_| bad())?;
    let height: u32 = height.parse().map_err(|_| bad())?;
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return Err(bad());
    }
    Ok((width, height))
}

fn colour(text: &str) -> Result<(u8, u8, u8), CliError> {
    let bad = || CliError::BadColour(text.to_owned());
    let digits: &str = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|byte: u8| byte.is_ascii_hexdigit()) {
        return Err(bad());
    }
    let channel =
        |at: usize| -> Result<u8, CliError> { u8::from_str_radix(&digits[at..at + 2], 16).map_err(|_| bad()) };
    Ok((channel(0)?, channel(2)?, channel(4)?))
}

pub fn parse(args: &[String]) -> Result<Parsed, CliError> {
    let mut options: Options = Options::default();
    let mut rest: std::slice::Iter<'_, String> = args.iter();
    while let Some(flag) = rest.next() {
        if flag == "--help" || flag == "-h" {
            return Ok(Parsed::Help);
        }
        let known: bool = matches!(
            flag.as_str(),
            "--size" | "--exec" | "--modifier" | "--background" | "--escape-chord"
        );
        if !known {
            return Err(CliError::Unknown(flag.clone()));
        }
        let value: &String = rest.next().ok_or_else(|| CliError::MissingValue(flag.clone()))?;
        match flag.as_str() {
            "--size" => options.size = Some(size(value)?),
            "--exec" => options.exec.push(value.clone()),
            "--modifier" => {
                let tiling: Tiling = Tiling::parse(value).ok_or_else(|| CliError::BadTiling(value.clone()))?;
                if !options.tilings.contains(&tiling) {
                    options.tilings.push(tiling);
                }
            }
            "--background" => options.background = colour(value)?,
            _ => options.escape_chord.clone_from(value),
        }
    }
    if options.tilings.is_empty() {
        options.tilings = DEFAULT_TILINGS.to_vec();
    }
    Ok(Parsed::Run(options))
}
