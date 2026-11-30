#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputSize {
    width: u32,
    height: u32,
}

impl OutputSize {
    pub const MAX_SIDE: u32 = 16384;

    #[must_use]
    pub fn new(width: u32, height: u32) -> Option<OutputSize> {
        let valid = |side: u32| -> bool { (1..=OutputSize::MAX_SIDE).contains(&side) };
        (valid(width) && valid(height)).then_some(OutputSize { width, height })
    }

    #[must_use]
    pub fn width(self) -> u32 {
        self.width
    }

    #[must_use]
    pub fn height(self) -> u32 {
        self.height
    }
}
