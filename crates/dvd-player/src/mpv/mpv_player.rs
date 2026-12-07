//! The mpv core as this player configures and drives it.

use std::path::Path;
use std::sync::Arc;

use dvd_mpv_sys::ffi::MPV_ERROR_OPTION_NOT_FOUND;
use dvd_mpv_sys::{Mpv, MpvError, MpvLibrary};

use crate::plog;

/// Volume and mute to start with (remembered from the last run).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioStart {
    pub volume: f64,
    pub muted: bool,
}

/// A configured mpv core (rendering through the libmpv render API).
#[derive(Debug, Clone)]
pub struct MpvPlayer {
    mpv: Arc<Mpv>,
}

impl MpvPlayer {
    /// Creates and initialises the core. `wakeup` runs on an mpv thread
    /// whenever events are queued; it must only schedule event processing.
    pub fn new(
        lib: Arc<MpvLibrary>,
        audio: AudioStart,
        wakeup: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, MpvError> {
        let mpv = Mpv::create(lib)?;
        let volume = format!("{:.1}", audio.volume.clamp(0.0, 100.0));
        let options = [
            ("vo", "libmpv"),
            ("config", "no"),
            ("load-scripts", "no"),
            ("input-default-bindings", "no"),
            ("input-vo-keyboard", "no"),
            ("idle", "yes"),
            // Exact cell stops: hold the last frame at `end`, decode exactly
            // to seek targets.
            ("keep-open", "yes"),
            // Holding the frame at `end` must not pause: pause belongs to the
            // user, and a cell started just as the previous one hit `end`
            // would otherwise stay paused after its seek.
            ("keep-open-pause", "no"),
            ("hr-seek", "yes"),
            // A track switch makes mpv refresh the demuxer at the playback
            // time. If a seek arrives before that refresh runs, mpv keeps the
            // refresh flag on a local file (no seekable cache) and drops the
            // keyframe at the seek position, so the decoder starts from a
            // non-keyframe ("Could not find ref with POC 0"). A seekable cache
            // makes mpv clear the flag on the seek.
            ("demuxer-seekable-cache", "yes"),
            ("hwdec", "auto-safe"),
            ("screenshot-format", "png"),
            // The renderer never blocks for a frame's display time (the UI
            // runs at the display rate); mpv then hands frames over when
            // they are due instead of slightly early, keeping A/V sync.
            ("video-timing-offset", "0"),
            ("mute", if audio.muted { "yes" } else { "no" }),
            ("volume", volume.as_str()),
        ];
        for (name, value) in options {
            mpv.set_option(name, value)?;
        }
        // `ytdl` and `osc` are options of mpv's bundled Lua scripts (yt-dlp
        // hook, on-screen controller). Builds without Lua (the macOS libmpv)
        // do not define them, and the scripts never load with
        // `load-scripts=no`, so an unknown name changes nothing.
        for (name, value) in [("ytdl", "no"), ("osc", "no")] {
            match mpv.set_option(name, value) {
                Err(MpvError::Api { code, .. }) if code == MPV_ERROR_OPTION_NOT_FOUND => {}
                other => other?,
            }
        }
        mpv.initialize()?;
        mpv.set_wakeup_callback(wakeup)?;
        mpv.request_log_messages("warn")?;
        Ok(Self { mpv: Arc::new(mpv) })
    }

    pub fn core(&self) -> &Arc<Mpv> {
        &self.mpv
    }

    /// Logs a failed call instead of failing the caller: playback control
    /// errors are reported, not fatal.
    fn report(what: &str, result: Result<(), MpvError>) {
        if let Err(e) = result {
            plog!("mpv", "{what} failed: {e}");
        }
    }

    /// Loads `path` replacing the current file; `paused` keeps it paused.
    /// `interactive` files carry absolute manifest times, so mpv must not
    /// rebase their start time: it would add the first cluster's timestamp
    /// (the first audio packet of the file) to every seek, which moves the
    /// picture off the cell. Plain files get mpv's default back.
    pub fn load(&self, path: &Path, paused: bool, interactive: bool) {
        Self::report("pause", self.mpv.set_property_flag("pause", paused));
        Self::report("end", self.mpv.set_property_string("end", "none"));
        Self::report(
            "rebase-start-time",
            self.mpv
                .set_property_string("rebase-start-time", if interactive { "no" } else { "yes" }),
        );
        // Track choices of a previous (interactive) file persist as options.
        for kind in ["vid", "aid", "sid"] {
            Self::report(kind, self.mpv.set_property_string(kind, "auto"));
        }
        self.set_forced_subs_only(false);
        let target = path.to_string_lossy();
        Self::report(
            "loadfile",
            self.mpv.command(&["loadfile", &target, "replace"]),
        );
    }

    /// Exact seek to `seconds` on the file timeline.
    pub fn seek_exact(&self, seconds: f64) {
        let t = format!("{seconds:.6}");
        Self::report("seek", self.mpv.command(&["seek", &t, "absolute+exact"]));
    }

    /// Sets where playback stops (`None`: the file end).
    pub fn set_end(&self, seconds: Option<f64>) {
        let value = seconds.map_or_else(|| "none".to_owned(), |s| format!("{s:.6}"));
        Self::report("end", self.mpv.set_property_string("end", &value));
    }

    pub fn set_pause(&self, paused: bool) {
        Self::report("pause", self.mpv.set_property_flag("pause", paused));
    }

    pub fn paused(&self) -> bool {
        self.mpv.get_property_flag("pause").unwrap_or(true)
    }

    pub fn eof_reached(&self) -> bool {
        self.mpv.get_property_flag("eof-reached").unwrap_or(false)
    }

    pub fn time_pos(&self) -> Option<f64> {
        self.mpv.get_property_double("time-pos").ok()
    }

    /// Selects track `id` of `kind` (`vid`, `aid`, `sid`); `None` disables it.
    pub fn set_track(&self, kind: &str, id: Option<i64>) {
        let value = id.map_or_else(|| "no".to_owned(), |i| i.to_string());
        Self::report(kind, self.mpv.set_property_string(kind, &value));
    }

    /// Shows only forced subtitle events when `forced_only`.
    pub fn set_forced_subs_only(&self, forced_only: bool) {
        Self::report(
            "forced subs",
            self.mpv
                .set_property_flag("sub-forced-events-only", forced_only),
        );
    }

    /// Volume in percent, clamped to 0..=100.
    pub fn set_volume(&self, percent: f64) {
        let v = percent.clamp(0.0, 100.0);
        Self::report(
            "volume",
            self.mpv.set_property_string("volume", &format!("{v:.1}")),
        );
    }

    pub fn set_mute(&self, muted: bool) {
        Self::report("mute", self.mpv.set_property_flag("mute", muted));
    }

    /// Adds an external subtitle file and selects it.
    pub fn add_subtitle(&self, path: &Path) {
        let target = path.to_string_lossy();
        Self::report("sub-add", self.mpv.command(&["sub-add", &target, "select"]));
    }

    /// Runs an mpv input command (plain playback keys: chapters, cycling).
    pub fn command(&self, args: &[&str]) {
        Self::report(
            args.first().copied().unwrap_or("command"),
            self.mpv.command(args),
        );
    }

    /// Writes the current decoded video frame (no overlays) to `path`.
    pub fn screenshot_video(&self, path: &Path) -> Result<(), MpvError> {
        let target = path.to_string_lossy();
        self.mpv.command(&["screenshot-to-file", &target, "video"])
    }

    /// A property as text (logs).
    pub fn property_text(&self, name: &str) -> Option<String> {
        self.mpv.get_property_string(name).ok()
    }

    /// The `track-list` property as JSON.
    pub fn track_list_json(&self) -> Option<String> {
        self.mpv.get_property_string("track-list").ok()
    }
}
