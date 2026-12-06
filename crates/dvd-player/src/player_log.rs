//! Timestamped log lines on stderr: the player's record of what it did,
//! used to verify runs that cannot be watched.

use std::fmt::Display;
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// Starts the log clock (the first call wins).
pub fn init() {
    START.get_or_init(Instant::now);
}

/// Seconds since [`init`].
pub fn elapsed() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Writes `[seconds] category: message` to stderr.
pub fn log(category: &str, message: impl Display) {
    eprintln!("[{:>9.3}] {category}: {message}", elapsed());
}

/// `plog!("category", "format {}", args)`.
#[macro_export]
macro_rules! plog {
    ($category:expr, $($arg:tt)*) => {
        $crate::player_log::log($category, format_args!($($arg)*))
    };
}
