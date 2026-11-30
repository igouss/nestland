use nestland::stats::{self, Summary, Window};

#[test]
fn no_samples_have_a_zero_percentile() {
    assert_eq!(stats::percentile(&[], 0.5), 0);
}

#[test]
fn one_sample_is_every_percentile() {
    assert_eq!(
        [0.0, 0.5, 1.0].map(|fraction: f64| stats::percentile(&[7], fraction)),
        [7, 7, 7]
    );
}

#[test]
fn the_median_of_many_is_the_middle_one() {
    assert_eq!(stats::percentile(&[1, 2, 3, 4, 5], 0.5), 3);
}

#[test]
fn the_ninetieth_percentile_rounds_to_the_nearest_rank() {
    assert_eq!(
        stats::percentile(&[10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110], 0.9),
        100
    );
}

#[test]
fn an_empty_window_has_no_frames() {
    assert_eq!(Window::default().frames(), 0);
}

#[test]
fn each_painted_frame_counts() {
    let mut window: Window = Window::default();
    window.painted(1, 2);
    window.painted(3, 4);
    assert_eq!(window.frames(), 2);
}

#[test]
fn a_summary_reports_rate_and_sorted_percentiles() {
    let mut window: Window = Window::default();
    window.painted(30, 300);
    window.painted(10, 100);
    window.painted(20, 200);
    assert_eq!(
        window.summarise(1_500_000),
        Summary {
            fps: 2.0,
            ready_to_painted_p50_us: 200,
            ready_to_painted_p90_us: 300,
            commit_to_ready_p50_us: 20,
        }
    );
}

#[test]
fn a_summary_over_no_time_has_no_rate() {
    let mut window: Window = Window::default();
    window.painted(1, 1);
    assert!(window.summarise(0).fps.abs() < f64::EPSILON);
}

#[test]
fn a_summary_starts_a_new_window() {
    let mut window: Window = Window::default();
    window.painted(1, 1);
    let _summary: Summary = window.summarise(1);
    assert_eq!(window.frames(), 0);
}

#[test]
fn a_fraction_above_one_is_the_largest_sample() {
    assert_eq!(stats::percentile(&[1, 2, 3], 1.5), 3);
}

#[test]
fn a_negative_fraction_is_the_smallest_sample() {
    assert_eq!(stats::percentile(&[1, 2, 3], -0.5), 1);
}
