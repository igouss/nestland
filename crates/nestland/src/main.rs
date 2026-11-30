use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use gpui::{
    App, AppContext as _, AsyncApp, Bounds, Context, Entity, Pixels, Size, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions, px, size,
};
use gpui_wgpu::WgpuContextHandle;
use nestland::app::{self, Nest};
use nestland::cli::{self, Options, Parsed};
use nestland::gpu;
use nestland::keyboard::Chord;
use nestland::settings::{self, Settings};
use nestland::signals;
use nestland_host::guard;
use nestland_host::offer::DeviceId;

const APP_ID: &str = "nestland";
const DEFAULT_NEST: (u32, u32) = (1280, 800);
const SIGNAL_POLL: Duration = Duration::from_millis(50);

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options: Options = match cli::parse(&args) {
        Ok(Parsed::Run(options)) => options,
        Ok(Parsed::Help) => {
            println!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("nestland: {error}\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };
    let render_node: PathBuf = settings::render_node();
    let device: DeviceId = match settings::device_of(&render_node) {
        Ok(device) => device,
        Err(error) => {
            eprintln!("nestland: {error}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = guard::ensure_only_device(device) {
        eprintln!("nestland: {error}");
        return ExitCode::from(2);
    }
    let settings: Settings = Settings {
        options,
        render_node,
        device,
    };
    if let Err(error) = signals::install() {
        eprintln!("nestland: {error}");
        return ExitCode::from(2);
    }
    let mut pending: Option<Settings> = Some(settings);
    gpui_platform::application().run(move |cx: &mut App| {
        if let Some(settings) = pending.take() {
            open(settings, cx);
        }
    });
    ExitCode::SUCCESS
}

fn open(settings: Settings, cx: &mut App) {
    let (width, height) = settings.options.size.unwrap_or(DEFAULT_NEST);
    #[allow(clippy::cast_precision_loss)]
    let content: Size<Pixels> = size(px(width as f32), px(height as f32 + app::TOOLBAR_HEIGHT));
    let bounds: Bounds<Pixels> = Bounds::centered(None, content, cx);
    let mut pending: Option<Settings> = Some(settings);
    let opened: gpui::Result<WindowHandle<Nest>> = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some(APP_ID.into()),
                ..Default::default()
            }),
            app_id: Some(APP_ID.to_owned()),
            ..Default::default()
        },
        |window: &mut Window, cx: &mut App| {
            let settings: Settings = pending.take().expect("the window is built once");
            let gpu: Option<WgpuContextHandle> = WgpuContextHandle::from_window(window);
            let checked: Result<WgpuContextHandle, String> = gpu
                .ok_or_else(|| "GPUI did not create a wgpu context for the window".to_owned())
                .and_then(|gpu: WgpuContextHandle| {
                    gpu::check_adapter(gpu.adapter_info(), &settings.render_node).map(|()| gpu)
                });
            let gpu: WgpuContextHandle = match checked {
                Ok(gpu) => gpu,
                Err(error) => {
                    eprintln!("nestland: {error}");
                    std::process::exit(2);
                }
            };
            let chord: Chord = match Chord::parse(&settings.options.escape_chord) {
                Ok(chord) => chord,
                Err(error) => {
                    eprintln!("nestland: --escape-chord: {error}");
                    std::process::exit(2);
                }
            };
            let nest: Entity<Nest> = cx.new(|cx: &mut Context<Nest>| Nest::new(settings, chord, gpu, cx));
            nest.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| nest.attach(window, cx));
            watch_signals(&nest, cx);
            let closing: Entity<Nest> = nest.clone();
            window.on_window_should_close(cx, move |_window: &mut Window, cx: &mut App| {
                closing.update(cx, |nest: &mut Nest, cx| nest.close(cx));
                true
            });
            nest
        },
    );
    if let Err(error) = opened {
        eprintln!("nestland: cannot open a window: {error}");
        cx.quit();
    }
    cx.on_window_closed(|cx: &mut App, _| cx.quit()).detach();
}

fn watch_signals(nest: &Entity<Nest>, cx: &mut App) {
    let nest: Entity<Nest> = nest.clone();
    cx.spawn(async move |cx: &mut AsyncApp| {
        loop {
            cx.background_executor().timer(SIGNAL_POLL).await;
            if signals::requested() {
                eprintln!("nestland: stopping on a signal");
                nest.update(cx, |nest: &mut Nest, cx: &mut Context<Nest>| nest.close(cx));
                break;
            }
        }
    })
    .detach();
}
