//! On-screen controls: the chromeless window's title bar, the floating
//! controller (pill) with its seek bar and track menus, the backdrop
//! behind it, scroll gestures and the fade that hides them all.

pub mod backdrop_blur;
pub mod control_targets;
pub mod gestures;
pub mod icons;
pub mod osc_fade;
pub mod osc_pill;
mod osc_pill_rows;
pub mod seek_bar;
pub mod track_menus;
pub mod window_chrome;
mod window_resize;

/// `m:ss` below an hour, `h:mm:ss` from there.
pub fn format_time(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_drop_the_hour_when_short() {
        assert_eq!(super::format_time(65.4), "1:05");
        assert_eq!(super::format_time(3725.0), "1:02:05");
    }
}
