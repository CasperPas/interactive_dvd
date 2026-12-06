//! Owned copies of libmpv events.

use std::ffi::{CStr, c_char, c_int};

use crate::ffi;

/// Value format requested when observing a property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyKind {
    Flag,
    Int,
    Double,
    /// The property as a string; node properties (such as `track-list`)
    /// arrive as JSON.
    String,
}

impl PropertyKind {
    pub(crate) fn format(self) -> ffi::mpv_format {
        match self {
            PropertyKind::Flag => ffi::MPV_FORMAT_FLAG,
            PropertyKind::Int => ffi::MPV_FORMAT_INT64,
            PropertyKind::Double => ffi::MPV_FORMAT_DOUBLE,
            PropertyKind::String => ffi::MPV_FORMAT_STRING,
        }
    }
}

/// A property value; `None` when the property is unavailable.
#[derive(Debug, Clone, PartialEq)]
pub enum PropertyValue {
    None,
    Flag(bool),
    Int(i64),
    Double(f64),
    String(String),
}

/// Why a file stopped playing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndFileReason {
    Eof,
    Stop,
    Quit,
    Error,
    Redirect,
    Other(i32),
}

/// One event from [`crate::Mpv::wait_event`].
#[derive(Debug, Clone, PartialEq)]
pub enum MpvEvent {
    Shutdown,
    LogMessage {
        prefix: String,
        level: String,
        text: String,
    },
    StartFile,
    EndFile {
        reason: EndFileReason,
        error: i32,
    },
    FileLoaded,
    Idle,
    VideoReconfig,
    AudioReconfig,
    Seek,
    PlaybackRestart,
    PropertyChange {
        id: u64,
        name: String,
        value: PropertyValue,
    },
    CommandReply {
        id: u64,
        error: i32,
    },
    QueueOverflow,
    /// Any other event id.
    Other(i32),
}

/// Copies a C string; NULL gives an empty string.
///
/// # Safety
/// `p` is NULL or points to a NUL-terminated string valid for the call.
unsafe fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: non-NULL and NUL-terminated per this function's contract.
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Copies a property value of `format` at `data`.
///
/// # Safety
/// `data` is NULL or points to a value of `format` as libmpv defines it.
unsafe fn value(format: ffi::mpv_format, data: *const std::ffi::c_void) -> PropertyValue {
    if data.is_null() {
        return PropertyValue::None;
    }
    match format {
        // SAFETY: FLAG data is a C int.
        ffi::MPV_FORMAT_FLAG => PropertyValue::Flag(unsafe { *(data as *const c_int) } != 0),
        // SAFETY: INT64 data is an int64_t.
        ffi::MPV_FORMAT_INT64 => PropertyValue::Int(unsafe { *(data as *const i64) }),
        // SAFETY: DOUBLE data is a double.
        ffi::MPV_FORMAT_DOUBLE => PropertyValue::Double(unsafe { *(data as *const f64) }),
        ffi::MPV_FORMAT_STRING => {
            // SAFETY: STRING data is a char* to a NUL-terminated string.
            PropertyValue::String(unsafe { text(*(data as *const *const c_char)) })
        }
        _ => PropertyValue::None,
    }
}

/// Converts a raw event into an owned one; `None` for `MPV_EVENT_NONE`.
///
/// # Safety
/// `raw` was just returned by `mpv_wait_event` and no other call to it has
/// happened since, so its `data` pointer is valid for its event id.
pub(crate) unsafe fn convert(raw: &ffi::mpv_event) -> Option<MpvEvent> {
    let data = raw.data;
    let event = match raw.event_id {
        ffi::MPV_EVENT_NONE => return None,
        ffi::MPV_EVENT_SHUTDOWN => MpvEvent::Shutdown,
        ffi::MPV_EVENT_LOG_MESSAGE => {
            // SAFETY: LOG_MESSAGE carries an mpv_event_log_message.
            let m = unsafe { &*(data as *const ffi::mpv_event_log_message) };
            // SAFETY: its strings are NUL-terminated and live until the next wait.
            unsafe {
                MpvEvent::LogMessage {
                    prefix: text(m.prefix),
                    level: text(m.level),
                    text: text(m.text),
                }
            }
        }
        ffi::MPV_EVENT_START_FILE => MpvEvent::StartFile,
        ffi::MPV_EVENT_END_FILE => {
            // SAFETY: END_FILE carries an mpv_event_end_file.
            let e = unsafe { &*(data as *const ffi::mpv_event_end_file) };
            let reason = match e.reason {
                ffi::MPV_END_FILE_REASON_EOF => EndFileReason::Eof,
                ffi::MPV_END_FILE_REASON_STOP => EndFileReason::Stop,
                ffi::MPV_END_FILE_REASON_QUIT => EndFileReason::Quit,
                ffi::MPV_END_FILE_REASON_ERROR => EndFileReason::Error,
                ffi::MPV_END_FILE_REASON_REDIRECT => EndFileReason::Redirect,
                other => EndFileReason::Other(other),
            };
            MpvEvent::EndFile {
                reason,
                error: e.error,
            }
        }
        ffi::MPV_EVENT_FILE_LOADED => MpvEvent::FileLoaded,
        ffi::MPV_EVENT_IDLE => MpvEvent::Idle,
        ffi::MPV_EVENT_VIDEO_RECONFIG => MpvEvent::VideoReconfig,
        ffi::MPV_EVENT_AUDIO_RECONFIG => MpvEvent::AudioReconfig,
        ffi::MPV_EVENT_SEEK => MpvEvent::Seek,
        ffi::MPV_EVENT_PLAYBACK_RESTART => MpvEvent::PlaybackRestart,
        ffi::MPV_EVENT_PROPERTY_CHANGE => {
            // SAFETY: PROPERTY_CHANGE carries an mpv_event_property whose
            // name is NUL-terminated and whose data matches its format.
            unsafe {
                let p = &*(data as *const ffi::mpv_event_property);
                MpvEvent::PropertyChange {
                    id: raw.reply_userdata,
                    name: text(p.name),
                    value: value(p.format, p.data),
                }
            }
        }
        ffi::MPV_EVENT_COMMAND_REPLY => MpvEvent::CommandReply {
            id: raw.reply_userdata,
            error: raw.error,
        },
        ffi::MPV_EVENT_QUEUE_OVERFLOW => MpvEvent::QueueOverflow,
        other => MpvEvent::Other(other),
    };
    Some(event)
}
