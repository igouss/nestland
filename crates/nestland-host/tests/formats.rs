mod common;

use std::time::Duration;

use common::Nest;
use nestland_host::hyprland_config::Rgb;
use nestland_host::lifecycle::{EndReason, LifecycleEvent};
use nestland_host::offer::{DmabufOffer, FormatModifier, Fourcc, Modifier};

const BACKGROUND: Rgb = Rgb::new(0xc0, 0x40, 0x20);
const SETTLE: Duration = Duration::from_millis(500);

fn first_frame(name: &str, modifiers: &[Modifier]) -> Nest {
    let mut nest: Nest = Nest::start(common::config(name, 320, 200, BACKGROUND, modifiers));
    nest.wait_running();
    nest.pump_for(SETTLE);
    nest
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_linear_only_offer_yields_linear_buffers() {
    assert_eq!(
        first_frame("linear", &[Modifier::LINEAR]).latest_format().modifier,
        Modifier::LINEAR
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn an_x_and_y_tiled_offer_yields_y_tiled_buffers() {
    assert_eq!(
        first_frame("xy", &[Modifier::I915_X_TILED, Modifier::I915_Y_TILED])
            .latest_format()
            .modifier,
        Modifier::I915_Y_TILED
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn an_x_tiled_only_offer_yields_x_tiled_buffers() {
    assert_eq!(
        first_frame("x", &[Modifier::I915_X_TILED]).latest_format().modifier,
        Modifier::I915_X_TILED
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn with_ccs_on_offer_hyprland_picks_ccs() {
    assert_eq!(
        first_frame(
            "ccs",
            &[
                Modifier::LINEAR,
                Modifier::I915_X_TILED,
                Modifier::I915_Y_TILED,
                Modifier::I915_Y_TILED_CCS
            ]
        )
        .latest_format()
        .modifier,
        Modifier::I915_Y_TILED_CCS
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_ccs_buffer_carries_its_aux_plane() {
    let nest: Nest = first_frame("ccs-planes", &[Modifier::I915_Y_TILED_CCS]);
    assert_eq!(nest.buffers[&nest.latest().buffer].planes.len(), 2);
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_ccs_buffer_reads_back_as_the_background() {
    assert_eq!(
        first_frame("ccs-readback", &[Modifier::I915_Y_TILED_CCS])
            .read_latest()
            .centre(),
        Some(BACKGROUND)
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_y_tiled_buffer_reads_back_as_the_background() {
    assert_eq!(
        first_frame("y-readback", &[Modifier::I915_Y_TILED])
            .read_latest()
            .centre(),
        Some(BACKGROUND)
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn an_offer_hyprland_cannot_render_ends_the_session_without_running() {
    let mut config = common::config("unrenderable", 320, 200, BACKGROUND, &[Modifier::LINEAR]);
    config.offer = DmabufOffer::new(
        common::main_device(),
        [FormatModifier {
            fourcc: Fourcc::from_code(*b"NV12"),
            modifier: Modifier::LINEAR,
        }],
    )
    .expect("offer");
    config.start_timeout = Duration::from_secs(8);
    let mut nest: Nest = Nest::start(config);
    nest.pump_until("the session to end", Duration::from_secs(15), |nest: &mut Nest| {
        !nest.lifecycle.is_empty()
    });
    assert!(matches!(
        nest.lifecycle.as_slice(),
        [LifecycleEvent::Ended(
            EndReason::StartTimedOut | EndReason::HyprlandExited(_)
        )]
    ));
}
