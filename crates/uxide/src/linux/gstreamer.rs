//! Pictures and sounds with GStreamer, which GTK uses too. Everything here runs on the main thread:
//! the app asks for the next picture and for what has happened, and is never called from a thread
//! of GStreamer.

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::ptr::null_mut;

use gtk4::prelude::*;
use gtk4::{gdk, glib};

use super::library::library;

type Object = *mut glib::gobject_ffi::GObject;
type Error = *mut *mut glib::ffi::GError;

library!(Gst, "libgstreamer-1.0.so.0", {
    fn gst_init_check(*mut c_int, *mut *mut *mut c_char, Error) -> c_int;
    fn gst_parse_launch(*const c_char, Error) -> Object;
    fn gst_parse_bin_from_description(*const c_char, c_int, Error) -> Object;
    fn gst_element_set_state(Object, c_int) -> c_int;
    fn gst_element_get_state(Object, *mut c_int, *mut c_int, u64) -> c_int;
    fn gst_element_get_bus(Object) -> Object;
    fn gst_element_query_position(Object, c_int, *mut i64) -> c_int;
    fn gst_element_query_duration(Object, c_int, *mut i64) -> c_int;
    fn gst_element_seek(Object, f64, c_int, c_uint, c_int, i64, c_int, i64) -> c_int;
    fn gst_bin_get_by_name(Object, *const c_char) -> Object;
    fn gst_bus_pop_filtered(Object, c_uint) -> *mut c_void;
    fn gst_message_parse_error(*mut c_void, Error, *mut *mut c_char);
    fn gst_message_parse_buffering(*mut c_void, *mut c_int);
    fn gst_mini_object_unref(*mut c_void);
    fn gst_sample_get_buffer(*mut c_void) -> *mut c_void;
    fn gst_sample_get_caps(*mut c_void) -> *mut c_void;
    fn gst_caps_get_structure(*mut c_void, c_uint) -> *mut c_void;
    fn gst_structure_get_int(*mut c_void, *const c_char, *mut c_int) -> c_int;
    fn gst_buffer_get_size(*mut c_void) -> usize;
    fn gst_buffer_extract(*mut c_void, usize, *mut c_void, usize) -> usize;
});

library!(GstApp, "libgstapp-1.0.so.0", {
    fn gst_app_sink_try_pull_sample(Object, u64) -> *mut c_void;
    fn gst_app_sink_try_pull_preroll(Object, u64) -> *mut c_void;
});

// From the headers of GStreamer 1.0, where they cannot change.
const STATE_NULL: c_int = 1;
const STATE_PAUSED: c_int = 3;
const STATE_PLAYING: c_int = 4;
const FORMAT_TIME: c_int = 3;
const MESSAGE_EOS: c_uint = 1;
const MESSAGE_ERROR: c_uint = 1 << 1;
const MESSAGE_BUFFERING: c_uint = 1 << 5;
const SECOND: f64 = 1e9;

/// The end of a pipeline that [`Pipeline::frame`] takes pictures from.
pub(crate) const FRAMES: &str = "videoconvert ! video/x-raw,format=RGBA ! \
                                 appsink name=frames max-buffers=2 drop=true";

/// One picture of a film or a camera.
pub(crate) struct Picture {
    pub width: i32,
    pub height: i32,
    /// Red, green, blue and alpha for each point.
    pub bytes: glib::Bytes,
}

impl Picture {
    pub(crate) fn texture(&self) -> gdk::MemoryTexture {
        let line = self.bytes.len() / self.height.max(1) as usize;
        gdk::MemoryTexture::new(self.width, self.height, gdk::MemoryFormat::R8g8b8a8, &self.bytes, line)
    }
}

/// Something that plays. It stops when it is dropped.
pub(crate) struct Pipeline {
    gst: &'static Gst,
    element: glib::Object,
    bus: glib::Object,
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.set_state(STATE_NULL);
    }
}

fn start() -> Result<&'static Gst, String> {
    let gst = Gst::get()?;
    // SAFETY: it takes null for the arguments of the program, and does nothing the second time.
    let is_ready = unsafe { (gst.gst_init_check)(null_mut(), null_mut(), null_mut()) } != 0;
    if is_ready { Ok(gst) } else { Err("GStreamer does not start".to_string()) }
}

