//! A libmpv player core: options, commands, properties, events.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::fmt;
use std::ptr::{self, NonNull};
use std::sync::{Arc, Mutex};

use crate::error::MpvError;
use crate::ffi;
use crate::mpv_event::{MpvEvent, PropertyKind, convert};
use crate::mpv_library::MpvLibrary;

/// Callback run from any libmpv thread.
type Callback = Box<dyn Fn() + Send + Sync>;

/// One mpv core (`mpv_handle`), destroyed on drop.
pub struct Mpv {
    lib: Arc<MpvLibrary>,
    ctx: NonNull<ffi::mpv_handle>,
    /// Kept alive until the core is destroyed, which stops all callbacks.
    wakeup: Mutex<Option<Box<Callback>>>,
    /// `mpv_wait_event` must not run concurrently with itself.
    event_lock: Mutex<()>,
}

// SAFETY: client.h: "all functions are thread-safe" except where noted;
// the one exception used here, mpv_wait_event, is serialised by `event_lock`.
unsafe impl Send for Mpv {}
// SAFETY: see `Send` above; no method hands out the raw handle mutably.
unsafe impl Sync for Mpv {}

impl fmt::Debug for Mpv {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mpv").field("lib", &self.lib).finish()
    }
}

fn cstring(s: &str) -> Result<CString, MpvError> {
    CString::new(s).map_err(|_| MpvError::Nul(s.to_owned()))
}

unsafe extern "C" fn wakeup_trampoline(data: *mut c_void) {
    // SAFETY: `data` is the `Box<Callback>` registered by
    // `set_wakeup_callback`; it lives until the core is destroyed.
    let callback = unsafe { &*(data as *const Callback) };
    callback();
}

impl Mpv {
    /// Creates an uninitialised core: set options, then [`Mpv::initialize`].
    pub fn create(lib: Arc<MpvLibrary>) -> Result<Self, MpvError> {
        // SAFETY: mpv_create takes no arguments; NULL means failure.
        let ctx = NonNull::new(unsafe { lib.raw().mpv_create() }).ok_or(MpvError::Create)?;
        Ok(Self {
            lib,
            ctx,
            wakeup: Mutex::new(None),
            event_lock: Mutex::new(()),
        })
    }

    pub fn library(&self) -> &Arc<MpvLibrary> {
        &self.lib
    }

    pub(crate) fn raw_handle(&self) -> *mut ffi::mpv_handle {
        self.ctx.as_ptr()
    }

