//! macOS "open document" delivery to the running application.
//!
//! Finder, `open -a` and a double click send the app an Apple event that
//! AppKit turns into `-[NSApplicationDelegate application:openURLs:]`.
//! winit installs its own application delegate and does not implement that
//! method, so this module adds it to the delegate's class at run time. The
//! delegate object itself is left untouched, which winit needs to find it.
//!
//! Only compiled for macOS. Call [`install`] on the main thread after the
//! winit event loop has been created (that is when winit sets the delegate)
//! and before the loop runs.

use std::ffi::CStr;
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::OnceLock;

use objc2::ffi;
use objc2::runtime::{AnyClass, AnyObject, Bool, Sel};
use objc2::{msg_send, sel};

/// Receives the file paths of one open request, on the main thread.
pub type OpenCallback = Box<dyn Fn(Vec<PathBuf>) + Send + Sync>;

/// The callback, set once by [`install`]; the Objective-C method reads it.
static CALLBACK: OnceLock<OpenCallback> = OnceLock::new();

/// Why the open-documents hook could not be installed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OpenUrlsError {
    #[error("the hook was already installed")]
    AlreadyInstalled,
    #[error("NSApplication is not available")]
    NoApplication,
    #[error("NSApplication has no delegate; create the winit event loop first")]
    NoDelegate,
    #[error("the application delegate class already has a different application:openURLs:")]
    MethodExists,
}

/// Makes the application's delegate handle `application:openURLs:` by
/// calling `callback` with the file paths of each open request (the Apple
/// event delivered at launch or while running).
///
/// Installs once per process: a second call fails with
/// [`OpenUrlsError::AlreadyInstalled`]. Paths that are not `file:` URLs are dropped.
pub fn install(callback: OpenCallback) -> Result<(), OpenUrlsError> {
    type OpenUrlsFn = unsafe extern "C" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject);
    let class = delegate_class()?;
    // The callback is stored before the method is added, so the method can
    // never run without it.
    CALLBACK
        .set(callback)
        .map_err(|_| OpenUrlsError::AlreadyInstalled)?;
    let method: OpenUrlsFn = open_urls_method;
    // SAFETY: `IMP` is an untyped function pointer. The runtime calls the method
    // with the `v@:@@` signature passed to `class_addMethod` below, which is the
    // signature of `OpenUrlsFn`; the transmute only changes the static type.
    let imp = unsafe { std::mem::transmute::<OpenUrlsFn, unsafe extern "C" fn()>(method) };
    // SAFETY: `class` is the live class of the application delegate (classes are
    // never freed), the selector is registered by `sel!`, and the type encoding is
    // a static NUL-terminated string.
    let added = unsafe {
        ffi::class_addMethod(
            class,
            sel!(application:openURLs:).as_ptr(),
            Some(imp),
            c"v@:@@".as_ptr(),
        )
    };
    if Bool::from_raw(added).as_bool() {
        Ok(())
    } else {
        Err(OpenUrlsError::MethodExists)
    }
}

/// The class of the application's delegate (winit's delegate), which
/// `application:openURLs:` is added to.
fn delegate_class() -> Result<*mut ffi::objc_class, OpenUrlsError> {
    let app_class = AnyClass::get("NSApplication").ok_or(OpenUrlsError::NoApplication)?;
    // SAFETY: `NSApplication` responds to `sharedApplication` and returns the
    // process-wide instance (the caller calls this on the main thread).
    let app: *mut AnyObject = unsafe { msg_send![app_class, sharedApplication] };
    if app.is_null() {
        return Err(OpenUrlsError::NoApplication);
    }
    // SAFETY: `app` is a valid NSApplication; `delegate` returns nil or an object the
    // application retains, so the pointer is valid for the call below.
    let delegate: *mut AnyObject = unsafe { msg_send![app, delegate] };
    if delegate.is_null() {
        return Err(OpenUrlsError::NoDelegate);
    }
    // SAFETY: `delegate` is non-null and live (see above). `object_getClass` returns
    // its class, which is never deallocated.
    let class = unsafe { ffi::object_getClass(delegate.cast()) };
    if class.is_null() {
        return Err(OpenUrlsError::NoDelegate);
    }
    Ok(class.cast_mut())
}

/// The Objective-C method `-application:openURLs:`. It never unwinds into
/// the Objective-C caller: a panic is caught and reported on stderr.
unsafe extern "C" fn open_urls_method(
    _this: *mut AnyObject,
    _cmd: Sel,
    _app: *mut AnyObject,
    urls: *mut AnyObject,
) {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let paths = paths_from_urls(urls);
        if let Some(callback) = CALLBACK.get() {
            callback(paths);
        }
    }));
    if outcome.is_err() {
        eprintln!("open-file handler panicked; the request was ignored");
    }
}

/// File paths of an `NSArray<NSURL>`. Non-file URLs and nil entries are skipped.
fn paths_from_urls(urls: *mut AnyObject) -> Vec<PathBuf> {
    if urls.is_null() {
        return Vec::new();
    }
    // SAFETY: AppKit passes an NSArray (never freed during the call) for `urls`.
    let count: usize = unsafe { msg_send![urls, count] };
    let mut paths = Vec::with_capacity(count);
    for index in 0..count {
        // SAFETY: `index` is below `count`, so `objectAtIndex:` returns an element
        // (nil only for a nil element, which is checked).
        let url: *mut AnyObject = unsafe { msg_send![urls, objectAtIndex: index] };
        if url.is_null() {
            continue;
        }
        // SAFETY: `url` is an NSURL; `isFileURL` takes no arguments and returns BOOL.
        let is_file: bool = unsafe { msg_send![url, isFileURL] };
        if !is_file {
            continue;
        }
        // SAFETY: an NSURL responds to `path`, which returns an NSString or nil.
        let path: *mut AnyObject = unsafe { msg_send![url, path] };
        if let Some(text) = nsstring_to_string(path) {
            paths.push(PathBuf::from(text));
        }
    }
    paths
}

/// UTF-8 text of an NSString (`None` for nil).
fn nsstring_to_string(string: *mut AnyObject) -> Option<String> {
    if string.is_null() {
        return None;
    }
    // SAFETY: `string` is a non-nil NSString; `UTF8String` returns a NUL-terminated
    // buffer owned by the string, valid while the string is alive (it is retained
    // by the URL for the duration of this call).
    let utf8: *const c_char = unsafe { msg_send![string, UTF8String] };
    if utf8.is_null() {
        return None;
    }
    // SAFETY: `utf8` is NUL-terminated and valid as described above; it is copied
    // into an owned String before the NSString can be released.
    Some(
        unsafe { CStr::from_ptr(utf8) }
            .to_string_lossy()
            .into_owned(),
    )
}