/// Runs a function that makes an object, or says why it cannot.
fn make(make: impl FnOnce(Error) -> Object) -> Result<glib::Object, String> {
    let mut error = null_mut();
    let object = make(&mut error);
    let mut reason = None;
    if !error.is_null() {
        // SAFETY: the function has made the error for whoever called it.
        let error: glib::Error = unsafe { glib::translate::from_glib_full(error) };
        reason = Some(error.message().to_string());
    }
    if object.is_null() {
        return Err(reason.unwrap_or_else(|| "GStreamer cannot do this".to_string()));
    }
    // SAFETY: a new object is floating, and this takes it.
    let object = unsafe { glib::translate::from_glib_none(object) };
    // It may have left out an element that is not installed, and then nothing would come.
    reason.map_or(Ok(object), Err)
}

/// A part for a property of another element.
pub(crate) fn part(description: &str) -> Result<glib::Object, String> {
    let gst = start()?;
    let text = CString::new(description).map_err(|error| error.to_string())?;
    // SAFETY: the text ends with a zero and lives until the function returns.
    make(|error| unsafe { (gst.gst_parse_bin_from_description)(text.as_ptr(), 1, error) })
}

impl Pipeline {
    /// Makes one from a description like that of `gst-launch-1.0`.
    pub(crate) fn new(description: &str) -> Result<Pipeline, String> {
        let gst = start()?;
        let text = CString::new(description).map_err(|error| error.to_string())?;
        // SAFETY: as in `part`.
        let element = make(|error| unsafe { (gst.gst_parse_launch)(text.as_ptr(), error) })?;
        // SAFETY: `parse_launch` gives a pipeline, which has a bus, and this owns the reference to it.
        let bus = unsafe { glib::translate::from_glib_full((gst.gst_element_get_bus)(element.as_ptr())) };
        Ok(Pipeline { gst, element, bus })
    }

    pub(crate) fn element(&self) -> &glib::Object {
        &self.element
    }

    /// The part with this name.
    pub(crate) fn named(&self, name: &str) -> Option<glib::Object> {
        let name = CString::new(name).ok()?;
        // SAFETY: the element is a bin, and the answer is null or a reference for the caller.
        unsafe { glib::translate::from_glib_full((self.gst.gst_bin_get_by_name)(self.element.as_ptr(), name.as_ptr())) }
    }

    fn set_state(&self, state: c_int) {
        // SAFETY: the element is alive. What goes wrong comes as a message.
        unsafe { (self.gst.gst_element_set_state)(self.element.as_ptr(), state) };
    }

    pub(crate) fn play(&self) {
        self.set_state(STATE_PLAYING);
    }

    pub(crate) fn pause(&self) {
        self.set_state(STATE_PAUSED);
    }

    /// Whether it has done what it was asked for last, such as loading the start of a film.
    pub(crate) fn is_ready(&self) -> bool {
        const LATER: c_int = 2;
        const FAILED: c_int = 0;
        // SAFETY: the element is alive, nobody wants to know the states, and there is no waiting.
        let answer = unsafe { (self.gst.gst_element_get_state)(self.element.as_ptr(), null_mut(), null_mut(), 0) };
        answer != LATER && answer != FAILED
    }

    /// Takes the next message of a kind.
    fn message<T>(&self, kind: c_uint, read: impl FnOnce(*mut c_void) -> T) -> Option<T> {
        // SAFETY: the bus is alive, and the message is ours until it is given back below.
        let message = unsafe { (self.gst.gst_bus_pop_filtered)(self.bus.as_ptr(), kind) };
        if message.is_null() {
            return None;
        }
        let answer = read(message);
        // SAFETY: `read` has kept nothing of it.
        unsafe { (self.gst.gst_mini_object_unref)(message) };
        Some(answer)
    }

    /// What has gone wrong since the last time.
    pub(crate) fn error(&self) -> Option<String> {
        self.message(MESSAGE_ERROR, |message| {
            let mut error = null_mut();
            // SAFETY: it is a message of this kind, and the error is ours.
            let error: glib::Error = unsafe {
                (self.gst.gst_message_parse_error)(message, &mut error, null_mut());
                glib::translate::from_glib_full(error)
            };
            error.message().to_string()
        })
    }

