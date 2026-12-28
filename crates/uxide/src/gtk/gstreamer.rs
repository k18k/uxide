//! Pictures and sounds with GStreamer, which GTK uses too. Everything here runs on the main thread:
//! the app asks for the next picture and for what has happened, and is never called from a thread
//! of GStreamer.

use std::cell::RefCell;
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
    fn gst_element_send_event(Object, *mut c_void) -> c_int;
    fn gst_event_new_eos() -> *mut c_void;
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

/// The beginning of a `GstMessage`, whose fields are public and stay as they are in 1.x.
#[repr(C)]
struct Message {
    kind_of_object: usize,
    count: c_int,
    lock: c_int,
    flags: c_uint,
    copy: *const c_void,
    dispose: *const c_void,
    free: *const c_void,
    number: c_uint,
    data: *const c_void,
    kind: c_uint,
}

/// What has happened and nobody has asked for yet.
#[derive(Default)]
struct News {
    error: Option<String>,
    has_ended: bool,
    buffered: Option<i32>,
}

/// Something that plays or records. It stops when it is dropped.
pub(crate) struct Pipeline {
    gst: &'static Gst,
    element: glib::Object,
    bus: glib::Object,
    news: RefCell<News>,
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

/// What is called like this in a part that has others in it.
pub(crate) fn named(inside: &glib::Object, name: &str) -> Option<glib::Object> {
    let (gst, name) = (Gst::get().ok()?, CString::new(name).ok()?);
    // SAFETY: the element is a bin, and the answer is null or a reference for the caller.
    unsafe { glib::translate::from_glib_full((gst.gst_bin_get_by_name)(inside.as_ptr(), name.as_ptr())) }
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
        Ok(Pipeline { gst, element, bus, news: RefCell::default() })
    }

    pub(crate) fn element(&self) -> &glib::Object {
        &self.element
    }

    /// The part with this name.
    pub(crate) fn named(&self, name: &str) -> Option<glib::Object> {
        named(&self.element, name)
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

    /// Lets a recording come to its end, so that its file is whole. [`Pipeline::has_ended`] says when.
    pub(crate) fn finish(&self) {
        // SAFETY: the pipeline takes the new event.
        unsafe { (self.gst.gst_element_send_event)(self.element.as_ptr(), (self.gst.gst_event_new_eos)()) };
    }

    /// Reads all messages at once: to ask for one kind would throw the others away.
    fn news(&self) -> std::cell::RefMut<'_, News> {
        let mut news = self.news.borrow_mut();
        loop {
            const KINDS: c_uint = MESSAGE_EOS | MESSAGE_ERROR | MESSAGE_BUFFERING;
            // SAFETY: the bus is alive, and the message is ours until it is given back below.
            let message = unsafe { (self.gst.gst_bus_pop_filtered)(self.bus.as_ptr(), KINDS) };
            if message.is_null() {
                return news;
            }
            // SAFETY: a message begins like this, and each kind is read with the function for it. The
            // error is ours, and nothing else is kept.
            unsafe {
                match (*message.cast::<Message>()).kind {
                    MESSAGE_ERROR => {
                        let mut error = null_mut();
                        (self.gst.gst_message_parse_error)(message, &mut error, null_mut());
                        let error: glib::Error = glib::translate::from_glib_full(error);
                        // The first one is the reason for the others.
                        news.error.get_or_insert_with(|| error.message().to_string());
                    }
                    MESSAGE_BUFFERING => {
                        let mut percent = 100;
                        (self.gst.gst_message_parse_buffering)(message, &mut percent);
                        news.buffered = Some(percent);
                    }
                    _ => news.has_ended = true,
                }
                (self.gst.gst_mini_object_unref)(message);
            }
        }
    }

    /// What has gone wrong since the last time.
    pub(crate) fn error(&self) -> Option<String> {
        self.news().error.take()
    }

    pub(crate) fn has_ended(&self) -> bool {
        std::mem::take(&mut self.news().has_ended)
    }

    /// How much of what comes next has arrived from the network, from 0 to 100, if that is new.
    pub(crate) fn buffered(&self) -> Option<i32> {
        self.news().buffered.take()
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

/// A text in quotes, for a description.
pub(crate) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}
