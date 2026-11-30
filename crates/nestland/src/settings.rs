use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;

use nestland_host::SessionConfig;
use nestland_host::geometry::OutputSize;
use nestland_host::hyprland_config::{KeyboardConfig, Rgb, Scale, XkbNames};
use nestland_host::offer::{DeviceId, DmabufOffer, FormatModifier, Fourcc, Modifier};

use crate::cli::{Options, Tiling};
use crate::geometry::DeviceSize;

#[derive(Clone, Debug)]
pub struct Settings {
    pub options: Options,
    pub render_node: PathBuf,
    pub device: DeviceId,
}

#[must_use]
pub fn render_node() -> PathBuf {
    std::env::var_os("NESTLAND_RENDER_NODE").map_or_else(|| PathBuf::from("/dev/dri/renderD128"), PathBuf::from)
}

pub fn device_of(node: &PathBuf) -> Result<DeviceId, String> {
    fs::metadata(node)
        .map(|metadata: fs::Metadata| DeviceId(metadata.rdev()))
        .map_err(|error| format!("cannot stat {}: {error}", node.display()))
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

#[must_use]
pub fn keyboard() -> KeyboardConfig {
    KeyboardConfig {
        names: XkbNames {
            rules: env("XKB_DEFAULT_RULES"),
            model: env("XKB_DEFAULT_MODEL"),
            layout: env("XKB_DEFAULT_LAYOUT"),
            variant: env("XKB_DEFAULT_VARIANT"),
            options: env("XKB_DEFAULT_OPTIONS"),
        },
        ..KeyboardConfig::default()
    }
}

pub fn offer(settings: &Settings, importable: &[u64]) -> Result<DmabufOffer, String> {
    let tilings: Vec<Tiling> = settings
        .options
        .tilings
        .iter()
        .copied()
        .filter(|tiling: &Tiling| importable.contains(&tiling.drm_modifier()))
        .collect();
    if tilings.is_empty() {
        return Err(format!(
            "the GPU cannot import any of the requested modifiers ({}); it can import {:x?}",
            settings
                .options
                .tilings
                .iter()
                .map(|tiling: &Tiling| tiling.name())
                .collect::<Vec<&str>>()
                .join(", "),
            importable
        ));
    }
    DmabufOffer::new(
        settings.device,
        [Fourcc::XRGB8888, Fourcc::ARGB8888]
            .into_iter()
            .flat_map(|fourcc: Fourcc| {
                tilings.iter().map(move |tiling: &Tiling| FormatModifier {
                    fourcc,
                    modifier: Modifier(tiling.drm_modifier()),
                })
            }),
    )
    .map_err(|error| error.to_string())
}

pub fn session_config(
    settings: &Settings,
    offer: DmabufOffer,
    size: DeviceSize,
    scale: f32,
) -> Result<SessionConfig, String> {
    let size: OutputSize = OutputSize::new(size.width, size.height).ok_or("the nest area has no size")?;
    let mut config: SessionConfig = SessionConfig::new(size, offer);
    config.scale = Scale::new(f64::from(scale)).unwrap_or(Scale::ONE);
    let (red, green, blue) = settings.options.background;
    config.background = Rgb::new(red, green, blue);
    config.keyboard = keyboard();
    config.scratch_parent = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    config.hyprland_log = std::env::var_os("NESTLAND_HYPRLAND_LOG").map(PathBuf::from);
    Ok(config)
}
