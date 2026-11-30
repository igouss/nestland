#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Window {
    frames: u64,
    ready_to_painted_us: Vec<u64>,
    commit_to_ready_us: Vec<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub fps: f64,
    pub ready_to_painted_p50_us: u64,
    pub ready_to_painted_p90_us: u64,
    pub commit_to_ready_p50_us: u64,
}

#[must_use]
pub fn percentile(sorted: &[u64], fraction: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let index: usize = ((sorted.len() - 1) as f64 * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

impl Window {
    pub fn painted(&mut self, commit_to_ready_us: u64, ready_to_painted_us: u64) {
        self.frames += 1;
        self.commit_to_ready_us.push(commit_to_ready_us);
        self.ready_to_painted_us.push(ready_to_painted_us);
    }

    #[must_use]
    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn summarise(&mut self, elapsed_us: u64) -> Summary {
        self.ready_to_painted_us.sort_unstable();
        self.commit_to_ready_us.sort_unstable();
        #[allow(clippy::cast_precision_loss)]
        let fps: f64 = if elapsed_us == 0 {
            0.0
        } else {
            self.frames as f64 * 1_000_000.0 / elapsed_us as f64
        };
        let summary: Summary = Summary {
            fps,
            ready_to_painted_p50_us: percentile(&self.ready_to_painted_us, 0.5),
            ready_to_painted_p90_us: percentile(&self.ready_to_painted_us, 0.9),
            commit_to_ready_p50_us: percentile(&self.commit_to_ready_us, 0.5),
        };
        *self = Window::default();
        summary
    }
}
