use nestland::geometry::{self, DeviceSize, Resize, ResizeStep, SETTLE_MS};

const SMALL: DeviceSize = DeviceSize {
    width: 640,
    height: 400,
};
const LARGE: DeviceSize = DeviceSize {
    width: 800,
    height: 600,
};

#[test]
fn logical_size_times_scale_is_the_device_size() {
    assert_eq!(geometry::device_size(400.0, 300.0, 2.0), Some(LARGE));
}

#[test]
fn fractional_device_sizes_round_to_the_nearest_pixel() {
    assert_eq!(
        geometry::device_size(100.3, 100.7, 1.0),
        Some(DeviceSize {
            width: 100,
            height: 101
        })
    );
}

#[test]
fn a_zero_width_has_no_device_size() {
    assert_eq!(geometry::device_size(0.0, 300.0, 1.0), None);
}

#[test]
fn a_zero_height_has_no_device_size() {
    assert_eq!(geometry::device_size(300.0, 0.0, 1.0), None);
}

#[test]
fn a_side_over_the_maximum_has_no_device_size() {
    assert_eq!(geometry::device_size(8193.0, 10.0, 2.0), None);
}

#[test]
fn the_largest_side_is_accepted() {
    assert_eq!(
        geometry::device_size(8192.0, 1.0, 2.0),
        Some(DeviceSize {
            width: 16384,
            height: 2
        })
    );
}

#[test]
fn a_pointer_at_the_origin_is_at_the_output_origin() {
    assert_eq!(geometry::to_output((0.0, 0.0), (400.0, 300.0), LARGE), Some((0.0, 0.0)));
}

#[test]
fn a_pointer_scales_from_logical_to_output_pixels() {
    assert_eq!(
        geometry::to_output((100.0, 30.0), (400.0, 300.0), LARGE),
        Some((200.0, 60.0))
    );
}

#[test]
fn a_pointer_left_of_the_element_maps_nowhere() {
    assert_eq!(geometry::to_output((-1.0, 30.0), (400.0, 300.0), LARGE), None);
}

#[test]
fn a_pointer_on_the_far_edge_maps_nowhere() {
    assert_eq!(geometry::to_output((400.0, 30.0), (400.0, 300.0), LARGE), None);
}

#[test]
fn a_pointer_below_the_element_maps_nowhere() {
    assert_eq!(geometry::to_output((10.0, 300.0), (400.0, 300.0), LARGE), None);
}

#[test]
fn an_empty_element_maps_nowhere() {
    assert_eq!(geometry::to_output((0.0, 0.0), (0.0, 300.0), LARGE), None);
}

#[test]
fn an_unchanged_size_stays_settled() {
    assert_eq!(
        geometry::observe(Resize::Settled, SMALL, SMALL, 0),
        ResizeStep::Wait(Resize::Settled)
    );
}

#[test]
fn a_new_size_starts_waiting() {
    assert_eq!(
        geometry::observe(Resize::Settled, SMALL, LARGE, 7),
        ResizeStep::Wait(Resize::Waiting {
            size: LARGE,
            since_ms: 7
        })
    );
}

#[test]
fn the_same_new_size_before_the_settle_time_keeps_waiting() {
    assert_eq!(
        geometry::observe(
            Resize::Waiting {
                size: LARGE,
                since_ms: 7
            },
            SMALL,
            LARGE,
            7 + SETTLE_MS - 1
        ),
        ResizeStep::Wait(Resize::Waiting {
            size: LARGE,
            since_ms: 7
        })
    );
}

#[test]
fn the_same_new_size_after_the_settle_time_is_applied() {
    assert_eq!(
        geometry::observe(
            Resize::Waiting {
                size: LARGE,
                since_ms: 7
            },
            SMALL,
            LARGE,
            7 + SETTLE_MS
        ),
        ResizeStep::Apply(LARGE)
    );
}

#[test]
fn another_size_restarts_the_wait() {
    let other: DeviceSize = DeviceSize {
        width: 700,
        height: 500,
    };
    assert_eq!(
        geometry::observe(
            Resize::Waiting {
                size: LARGE,
                since_ms: 7
            },
            SMALL,
            other,
            50
        ),
        ResizeStep::Wait(Resize::Waiting {
            size: other,
            since_ms: 50
        })
    );
}

#[test]
fn returning_to_the_current_size_settles() {
    assert_eq!(
        geometry::observe(
            Resize::Waiting {
                size: LARGE,
                since_ms: 7
            },
            SMALL,
            SMALL,
            50
        ),
        ResizeStep::Wait(Resize::Settled)
    );
}
