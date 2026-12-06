//! Parser of ffmpeg's `-progress` output: blocks of `key=value` lines, each
//! closed by `progress=continue` or `progress=end`.

/// One progress block.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FfmpegProgress {
    pub frame: Option<u64>,
    pub fps: Option<f64>,
    /// Output timestamp reached, seconds (in the output's clock: with
    /// `-copyts` that is the source clock).
    pub out_time: Option<f64>,
    /// Encoding speed as a multiple of real time.
    pub speed: Option<f64>,
    pub total_size: Option<u64>,
    /// The last block of the run.
    pub end: bool,
}

/// Accumulates lines into blocks.
#[derive(Debug, Clone, Default)]
pub struct ProgressParser {
    current: FfmpegProgress,
}

impl ProgressParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds one line; returns the block it closes, if any. Unknown keys and
    /// unparsable values (`N/A`) are ignored.
    pub fn feed(&mut self, line: &str) -> Option<FfmpegProgress> {
        let (key, value) = line.trim().split_once('=')?;
        let value = value.trim();
        let c = &mut self.current;
        match key {
            "frame" => c.frame = value.parse().ok(),
            "fps" => c.fps = value.parse().ok(),
            // Despite the name, `out_time_ms` is in microseconds too.
            "out_time_us" | "out_time_ms" => {
                if let Ok(us) = value.parse::<i64>() {
                    c.out_time = Some(us as f64 / 1e6);
                }
            }
            "speed" => c.speed = value.trim_end_matches('x').trim().parse().ok(),
            "total_size" => c.total_size = value.parse().ok(),
            "progress" => {
                let mut block = std::mem::take(&mut self.current);
                block.end = value == "end";
                return Some(block);
            }
            _ => {}
        }
        None
    }
}
