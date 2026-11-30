mod common;

use common::Nest;
use common::dmabuf_client::{self, Outcome};
use nestland_host::hyprland_config::Rgb;
use nestland_host::offer::{Fourcc, Modifier};

fn running_nest(name: &str) -> Nest {
    let mut nest: Nest = Nest::start(common::config(name, 320, 200, Rgb::new(0, 0, 0), &[Modifier::LINEAR]));
    nest.wait_running();
    nest
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_buffer_with_an_allowed_modifier_is_imported() {
    let nest: Nest = running_nest("filter-allowed");
    assert_eq!(
        dmabuf_client::submit(nest.session.host_socket(), Fourcc::XRGB8888.0, Modifier::LINEAR.0),
        Some(Outcome::Created)
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_buffer_with_a_modifier_outside_the_allow_list_is_rejected() {
    let nest: Nest = running_nest("filter-modifier");
    assert_eq!(
        dmabuf_client::submit(nest.session.host_socket(), Fourcc::XRGB8888.0, Modifier::I915_Y_TILED.0),
        Some(Outcome::Failed)
    );
}

#[test]
#[cfg_attr(nestland_skip_hardware, ignore = "needs a GPU and Hyprland")]
fn a_buffer_with_a_fourcc_outside_the_allow_list_is_a_protocol_error() {
    let nest: Nest = running_nest("filter-fourcc");
    assert_eq!(
        dmabuf_client::submit(nest.session.host_socket(), Fourcc::XBGR8888.0, Modifier::LINEAR.0),
        Some(Outcome::ProtocolError)
    );
}