    /// Sets an option before initialisation (`--name=value`).
    pub fn set_option(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let (n, v) = (cstring(name)?, cstring(value)?);
        // SAFETY: valid handle and NUL-terminated strings for the call.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_set_option_string(self.raw_handle(), n.as_ptr(), v.as_ptr())
        };
        self.lib.check(code, || format!("option {name}={value}"))
    }

    pub fn initialize(&self) -> Result<(), MpvError> {
        // SAFETY: valid, not yet initialised handle.
        let code = unsafe { self.lib.raw().mpv_initialize(self.raw_handle()) };
        self.lib.check(code, || "mpv_initialize".to_owned())
    }

    /// Runs a command synchronously, for example `["loadfile", path]`.
    pub fn command(&self, args: &[&str]) -> Result<(), MpvError> {
        let owned = args
            .iter()
            .map(|a| cstring(a))
            .collect::<Result<Vec<_>, _>>()?;
        let mut ptrs: Vec<*const c_char> = owned.iter().map(|a| a.as_ptr()).collect();
        ptrs.push(ptr::null());
        // SAFETY: NULL-terminated array of valid C strings that outlive the call.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_command(self.raw_handle(), ptrs.as_mut_ptr())
        };
        self.lib.check(code, || format!("command {args:?}"))
    }

    pub fn set_property_string(&self, name: &str, value: &str) -> Result<(), MpvError> {
        let (n, v) = (cstring(name)?, cstring(value)?);
        // SAFETY: valid handle and NUL-terminated strings for the call.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_set_property_string(self.raw_handle(), n.as_ptr(), v.as_ptr())
        };
        self.lib.check(code, || format!("set {name}={value}"))
    }

    pub fn set_property_flag(&self, name: &str, value: bool) -> Result<(), MpvError> {
        let mut v: c_int = value.into();
        self.set_raw(name, ffi::MPV_FORMAT_FLAG, (&raw mut v).cast())
    }

    pub fn set_property_double(&self, name: &str, value: f64) -> Result<(), MpvError> {
        let mut v = value;
        self.set_raw(name, ffi::MPV_FORMAT_DOUBLE, (&raw mut v).cast())
    }

    fn set_raw(
        &self,
        name: &str,
        format: ffi::mpv_format,
        data: *mut c_void,
    ) -> Result<(), MpvError> {
        let n = cstring(name)?;
        // SAFETY: `data` points to a live value of the C type of `format`.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_set_property(self.raw_handle(), n.as_ptr(), format, data)
        };
        self.lib.check(code, || format!("set {name}"))
    }

    fn get_raw(
        &self,
        name: &str,
        format: ffi::mpv_format,
        data: *mut c_void,
    ) -> Result<(), MpvError> {
        let n = cstring(name)?;
        // SAFETY: `data` points to writable storage of the C type of `format`.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_get_property(self.raw_handle(), n.as_ptr(), format, data)
        };
        self.lib.check(code, || format!("get {name}"))
    }

    /// A property as a string (node properties as JSON).
    pub fn get_property_string(&self, name: &str) -> Result<String, MpvError> {
        let mut out: *mut c_char = ptr::null_mut();
        self.get_raw(name, ffi::MPV_FORMAT_STRING, (&raw mut out).cast())?;
        if out.is_null() {
            return Ok(String::new());
        }
        // SAFETY: on success mpv stored a NUL-terminated string it allocated;
        // it is copied, then released with mpv_free exactly once.
        unsafe {
            let text = CStr::from_ptr(out).to_string_lossy().into_owned();
            self.lib.raw().mpv_free(out.cast());
            Ok(text)
        }
    }

    pub fn get_property_double(&self, name: &str) -> Result<f64, MpvError> {
        let mut v = 0.0f64;
        self.get_raw(name, ffi::MPV_FORMAT_DOUBLE, (&raw mut v).cast())?;
        Ok(v)
    }

    pub fn get_property_int(&self, name: &str) -> Result<i64, MpvError> {
        let mut v = 0i64;
        self.get_raw(name, ffi::MPV_FORMAT_INT64, (&raw mut v).cast())?;
        Ok(v)
    }

    pub fn get_property_flag(&self, name: &str) -> Result<bool, MpvError> {
        let mut v: c_int = 0;
        self.get_raw(name, ffi::MPV_FORMAT_FLAG, (&raw mut v).cast())?;
        Ok(v != 0)
    }

    /// Reports changes of `name` as [`MpvEvent::PropertyChange`] with `id`.
    pub fn observe_property(
        &self,
        id: u64,
        name: &str,
        kind: PropertyKind,
    ) -> Result<(), MpvError> {
        let n = cstring(name)?;
        // SAFETY: valid handle; mpv copies the name.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_observe_property(self.raw_handle(), id, n.as_ptr(), kind.format())
        };
        self.lib.check(code, || format!("observe {name}"))
    }

    /// Receives log messages at `level` (`"info"`, `"warn"`, ...) as events.
    pub fn request_log_messages(&self, level: &str) -> Result<(), MpvError> {
        let l = cstring(level)?;
        // SAFETY: valid handle and NUL-terminated level name.
        let code = unsafe {
            self.lib
                .raw()
                .mpv_request_log_messages(self.raw_handle(), l.as_ptr())
        };
        self.lib.check(code, || format!("log level {level}"))
    }

    /// Next event, waiting up to `timeout` seconds (0: poll); `None` if none.
    pub fn wait_event(&self, timeout: f64) -> Option<MpvEvent> {
        let _guard = self.event_lock.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: valid handle; calls are serialised by `event_lock` and the
        // returned event is copied before the lock is released.
        unsafe {
            let raw = self.lib.raw().mpv_wait_event(self.raw_handle(), timeout);
            raw.as_ref().and_then(|r| convert(r))
        }
    }

    /// Installs the callback mpv runs (on any thread) when events are queued.
    /// It may be installed once; it must not call back into this core.
    pub fn set_wakeup_callback(
        &self,
        callback: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), MpvError> {
        let mut slot = self.wakeup.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_some() {
            return Err(MpvError::CallbackSet);
        }
        let boxed: Box<Callback> = Box::new(Box::new(callback));
        let data = (&*boxed as *const Callback).cast_mut().cast::<c_void>();
        // SAFETY: `data` stays valid while the box is in `self.wakeup`, which
        // is only dropped after mpv_terminate_destroy stops all callbacks.
        unsafe {
            self.lib.raw().mpv_set_wakeup_callback(
                self.raw_handle(),
                Some(wakeup_trampoline),
                data,
            );
        }
        *slot = Some(boxed);
        Ok(())
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and used for the last time; render
        // contexts hold an `Arc<Mpv>`, so they are already freed.
        unsafe { self.lib.raw().mpv_terminate_destroy(self.raw_handle()) };
        // The wakeup box is dropped with `self` after this point.
    }
}
