//! The libmpv OpenGL render API: mpv draws its video into a framebuffer of
//! the caller's current GL context.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::fmt;
use std::ptr::{self, NonNull};
use std::sync::Arc;

use crate::error::MpvError;
use crate::ffi;
use crate::mpv_handle::Mpv;

/// Resolves a GL function name to its address (NULL when unknown); called
/// on the GL thread while the context is current.
pub type ProcAddressFn = dyn Fn(&CStr) -> *const c_void;

type UpdateCallback = Box<dyn Fn() + Send + Sync>;

/// An OpenGL render context bound to one [`Mpv`] core. Not `Send`: every
/// call must happen on the thread whose GL context it was created with.
pub struct RenderContext {
    ctx: NonNull<ffi::mpv_render_context>,
    /// Freed before the core: the context holds a strong reference.
    mpv: Arc<Mpv>,
    /// Kept alive until the context is freed.
    _proc_address: Box<Box<ProcAddressFn>>,
    update: Option<Box<UpdateCallback>>,
}

impl fmt::Debug for RenderContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderContext").finish_non_exhaustive()
    }
}

unsafe extern "C" fn proc_address_trampoline(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    // SAFETY: `ctx` is the `Box<ProcAddressFn>` owned by the render context
    // being created; `name` is a NUL-terminated function name from mpv.
    unsafe {
        let resolve = &*(ctx as *const Box<ProcAddressFn>);
        resolve(CStr::from_ptr(name)).cast_mut()
    }
}

unsafe extern "C" fn update_trampoline(ctx: *mut c_void) {
    // SAFETY: `ctx` is the `Box<UpdateCallback>` owned by the render context;
    // it is dropped only after mpv_render_context_free.
    let callback = unsafe { &*(ctx as *const UpdateCallback) };
    callback();
}

fn param(kind: ffi::mpv_render_param_type, data: *mut c_void) -> ffi::mpv_render_param {
    ffi::mpv_render_param { type_: kind, data }
}

impl RenderContext {
    /// Creates an OpenGL render context. The GL context must be current.
    pub fn new_opengl(
        mpv: Arc<Mpv>,
        get_proc_address: Box<ProcAddressFn>,
    ) -> Result<Self, MpvError> {
        let proc_address: Box<Box<ProcAddressFn>> = Box::new(get_proc_address);
        let mut init = ffi::mpv_opengl_init_params {
            get_proc_address: Some(proc_address_trampoline),
            get_proc_address_ctx: (&*proc_address as *const Box<ProcAddressFn>)
                .cast_mut()
                .cast(),
        };
        let api = ffi::MPV_RENDER_API_TYPE_OPENGL
            .as_ptr()
            .cast_mut()
            .cast::<c_void>();
        let mut params = [
            param(ffi::MPV_RENDER_PARAM_API_TYPE, api),
            param(
                ffi::MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
                (&raw mut init).cast(),
            ),
            param(ffi::MPV_RENDER_PARAM_INVALID, ptr::null_mut()),
        ];
        let mut out: *mut ffi::mpv_render_context = ptr::null_mut();
        let lib = mpv.library().clone();
        // SAFETY: params is an INVALID-terminated list whose pointers (API
        // name, init params, resolver box) outlive the call; the caller made
        // the GL context current.
        let code = unsafe {
            lib.raw()
                .mpv_render_context_create(&raw mut out, mpv.raw_handle(), params.as_mut_ptr())
        };
        lib.check(code, || "mpv_render_context_create".to_owned())?;
        let ctx = NonNull::new(out).ok_or_else(|| MpvError::Api {
            context: "mpv_render_context_create".to_owned(),
            code: 0,
            message: "returned no context".to_owned(),
        })?;
        Ok(Self {
            ctx,
            mpv,
            _proc_address: proc_address,
            update: None,
        })
    }

    /// Installs the callback mpv runs (on any thread) when a new frame is
    /// ready; it should only wake the GL thread. Installed once.
    pub fn set_update_callback(
        &mut self,
        callback: impl Fn() + Send + Sync + 'static,
    ) -> Result<(), MpvError> {
        if self.update.is_some() {
            return Err(MpvError::CallbackSet);
        }
        let boxed: Box<UpdateCallback> = Box::new(Box::new(callback));
        let data = (&*boxed as *const UpdateCallback)
            .cast_mut()
            .cast::<c_void>();
        // SAFETY: `data` lives in `self.update` until after the context is freed.
        unsafe {
            self.mpv
                .library()
                .raw()
                .mpv_render_context_set_update_callback(
                    self.ctx.as_ptr(),
                    Some(update_trampoline),
                    data,
                );
        }
        self.update = Some(boxed);
        Ok(())
    }

    /// True when mpv has a new frame to render.
    pub fn update(&self) -> bool {
        // SAFETY: valid context, called on its GL thread.
        let flags = unsafe {
            self.mpv
                .library()
                .raw()
                .mpv_render_context_update(self.ctx.as_ptr())
        };
        flags & ffi::MPV_RENDER_UPDATE_FRAME as u64 != 0
    }

    /// Renders the current video frame into framebuffer `fbo` (0: the
    /// default framebuffer) of `width` x `height` pixels. Never waits for the
    /// frame's display time (mpv's default would hold the UI thread to the
    /// video frame rate); the caller presents at the display's rate.
    pub fn render(&self, fbo: i32, width: i32, height: i32, flip_y: bool) -> Result<(), MpvError> {
        let mut target = ffi::mpv_opengl_fbo {
            fbo,
            w: width,
            h: height,
            internal_format: 0,
        };
        let mut flip: c_int = flip_y.into();
        let mut block: c_int = 0;
        let mut params = [
            param(ffi::MPV_RENDER_PARAM_OPENGL_FBO, (&raw mut target).cast()),
            param(ffi::MPV_RENDER_PARAM_FLIP_Y, (&raw mut flip).cast()),
            param(
                ffi::MPV_RENDER_PARAM_BLOCK_FOR_TARGET_TIME,
                (&raw mut block).cast(),
            ),
            param(ffi::MPV_RENDER_PARAM_INVALID, ptr::null_mut()),
        ];
        let lib = self.mpv.library();
        // SAFETY: INVALID-terminated params pointing at locals that outlive
        // the call; the context's GL context is current on this thread.
        let code = unsafe {
            lib.raw()
                .mpv_render_context_render(self.ctx.as_ptr(), params.as_mut_ptr())
        };
        lib.check(code, || "mpv_render_context_render".to_owned())
    }

    /// Tells mpv a frame was presented (after the buffer swap).
    pub fn report_swap(&self) {
        // SAFETY: valid context, called on its GL thread.
        unsafe {
            self.mpv
                .library()
                .raw()
                .mpv_render_context_report_swap(self.ctx.as_ptr())
        };
    }
}

impl Drop for RenderContext {
    fn drop(&mut self) {
        // SAFETY: valid context freed once, on its GL thread; afterwards mpv
        // no longer calls the update callback, so the boxes may drop.
        unsafe {
            self.mpv
                .library()
                .raw()
                .mpv_render_context_free(self.ctx.as_ptr())
        };
    }
}
