//! A test flight's window kept out of the way of whoever is at the Mac. Godot makes itself the front application as it
//! starts (its own `activateIgnoringOtherApps:`, whatever it was launched with: `open -g` too), so a test's window came
//! up over what was being typed in, many times an hour. A test (`--test=` among the arguments) hides the application
//! instead (NSApplication's `hide:`): macOS gives the front back to the application that had it, and the window is
//! seen again only by switching to Godot. A hidden window isn't drawn by macOS, so main.gd also tells Godot of an
//! output besides the window (see its _ready()): the flight is drawn and timed all the same.

use godot::prelude::*;

/// Whether this run is a test flight to hide (main.gd's `--test=<script>`, without `--show`: a test to be watched)
pub fn is_test() -> bool {
    std::env::args().any(|a| a.starts_with("--test=")) && !std::env::args().any(|a| a == "--show")
}

/// The application hidden (macOS; nothing elsewhere). On Godot's main thread only.
pub fn hide_app() {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{c_char, c_void};
        #[link(name = "objc")]
        unsafe extern "C" {
            fn objc_getClass(name: *const c_char) -> *mut c_void;
            fn sel_registerName(name: *const c_char) -> *mut c_void;
            fn objc_msgSend();
        }
        // SAFETY: the Objective-C runtime's own calls, on the main thread (AppKit's): [NSApplication
        // sharedApplication] and [app hide:nil], each sent through objc_msgSend cast to the message's own signature
        // (as the runtime asks); AppKit is loaded (Godot made the application before any extension's stage)
        unsafe {
            let class = objc_getClass(c"NSApplication".as_ptr());
            if class.is_null() {
                return;
            }
            let shared: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let app = shared(class, sel_registerName(c"sharedApplication".as_ptr()));
            if app.is_null() {
                return;
            }
            let hide: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            hide(app, sel_registerName(c"hide:".as_ptr()), std::ptr::null_mut());
        }
    }
}

/// For main.gd: `ErWindow.hide_app()`
#[derive(GodotClass)]
#[class(base = Object, no_init)]
pub struct ErWindow {}

#[godot_api]
impl ErWindow {
    /// The application hidden, its window with it (a test flight's: see the module)
    #[func]
    fn hide_app() {
        hide_app();
    }
}
