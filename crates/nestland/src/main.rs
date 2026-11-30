use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::PathBuf;
use std::process::ExitCode;

use gpui::{
    App, AppContext as _, Bounds, Context, IntoElement, ParentElement as _, Pixels, Render, Styled as _,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, rgb, size,
};
use nestland_host::guard;
use nestland_host::offer::DeviceId;

const APP_ID: &str = "nestland";
const CHROME: u32 = 0x2a_1f_3d;

struct Nestland;

impl Render for Nestland {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(rgb(CHROME)).child("")
    }
}

fn render_node() -> PathBuf {
    std::env::var_os("NESTLAND_RENDER_NODE").map_or_else(|| PathBuf::from("/dev/dri/renderD128"), PathBuf::from)
}

fn main() -> ExitCode {
    let node: PathBuf = render_node();
    let device: DeviceId = match fs::metadata(&node) {
        Ok(metadata) => DeviceId(metadata.rdev()),
        Err(error) => {
            eprintln!("nestland: cannot stat {}: {error}", node.display());
            return ExitCode::from(2);
        }
    };
    if let Err(error) = guard::ensure_only_device(device) {
        eprintln!("nestland: {error}");
        return ExitCode::from(2);
    }
    gpui_platform::application().run(|cx: &mut App| {
        let bounds: Bounds<Pixels> = Bounds::centered(None, size(px(960.0), px(640.0)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some(APP_ID.into()),
                    ..Default::default()
                }),
                app_id: Some(APP_ID.to_owned()),
                ..Default::default()
            },
            |_window: &mut Window, cx: &mut App| cx.new(|_| Nestland),
        );
        if let Err(error) = opened {
            eprintln!("nestland: cannot open a window: {error}");
            cx.quit();
        }
        cx.on_window_closed(|cx: &mut App, _| cx.quit()).detach();
    });
    ExitCode::SUCCESS
}
