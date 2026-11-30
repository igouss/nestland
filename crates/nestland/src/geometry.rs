#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceSize {
    pub width: u32,
    pub height: u32,
}

pub const MAX_SIDE: u32 = 16384;

#[must_use]
pub fn device_size(logical_width: f32, logical_height: f32, scale: f32) -> Option<DeviceSize> {
    let side = |logical: f32| -> Option<u32> {
        let device: f32 = (logical * scale).round();
        (device.is_finite() && (1.0..=16384.0).contains(&device)).then(|| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pixels: u32 = device as u32;
            pixels
        })
    };
    Some(DeviceSize {
        width: side(logical_width)?,
        height: side(logical_height)?,
    })
}

#[must_use]
pub fn to_output(local: (f32, f32), element: (f32, f32), output: DeviceSize) -> Option<(f64, f64)> {
    let axis = |position: f32, extent: f32, pixels: u32| -> Option<f64> {
        (extent > 0.0 && (0.0..extent).contains(&position))
            .then(|| f64::from(position) * f64::from(pixels) / f64::from(extent))
    };
    Some((
        axis(local.0, element.0, output.width)?,
        axis(local.1, element.1, output.height)?,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resize {
    Settled,
    Waiting { size: DeviceSize, since_ms: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeStep {
    Wait(Resize),
    Apply(DeviceSize),
}

pub const SETTLE_MS: u64 = 100;

#[must_use]
pub fn observe(resize: Resize, current: DeviceSize, observed: DeviceSize, now_ms: u64) -> ResizeStep {
    match resize {
        Resize::Waiting { size, since_ms } if size == observed && now_ms.saturating_sub(since_ms) >= SETTLE_MS => {
            ResizeStep::Apply(observed)
        }
        Resize::Waiting { size, since_ms } if size == observed => ResizeStep::Wait(Resize::Waiting { size, since_ms }),
        Resize::Settled | Resize::Waiting { .. } if observed == current => ResizeStep::Wait(Resize::Settled),
        Resize::Settled | Resize::Waiting { .. } => ResizeStep::Wait(Resize::Waiting {
            size: observed,
            since_ms: now_ms,
        }),
    }
}
