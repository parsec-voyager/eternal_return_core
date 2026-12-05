//! Syphon out (macOS): a viewport's picture handed each frame to a Syphon server, the frame sharing of the Mac's video
//! apps (Resolume, VDMX, OBS and the like list it by name), so a VJ can mix the flight. Godot's own Metal texture, the
//! one the viewport is drawn into, is published as it is: Syphon copies it on the GPU into an IOSurface its clients
//! read, nothing through the CPU.
//! - The texture: RenderingServer.texture_get_native_handle() of the viewport's texture is its id<MTLTexture> on Godot's
//!   Metal driver (Godot's docs name only GLuint and VkImage; checked here: ErSyphon.probe()); its size is read from
//!   the texture itself, the render target's (a window's content scale in viewport mode draws at that size, whatever the
//!   window's). It's RGBA8Unorm and the right way up (its first row the picture's top, as Metal's are): Syphon draws it
//!   into its BGRA8 surface with its shader (a plain copy is only for BGRA8), 0.2 ms of the GPU's frame at 1080p on an
//!   M1, and its clients get the same pixels as Godot's own picture of the viewport.
//! - The device and the queue: RenderingDevice.get_driver_resource() LOGICAL_DEVICE (its MTLDevice) and COMMAND_QUEUE
//!   (its MTLCommandQueue).
//! - When: on RenderingServer.frame_post_draw, after the frame's commands were submitted to that queue (end_frame); the
//!   copy is a command buffer of the same queue, so Metal runs it after them: it reads the finished picture, and the
//!   next frame's drawing, submitted after it, can't overwrite it first.
//! - While publishing, the server is one of Godot's outputs (DisplayServer.register_additional_output(), Godot's way to
//!   keep drawing while none of its windows can be drawn, a minimized one), so the clients' picture doesn't stop with
//!   the window's. (A hidden window, the tests', kept drawing without it all the same: tests/syphon_out.gd
//!   --own-output --no-syphon.)
//!
//! Syphon.framework is built by tools/fetch_syphon.sh into the folder of this dylib (bin/; an exported app's
//! Contents/Frameworks, where Godot puts the dylib too) and loaded from there when a server starts: nothing links
//! against it, so the extension builds and runs without it, and elsewhere than macOS (the Quest) ErSyphon starts
//! nothing. Objective-C is sent through the runtime's objc_msgSend, as window.rs does: a handful of messages.

use godot::classes::rendering_device::DriverResource;
use godot::classes::{DisplayServer, INode, Node, RenderingServer, Viewport};
use godot::prelude::*;
#[cfg(not(target_os = "macos"))]
use elsewhere::{Server, describe};
#[cfg(target_os = "macos")]
use mac::{Server, describe};
use std::time::Instant;

/// For a scene: `var syphon := ErSyphon.new(); add_child(syphon); syphon.start("Eternal Return", get_viewport())`
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct ErSyphon {
    base: Base<Node>,
    viewport: Option<Gd<Viewport>>,
    server: Option<Server>,
    /// Frames published, the CPU time publishing took and the GPU time of its copies (ms, summed: the means in stats())
    frames: i64,
    cpu_ms: f64,
    gpu_ms: f64,
    gpu_frames: i64,
    /// Why the last start or publish failed ("" if it didn't)
    failed: String,
    /// The texture the last server published, described (kept once it's stopped, for stats())
    texture: String,
}

#[godot_api]
impl INode for ErSyphon {
    /// Stopped with the scene it's in (its clients see it go, Godot's output let go)
    fn exit_tree(&mut self) {
        self.stop();
    }
}