    pub(crate) fn has_ended(&self) -> bool {
        self.message(MESSAGE_EOS, |_| ()).is_some()
    }

    /// How much of what comes next has arrived from the network, from 0 to 100, if that is new.
    pub(crate) fn buffered(&self) -> Option<i32> {
        let next = || {
            self.message(MESSAGE_BUFFERING, |message| {
                let mut percent = 100;
                // SAFETY: it is a message of this kind.
                unsafe { (self.gst.gst_message_parse_buffering)(message, &mut percent) };
                percent
            })
        };
        std::iter::from_fn(next).last()
    }

    fn time(&self, ask: unsafe extern "C" fn(Object, c_int, *mut i64) -> c_int) -> Option<f64> {
        let mut time = 0;
        // SAFETY: the element is alive, and `time` is there for the answer.
        let is_known = unsafe { ask(self.element.as_ptr(), FORMAT_TIME, &mut time) } != 0;
        (is_known && time >= 0).then_some(time as f64 / SECOND)
    }

    /// In seconds from the start.
    pub(crate) fn position(&self) -> Option<f64> {
        self.time(self.gst.gst_element_query_position)
    }

    pub(crate) fn duration(&self) -> Option<f64> {
        self.time(self.gst.gst_element_query_duration)
    }

    /// Goes to a place and plays from there with this speed.
    pub(crate) fn seek(&self, seconds: f64, speed: f64) -> bool {
        // Throw away what is on its way, and be exact.
        const FLAGS: c_uint = 1 | 1 << 1;
        const SET: c_int = 1;
        const KEEP: c_int = 0;
        let place = (seconds * SECOND) as i64;
        // SAFETY: the element is alive, and the numbers are those of the headers.
        unsafe {
            (self.gst.gst_element_seek)(self.element.as_ptr(), speed, FORMAT_TIME, FLAGS, SET, place, KEEP, -1) != 0
        }
    }

    /// The newest picture of a part made with [`FRAMES`], if there is a new one.
    pub(crate) fn frame(&self, frames: &glib::Object) -> Option<Picture> {
        let app = GstApp::get().ok()?;
        // SAFETY: `frames` is an `appsink`, and with no time to wait the answer comes at once.
        let sample = unsafe {
            let sample = (app.gst_app_sink_try_pull_sample)(frames.as_ptr(), 0);
            // A film that has not started has its first picture there.
            if sample.is_null() { (app.gst_app_sink_try_pull_preroll)(frames.as_ptr(), 0) } else { sample }
        };
        if sample.is_null() {
            return None;
        }
        let picture = self.read(sample);
        // SAFETY: the sample was ours, and the bytes are a copy.
        unsafe { (self.gst.gst_mini_object_unref)(sample) };
        picture
    }

    fn read(&self, sample: *mut c_void) -> Option<Picture> {
        let gst = self.gst;
        // SAFETY: the parts of a sample live as long as it, which is until this returns. Each is
        // looked at before it is used.
        unsafe {
            let (buffer, caps) = ((gst.gst_sample_get_buffer)(sample), (gst.gst_sample_get_caps)(sample));
            if buffer.is_null() || caps.is_null() {
                return None;
            }
            let about = (gst.gst_caps_get_structure)(caps, 0);
            let number = |name: &CStr| {
                let mut number = 0;
                ((gst.gst_structure_get_int)(about, name.as_ptr(), &mut number) != 0 && number > 0).then_some(number)
            };
            let (width, height) = (number(c"width")?, number(c"height")?);
            let mut bytes = vec![0u8; (gst.gst_buffer_get_size)(buffer)];
            let copied = (gst.gst_buffer_extract)(buffer, 0, bytes.as_mut_ptr().cast(), bytes.len());
            let is_whole = copied == bytes.len() && copied >= width as usize * height as usize * 4;
            is_whole.then(|| Picture { width, height, bytes: glib::Bytes::from_owned(bytes) })
        }
    }
}