#[godot_api]
impl ErSyphon {
    /// A Syphon server of that name started, publishing `viewport`'s picture after every frame; false if it couldn't
    /// (not macOS, no Syphon.framework beside the extension, not the Metal driver: stats()'s "failed" says which)
    #[func]
    fn start(&mut self, name: GString, viewport: Gd<Viewport>) -> bool {
        self.stop();
        match start_server(&name.to_string()) {
            Ok(server) => {
                self.server = Some(server);
                self.viewport = Some(viewport);
                (self.frames, self.cpu_ms, self.gpu_ms, self.gpu_frames) = (0, 0.0, 0.0, 0);
                let callable = self.to_gd().callable("publish");
                RenderingServer::singleton().connect("frame_post_draw", &callable);
                DisplayServer::singleton().register_additional_output(&self.to_gd());
                self.failed.clear();
                true
            }
            Err(why) => {
                godot_warn!("ErSyphon: {why}");
                self.failed = why;
                false
            }
        }
    }

    /// The server stopped (its clients see it go)
    #[func]
    fn stop(&mut self) {
        let callable = self.to_gd().callable("publish");
        let mut rs = RenderingServer::singleton();
        if rs.is_connected("frame_post_draw", &callable) {
            rs.disconnect("frame_post_draw", &callable);
            DisplayServer::singleton().unregister_additional_output(&self.to_gd());
        }
        if let Some(server) = self.server.take() {
            self.texture = server.texture.clone();
        }
        self.viewport = None;
    }

    /// The viewport's picture published (on frame_post_draw)
    #[func]
    fn publish(&mut self) {
        let Some(viewport) = &self.viewport else { return };
        let Some(texture) = viewport.get_texture() else { return };
        let Some(server) = &mut self.server else { return };
        // (with no one reading, nothing is copied: the server is in the other apps' lists all the same, and the
        // first frame after one starts reading goes out)
        if !server.has_clients() {
            return;
        }
        let started = Instant::now();
        let handle = RenderingServer::singleton().texture_get_native_handle(texture.get_rid());
        match server.publish(handle) {
            Ok(gpu) => {
                self.frames += 1;
                self.cpu_ms += 1000.0 * started.elapsed().as_secs_f64();
                if let Some(gpu) = gpu {
                    self.gpu_ms += gpu;
                    self.gpu_frames += 1;
                }
            }
            Err(why) => {
                if self.failed != why {
                    godot_warn!("ErSyphon: {why}");
                }
                self.failed = why;
            }
        }
    }

    /// Frames published, the mean CPU and GPU ms a frame (the GPU's from the copy's command buffer, which Metal starts
    /// while the frame it copies is still being drawn: that wait's too, some 2 ms, the copy itself 0.2 to 0.4), whether
    /// a client is there, the texture last published (its class, pixel format, size) and why it failed if it did
    #[func]
    fn stats(&self) -> VarDictionary {
        let mut out = VarDictionary::new();
        out.set("frames", self.frames);
        out.set("cpu_ms", self.cpu_ms / self.frames.max(1) as f64);
        out.set("gpu_ms", self.gpu_ms / self.gpu_frames.max(1) as f64);
        out.set("failed", &GString::from(self.failed.as_str()));
        out.set("clients", self.server.as_ref().is_some_and(|server| server.has_clients()));
        let texture = self.server.as_ref().map_or(&self.texture, |server| &server.texture);
        out.set("texture", &GString::from(texture.as_str()));
        out
    }

    /// What Godot hands out for a viewport on this driver: the driver, the device, the queue and the viewport's
    /// texture as the Objective-C runtime sees them (a check: Godot's docs don't say what Metal gives)
    #[func]
    fn probe(viewport: Gd<Viewport>) -> GString {
        let rs = RenderingServer::singleton();
        let mut out = format!("driver {}", rs.get_current_rendering_driver_name());
        if let Some(rd) = rs.get_rendering_device() {
            let device = rd.get_driver_resource(DriverResource::LOGICAL_DEVICE, Rid::Invalid, 0);
            let queue = rd.get_driver_resource(DriverResource::COMMAND_QUEUE, Rid::Invalid, 0);
            out += &format!("; device: {}; queue: {}", describe(device), describe(queue));
            if let Some(texture) = viewport.get_texture() {
                let native = rs.texture_get_native_handle(texture.get_rid());
                let rd_rid = rs.texture_get_rd_texture(texture.get_rid());
                let through_rd = rd.get_driver_resource(DriverResource::TEXTURE, rd_rid, 0);
                out += &format!(
                    "; texture_get_native_handle: {}; texture_get_rd_texture + get_driver_resource(TEXTURE): {}",
                    describe(native),
                    if through_rd == native { "the same".to_string() } else { describe(through_rd) }
                );
            }
        }
        GString::from(out.as_str())
    }
}

/// A server on Godot's Metal device and queue, if this is Godot's Metal driver
fn start_server(name: &str) -> Result<Server, String> {
    let rs = RenderingServer::singleton();
    let driver = rs.get_current_rendering_driver_name().to_string();
    if driver != "metal" {
        return Err(format!("the {driver} driver: Syphon out needs Godot's Metal driver (macOS)"));
    }
    let rd = rs.get_rendering_device().ok_or("no RenderingDevice (the Compatibility renderer?)")?;
    let device = rd.get_driver_resource(DriverResource::LOGICAL_DEVICE, Rid::Invalid, 0);
    let queue = rd.get_driver_resource(DriverResource::COMMAND_QUEUE, Rid::Invalid, 0);
    Server::start(name, device, queue)
}

/// No Syphon elsewhere than macOS (the Quest): nothing starts (start_server() turns any driver but Metal down first)
#[cfg(not(target_os = "macos"))]
mod elsewhere {
    pub struct Server {
        pub texture: String,
    }

    impl Server {
        pub fn start(_name: &str, _device: u64, _queue: u64) -> Result<Server, String> {
            Err("Syphon is macOS's".into())
        }

        pub fn publish(&mut self, _texture: u64) -> Result<Option<f64>, String> {
            Err("Syphon is macOS's".into())
        }

        pub fn has_clients(&self) -> bool {
            false
        }
    }

    pub fn describe(handle: u64) -> String {
        format!("{handle:#x}")
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::OnceLock;

    pub type Id = *mut c_void;
    type Sel = *mut c_void;

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Sel;
        fn objc_msgSend();
        fn object_getClassName(object: Id) -> *const c_char;
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
        fn objc_retain(object: Id) -> Id;
        fn objc_release(object: Id);
    }

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
        fn dlerror() -> *const c_char;
        fn dladdr(address: *const c_void, info: *mut DlInfo) -> i32;
    }

    #[repr(C)]
    struct DlInfo {
        fname: *const c_char,
        fbase: *mut c_void,
        sname: *const c_char,
        saddr: *mut c_void,
    }

    const RTLD_NOW: i32 = 0x2;
    const RTLD_LOCAL: i32 = 0x4;

    /// NSRect, as Syphon's publishFrameTexture: takes it (by value: four doubles)
    #[repr(C)]
    struct NsRect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    }

    /// A message sent through objc_msgSend cast to its own signature (as the runtime asks):
    /// `send!(ReturnType; receiver, "selector:with:", argument => Type, ...)`
    macro_rules! send {
        ($ret:ty; $receiver:expr, $selector:literal $(, $arg:expr => $t:ty)*) => {{
            let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $ret =
                std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            f($receiver, sel_registerName(concat!($selector, "\0").as_ptr().cast()) $(, $arg)*)
        }};
    }

    /// Syphon.framework loaded from beside this dylib (once; the error kept if it isn't there)
    fn load_syphon() -> Result<(), String> {
        static LOADED: OnceLock<Result<(), String>> = OnceLock::new();
        LOADED
            .get_or_init(|| {
                let mut info = DlInfo {
                    fname: std::ptr::null(),
                    fbase: std::ptr::null_mut(),
                    sname: std::ptr::null(),
                    saddr: std::ptr::null_mut(),
                };
                // SAFETY: dladdr of a function of this image fills `info` with its path (a C string dyld keeps)
                let ours = unsafe {
                    if dladdr(load_syphon as *const c_void, &mut info) == 0 || info.fname.is_null() {
                        return Err("this dylib's own path not found (dladdr)".to_string());
                    }
                    CStr::from_ptr(info.fname).to_string_lossy().into_owned()
                };
                let folder = std::path::Path::new(&ours).parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let path = folder.join("Syphon.framework/Syphon");
                let c_path = CString::new(path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
                // SAFETY: dlopen of a framework's binary (Syphon: its Objective-C classes register as it loads)
                unsafe {
                    if dlopen(c_path.as_ptr(), RTLD_NOW | RTLD_LOCAL).is_null() {
                        let why = dlerror();
                        let why = if why.is_null() { String::new() } else { CStr::from_ptr(why).to_string_lossy().into_owned() };
                        return Err(format!(
                            "Syphon.framework not loaded from {} (tools/fetch_syphon.sh builds it): {why}",
                            path.display()
                        ));
                    }
                }
                Ok(())
            })
            .clone()
    }

    /// An Objective-C object as a line: its class, and for a texture its pixel format, size and how it's kept, for a
    /// device its name, for a queue whether it makes Metal 3 command buffers
    pub fn describe(handle: u64) -> String {
        let object = handle as Id;
        if object.is_null() {
            return "nothing (0)".into();
        }
        // SAFETY: an object Godot's Metal driver handed out (get_driver_resource, texture_get_native_handle): its class
        // asked first, and only the messages of what it says it is sent
        unsafe {
            let class = CStr::from_ptr(object_getClassName(object)).to_string_lossy().into_owned();
            let responds = |selector: &CStr| -> bool {
                send!(i8; object, "respondsToSelector:", sel_registerName(selector.as_ptr()) => Sel) != 0
            };
            let mut out = class;
            if responds(c"pixelFormat") && responds(c"width") {
                let format = send!(usize; object, "pixelFormat");
                let width = send!(usize; object, "width");
                let height = send!(usize; object, "height");
                let usage = send!(usize; object, "usage");
                let storage = send!(usize; object, "storageMode");
                let samples = send!(usize; object, "sampleCount");
                let framebuffer_only = send!(i8; object, "isFramebufferOnly") != 0;
                let iosurface = send!(Id; object, "iosurface");
                out += &format!(
                    " {width}x{height}, pixel format {format} ({}), usage {usage:#x}, storage mode {storage}, \
                     {samples} sample(s), framebuffer only {framebuffer_only}, IOSurface {}",
                    pixel_format_name(format),
                    if iosurface.is_null() { "none" } else { "yes" }
                );
            } else if responds(c"newCommandQueue") {
                let name = send!(Id; object, "name");
                let name = send!(*const c_char; name, "UTF8String");
                out += &format!(" \"{}\"", CStr::from_ptr(name).to_string_lossy());
            } else {
                out += &format!(", makes Metal 3 command buffers (commandBuffer): {}", responds(c"commandBuffer"));
            }
            out
        }
    }

    fn pixel_format_name(format: usize) -> &'static str {
        match format {
            70 => "RGBA8Unorm",
            71 => "RGBA8Unorm_sRGB",
            80 => "BGRA8Unorm",
            81 => "BGRA8Unorm_sRGB",
            90 => "RGB10A2Unorm",
            115 => "RGBA16Float",
            125 => "RGBA32Float",
            _ => "other",
        }
    }

    /// A SyphonMetalServer publishing on Godot's own queue
    pub struct Server {
        server: Id,
        queue: Id,
        /// The last frame's command buffer, kept to read its GPU time once it's done
        last: Id,
        /// The texture last published, described (describe())
        pub texture: String,
        texture_handle: u64,
    }

    impl Server {
        pub fn start(name: &str, device: u64, queue: u64) -> Result<Server, String> {
            load_syphon()?;
            let (device, queue) = (device as Id, queue as Id);
            if device.is_null() || queue.is_null() {
                return Err("Godot's Metal device or queue not handed out (get_driver_resource)".into());
            }
            // SAFETY: the runtime's own calls on Godot's main thread: the queue checked for the message before it's
            // relied on; SyphonMetalServer's documented initializer (+1: released in drop), the name an NSString
            // made and let go in this pool (the server copies it)
            unsafe {
                if send!(i8; queue, "respondsToSelector:", sel_registerName(c"commandBuffer".as_ptr()) => Sel) == 0 {
                    return Err(format!(
                        "Godot's queue ({}) makes no Metal 3 command buffers for Syphon",
                        CStr::from_ptr(object_getClassName(queue)).to_string_lossy()
                    ));
                }
                let class = objc_getClass(c"SyphonMetalServer".as_ptr());
                if class.is_null() {
                    return Err("no SyphonMetalServer class in the loaded Syphon.framework".into());
                }
                let pool = objc_autoreleasePoolPush();
                let c_name = CString::new(name).unwrap_or_default();
                let ns_name = send!(Id; objc_getClass(c"NSString".as_ptr()), "stringWithUTF8String:",
                    c_name.as_ptr() => *const c_char);
                let allocated = send!(Id; class, "alloc");
                let server = send!(Id; allocated, "initWithName:device:options:", ns_name => Id, device => Id,
                    std::ptr::null_mut() => Id);
                objc_autoreleasePoolPop(pool);
                if server.is_null() {
                    return Err("SyphonMetalServer didn't start (its shaders didn't compile?)".into());
                }
                Ok(Server {
                    server,
                    queue: objc_retain(queue),
                    last: std::ptr::null_mut(),
                    texture: String::new(),
                    texture_handle: 0,
                })
            }
        }

        /// The texture (an id<MTLTexture>) published whole, its copy on a command buffer of Godot's queue; the GPU
        /// time of the last frame's copy (ms) if it's done by now
        pub fn publish(&mut self, texture: u64) -> Result<Option<f64>, String> {
            let texture = texture as Id;
            if texture.is_null() {
                return Err("the viewport's texture has no native handle".into());
            }
            if texture as u64 != self.texture_handle {
                // (a new render target: the window resized, the content scale changed)
                self.texture = describe(texture as u64);
                self.texture_handle = texture as u64;
                if !self.texture.contains(" pixel format ") {
                    return Err(format!("the viewport's native handle isn't a Metal texture: {}", self.texture));
                }
            }
            // SAFETY: Metal's and Syphon's documented messages on Godot's main thread: the texture checked to be one
            // above (its class kept until it changes); the command buffer autoreleased in this pool, retained as
            // `last` until the next frame reads its times
            unsafe {
                let mut gpu = None;
                if !self.last.is_null() {
                    // (MTLCommandBufferStatusCompleted)
                    if send!(usize; self.last, "status") == 4 {
                        let start = send!(f64; self.last, "GPUStartTime");
                        let end = send!(f64; self.last, "GPUEndTime");
                        gpu = Some(1000.0 * (end - start));
                    }
                    objc_release(self.last);
                    self.last = std::ptr::null_mut();
                }
                let pool = objc_autoreleasePoolPush();
                let width = send!(usize; texture, "width");
                let height = send!(usize; texture, "height");
                let buffer = send!(Id; self.queue, "commandBuffer");
                if buffer.is_null() {
                    objc_autoreleasePoolPop(pool);
                    return Err("no command buffer from Godot's queue".into());
                }
                let region = NsRect { x: 0.0, y: 0.0, width: width as f64, height: height as f64 };
                send!((); self.server, "publishFrameTexture:onCommandBuffer:imageRegion:flipped:", texture => Id,
                    buffer => Id, region => NsRect, 0 => i8);
                send!((); buffer, "commit");
                self.last = objc_retain(buffer);
                objc_autoreleasePoolPop(pool);
                Ok(gpu)
            }
        }

        pub fn has_clients(&self) -> bool {
            // SAFETY: SyphonServerBase's hasClients (a BOOL), on the server this owns
            unsafe { send!(i8; self.server, "hasClients") != 0 }
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            // SAFETY: the server stopped (its retirement announced) and every object this retained let go once
            unsafe {
                send!((); self.server, "stop");
                objc_release(self.server);
                objc_release(self.queue);
                if !self.last.is_null() {
                    objc_release(self.last);
                }
            }
        }
    }
}
