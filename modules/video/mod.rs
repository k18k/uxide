//! Moving pictures, one frame after the other: from the camera to Rust with [`CameraVideo`], and from Rust to
//! the screen with the element [`VideoFrames`]. For calls and for what else brings its own frames.

// Elsewhere nobody asks for the frames.
#![cfg_attr(not(any(target_os = "ios", target_os = "android")), allow(dead_code))]

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use serde_json::{Value, json};
use uxide_macros::native_module;

use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::tasks::{Reply, reply};
use crate::view::{Appear, Frame, IntoView, Native, Node, Prop, frame_methods, frame_number};

/// One picture in I420: a brightness for each point, and two colors for every four of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    /// `width` by `height` bytes, without gaps between the rows.
    pub y: Vec<u8>,
    /// Half as wide and half as high, rounded up, as is `v`.
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    /// How far it has to be turned to the right to stand upright: 0, 90, 180 or 270 degrees.
    pub rotation: u32,
    /// When it was taken, on a clock that only moves forward.
    pub microseconds: i64,
}

impl VideoFrame {
    fn half(&self) -> (usize, usize) {
        (self.width.div_ceil(2) as usize, self.height.div_ceil(2) as usize)
    }

    fn is_whole(&self) -> bool {
        let (wide, high) = self.half();
        let points = self.width as usize * self.height as usize;
        points > 0 && self.y.len() == points && self.u.len() == wide * high && self.v.len() == wide * high
    }
}

#[derive(Default)]
struct Latest {
    /// Counts the frames, so that nobody draws one twice. 0 is none.
    count: u32,
    frame: Option<Arc<VideoFrame>>,
}

struct Feed {
    id: u32,
    latest: Mutex<Latest>,
}

/// Those that exist, for the elements on the screen.
static FEEDS: Mutex<Option<HashMap<u32, Weak<Feed>>>> = Mutex::new(None);

fn open<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Feed {
    fn drop(&mut self) {
        if let Some(feeds) = open(&FEEDS).as_mut() {
            feeds.remove(&self.id);
        }
    }
}

/// Where frames go in, from any thread, and what [`VideoFrames`] shows. Only the newest one is kept, so a
/// slow screen skips some instead of falling behind. Clones are the same feed.
#[derive(Clone)]
pub struct VideoFeed(Arc<Feed>);

impl PartialEq for VideoFeed {
    fn eq(&self, other: &Self) -> bool {
        self.0.id == other.0.id
    }
}

impl Default for VideoFeed {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoFeed {
    pub fn new() -> Self {
        static LAST: AtomicU32 = AtomicU32::new(0);
        let id = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let feed = Arc::new(Feed { id, latest: Mutex::default() });
        open(&FEEDS).get_or_insert_default().insert(id, Arc::downgrade(&feed));
        Self(feed)
    }

    /// Shows this frame next. One whose rows do not have the size it says is left out.
    pub fn show(&self, frame: VideoFrame) {
        self.share(Arc::new(frame));
    }

    fn share(&self, frame: Arc<VideoFrame>) {
        if frame.is_whole() {
            let mut latest = open(&self.0.latest);
            latest.count = latest.count.wrapping_add(1).max(1);
            latest.frame = Some(frame);
        }
    }

    /// Shows nothing until the next frame, as when somebody has turned off the camera.
    pub fn clear(&self) {
        let mut latest = open(&self.0.latest);
        latest.count = latest.count.wrapping_add(1).max(1);
        latest.frame = None;
    }

    /// The newest frame.
    pub fn latest(&self) -> Option<Arc<VideoFrame>> {
        open(&self.0.latest).frame.clone()
    }
}

fn feed(id: u32) -> Option<Arc<Feed>> {
    open(&FEEDS).as_ref()?.get(&id)?.upgrade()
}

/// The newest frame of a feed as `[count, width, height, rotation]`, if it is not the one with this `count`. Without
/// a picture the width is 0.
fn newer(id: u32, count: u32) -> Option<[u32; 4]> {
    let feed = feed(id)?;
    let latest = open(&feed.latest);
    if latest.count == count {
        return None;
    }
    let size = latest.frame.as_ref().map_or([0; 3], |frame| [frame.width, frame.height, frame.rotation]);
    Some([latest.count, size[0], size[1], size[2]])
}

/// Where a screen wants the brightness, and both colors by turns (NV12), with the bytes from one row to the next.
struct Room<'a> {
    y: &'a mut [u8],
    y_row: usize,
    uv: &'a mut [u8],
    uv_row: usize,
}

/// Writes the newest frame, if it still has this size and there is room for it.
fn write(id: u32, width: u32, height: u32, room: Room) -> bool {
    let Some(frame) = feed(id).and_then(|feed| open(&feed.latest).frame.clone()) else { return false };
    let (wide, high) = frame.half();
    let fits = |bytes: usize, row: usize, used: usize, rows: usize| row >= used && bytes >= row * (rows - 1) + used;
    if (frame.width, frame.height) != (width, height)
        || !fits(room.y.len(), room.y_row, width as usize, height as usize)
        || !fits(room.uv.len(), room.uv_row, wide * 2, high)
    {
        return false;
    }
    let width = width as usize;
    for (from, to) in frame.y.chunks_exact(width).zip(room.y.chunks_mut(room.y_row)) {
        to[..width].copy_from_slice(from);
    }
    let colors = frame.u.chunks_exact(wide).zip(frame.v.chunks_exact(wide));
    for ((u, v), to) in colors.zip(room.uv.chunks_mut(room.uv_row)) {
        by_turns(u, v, to);
    }
    true
}

/// So many colors at a time.
const AT_ONCE: usize = 16;

/// Writes `u` and `v` by turns.
#[inline]
fn mix(u: &[u8; AT_ONCE], v: &[u8; AT_ONCE], to: &mut [u8; AT_ONCE * 2]) {
    // Phones have an instruction for it. Apps are made small, and then the compiler does not find it by itself: one
    // byte after the other takes ten times as long.
    #[cfg(target_arch = "aarch64")]
    // SAFETY: each processor of this kind has it, and the three places are as long as it reads and writes.
    unsafe {
        use std::arch::aarch64::{uint8x16x2_t, vld1q_u8, vst2q_u8};
        vst2q_u8(to.as_mut_ptr(), uint8x16x2_t(vld1q_u8(u.as_ptr()), vld1q_u8(v.as_ptr())));
    }
    #[cfg(not(target_arch = "aarch64"))]
    for at in 0..AT_ONCE {
        to[at * 2] = u[at];
        to[at * 2 + 1] = v[at];
    }
}

/// Takes every second value, beginning with the first.
#[inline]
fn pick(from: &[u8; AT_ONCE * 2], to: &mut [u8; AT_ONCE]) {
    #[cfg(target_arch = "aarch64")]
    // SAFETY: as in `mix`.
    unsafe {
        use std::arch::aarch64::{vld2q_u8, vst1q_u8};
        vst1q_u8(to.as_mut_ptr(), vld2q_u8(from.as_ptr()).0);
    }
    #[cfg(not(target_arch = "aarch64"))]
    for at in 0..AT_ONCE {
        to[at] = from[at * 2];
    }
}

/// Writes two rows into one: the first value of each, then the second of each, and so on.
fn by_turns(u: &[u8], v: &[u8], to: &mut [u8]) {
    let ((us, u), (vs, v)) = (u.as_chunks(), v.as_chunks());
    let (most, rest) = to.split_at_mut(us.len() * AT_ONCE * 2);
    for ((to, u), v) in most.as_chunks_mut().0.iter_mut().zip(us).zip(vs) {
        mix(u, v, to);
    }
    for ((to, u), v) in rest.as_chunks_mut::<2>().0.iter_mut().zip(u).zip(v) {
        *to = [*u, *v];
    }
}

/// Takes the first value of a row and every second one after it.
fn every_second(from: &[u8], to: &mut [u8]) {
    let mut done = 0;
    for (to, from) in to.as_chunks_mut().0.iter_mut().zip(from.as_chunks().0) {
        pick(from, to);
        done += AT_ONCE;
    }
    // The last value has nothing after it, so what is left may be a whole portion of them.
    for (to, from) in to[done..].iter_mut().zip(from[done * 2..].iter().step_by(2)) {
        *to = *from;
    }
}

/// A plane as a camera gives it: `row` bytes from one row to the next, and `step` from one value to the next.
#[derive(Clone, Copy)]
struct Plane<'a> {
    bytes: &'a [u8],
    row: usize,
    step: usize,
}

impl Plane<'_> {
    /// Writes the values without gaps, in place of what was there.
    fn pack(self, wide: usize, high: usize, packed: &mut Vec<u8>) -> Option<()> {
        packed.resize(wide * high, 0);
        for (row, to) in packed.chunks_exact_mut(wide).enumerate() {
            let start = row * self.row;
            let from = self.bytes.get(start..start + (wide - 1) * self.step + 1)?;
            match self.step {
                1 => to.copy_from_slice(from),
                // As most cameras have the colors.
                2 => every_second(from, to),
                step => to.iter_mut().zip(from.iter().step_by(step)).for_each(|(to, from)| *to = *from),
            }
        }
        Some(())
    }
}

type Taken = Arc<dyn Fn(&Arc<VideoFrame>) + Send + Sync>;

/// Who gets the frames of the camera. There is one camera at a time.
static CAMERA: Mutex<Option<(VideoFeed, Option<Taken>)>> = Mutex::new(None);

/// Frames that were given out. Once nobody has one any more, the next picture goes into it: a new place in memory
/// for each of them takes longer than the copy.
static USED: Mutex<Vec<Arc<VideoFrame>>> = Mutex::new(Vec::new());

/// One on the screen, one with the encoder, and one more.
const KEPT: usize = 3;

/// Takes a frame of the camera, on its own thread.
fn taken(size: [u32; 3], microseconds: i64, y: Plane, u: Plane, v: Plane) {
    let Some((feed, run)) = open(&CAMERA).clone() else { return };
    let [width, height, rotation] = size;
    if width == 0 || height == 0 {
        return;
    }
    let (wide, high) = (width.div_ceil(2) as usize, height.div_ceil(2) as usize);
    let free = {
        let mut used = open(&USED);
        let free = used.iter().position(|frame| Arc::strong_count(frame) == 1);
        free.map(|at| used.swap_remove(at))
    };
    // The one that nobody has is taken apart, and its memory is used again.
    let (mut light, mut first, mut second) =
        free.and_then(Arc::into_inner).map(|frame| (frame.y, frame.u, frame.v)).unwrap_or_default();
    let whole = y.pack(width as usize, height as usize, &mut light).is_some()
        && u.pack(wide, high, &mut first).is_some()
        && v.pack(wide, high, &mut second).is_some();
    if !whole {
        return;
    }
    let frame = Arc::new(VideoFrame { width, height, y: light, u: first, v: second, rotation, microseconds });
    {
        let mut used = open(&USED);
        if used.len() < KEPT {
            used.push(frame.clone());
        }
    }
    feed.share(frame.clone());
    if let Some(run) = run {
        run(&frame);
    }
}

#[native_module(ios = "UxideCameraVideo", android = "dev.uxide.CameraVideo")]
trait Camera {
    fn start(front: bool) -> Result<Value, String>;
    fn stop() -> ();
}

thread_local! {
    /// Starts that have no answer yet.
    static STARTING: Cell<u32> = const { Cell::new(0) };
}

/// A camera that runs, known by its feed.
struct Running(VideoFeed);

impl Drop for Running {
    fn drop(&mut self) {
        let mut camera = open(&CAMERA);
        // Another one may have taken its place, such as the one on the back: that one goes on.
        if camera.as_ref().is_none_or(|(feed, _)| *feed != self.0) {
            return;
        }
        *camera = None;
        drop(camera);
        if STARTING.get() == 0 {
            stop();
        }
    }
}

fn stop() {
    open(&USED).clear();
    // The platform may be gone when the app closes.
    if crate::platform::try_platform().is_some() {
        Camera::stop().or(|| ()).run();
    }
}

/// The camera, running. Made by [`CameraVideo::start`]. When nothing holds it any more, it stops.
#[derive(Clone)]
pub struct CameraVideo {
    feed: VideoFeed,
    _running: Rc<Running>,
}

impl PartialEq for CameraVideo {
    fn eq(&self, other: &Self) -> bool {
        self.feed == other.feed
    }
}

impl CameraVideo {
    /// Starts a camera, the one on the side of the screen with `front`, or the only one. It asks for the permission,
    /// and fails with a reason without it, or without a camera. One runs at a time: another start takes its place.
    ///
    /// ```
    /// use uxide::prelude::*;
    /// use uxide::video::{CameraVideo, VideoFrames};
    ///
    /// #[component]
    /// fn Mirror() -> impl IntoView {
    ///     let camera = signal(None::<CameraVideo>);
    ///     spawn(async move { camera.set(CameraVideo::start(true, |_frame| {}).await.ok()) });
    ///     ux! {
    ///         if let Some(camera) = camera.get() {
    ///             VideoFrames { feed: camera.feed(), mirrored: true, grow: 1 }
    ///         }
    ///     }
    /// }
    /// # let app = uxide::headless::Headless::mount(Mirror);
    /// # app.reply_native("Camera.start", serde_json::Value::Null);
    /// # assert_eq!(app.natives(), ["VideoFrames"]);
    /// ```
    ///
    /// `run` gets each frame, on the thread of the camera: hand it to an encoder there. While it runs, the next
    /// frames wait or are left out. iOS wants `NSCameraUsageDescription` under `[ios.info]` in `uxide.toml`.
    pub fn start(front: bool, run: impl Fn(&Arc<VideoFrame>) + Send + Sync + 'static) -> Reply<Result<Self, String>> {
        let feed = VideoFeed::new();
        reply(move |done| {
            let missing = || Err("The camera gives frames on iOS and Android".into());
            STARTING.set(STARTING.get() + 1);
            Camera::start(front).or(missing).then(move |answer| {
                STARTING.set(STARTING.get() - 1);
                // The one before was let go meanwhile, and has left the end to this one.
                if answer.is_err() && STARTING.get() == 0 && open(&CAMERA).is_none() {
                    stop();
                }
                done(answer.map(|_| {
                    let running = Rc::new(Running(feed.clone()));
                    *open(&CAMERA) = Some((feed.clone(), Some(Arc::new(run))));
                    Self { feed, _running: running }
                }));
            });
        })
    }

    /// What it sees, for [`VideoFrames`].
    pub fn feed(&self) -> VideoFeed {
        self.feed.clone()
    }
}

/// Shows the frames of a [`VideoFeed`] as they come. It fills the space it gets, so give it a `height` or
/// `grow`. For a film use [`Video`](crate::Video).
///
/// ```
/// use uxide::prelude::*;
/// use uxide::video::{VideoFeed, VideoFrames};
///
/// #[component]
/// fn Friend(feed: VideoFeed) -> impl IntoView {
///     ux! { VideoFrames { feed: feed, grow: 1, label: "Ola" } }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Friend { feed: VideoFeed::new() } });
/// # assert_eq!(app.natives(), ["VideoFrames"]);
/// ```
#[derive(Default)]
pub struct VideoFrames {
    feed: Option<VideoFeed>,
    mirrored: Prop<bool>,
    whole: bool,
    frame: Frame,
}

impl VideoFrames {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        VideoFrames { feed: None, mirrored: Prop::Static(false), whole: false, frame: Frame::here() }
    }

    /// Where the frames come from.
    pub fn feed(mut self, feed: VideoFeed) -> Self {
        self.feed = Some(feed);
        self
    }

    /// Left and right the other way round, as people know themselves from a mirror.
    pub fn mirrored<M>(mut self, mirrored: impl IntoProp<bool, M>) -> Self {
        self.mirrored = mirrored.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn mirrored_with(mut self, mirrored: impl Fn() -> bool + 'static) -> Self {
        self.mirrored = Prop::Dynamic(Rc::new(mirrored));
        self
    }

    /// Shows all of the picture, with bars beside it. Without this it fills the space and loses its edges.
    pub fn whole(mut self, whole: bool) -> Self {
        self.whole = whole;
        self
    }

    frame_methods!();
}

impl IntoView for VideoFrames {
    #[inline]
    fn into_view(self) -> Node {
        let VideoFrames { feed, mirrored, whole, frame } = self;
        let mut native = Native::new("VideoFrames")
            .swift("UxideVideoFrames")
            .kotlin("dev.uxide.VideoFrames")
            .js("uxide-frames")
            .data_with(move || {
                json!({
                    "feed": feed.as_ref().map_or(0, |feed| feed.0.id),
                    "mirrored": mirrored.current(),
                    "whole": whole,
                })
            });
        native.frame = frame;
        native.into_view()
    }
}

/// What Swift calls, see `uxide.h`.
#[cfg(all(target_os = "ios", not(test)))]
mod ios {
    use super::{Plane, Room, newer, taken, write};

    /// # Safety
    ///
    /// `found` has room for four numbers.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn uxide_video_newer(feed: u32, count: u32, found: *mut u32) -> bool {
        let Some(newest) = newer(feed, count) else { return false };
        // SAFETY: the caller has made room for them.
        unsafe { found.copy_from_nonoverlapping(newest.as_ptr(), newest.len()) };
        true
    }

    /// # Safety
    ///
    /// Both planes have as many bytes as the caller says, and nobody else uses them meanwhile.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn uxide_video_write(
        feed: u32,
        width: u32,
        height: u32,
        y: *mut u8,
        y_row: usize,
        uv: *mut u8,
        uv_row: usize,
    ) -> bool {
        let rows = height as usize;
        // SAFETY: a pixel buffer that Swift holds locked, whose planes are this high.
        let room = unsafe {
            let y = std::slice::from_raw_parts_mut(y, y_row * rows);
            Room { y, y_row, uv: std::slice::from_raw_parts_mut(uv, uv_row * rows.div_ceil(2)), uv_row }
        };
        write(feed, width, height, room)
    }

    /// # Safety
    ///
    /// Both planes have as many bytes as the caller says.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn uxide_video_taken(
        width: u32,
        height: u32,
        microseconds: i64,
        y: *const u8,
        y_row: usize,
        uv: *const u8,
        uv_row: usize,
    ) {
        let rows = height as usize;
        // SAFETY: the picture of the camera, which Swift holds locked.
        let (y, uv) = unsafe {
            let uv = std::slice::from_raw_parts(uv, uv_row * rows.div_ceil(2));
            (std::slice::from_raw_parts(y, y_row * rows), uv)
        };
        let color = |start: usize| Plane { bytes: &uv[start..], row: uv_row, step: 2 };
        taken([width, height, 0], microseconds, Plane { bytes: y, row: y_row, step: 1 }, color(0), color(1));
    }
}

/// What Kotlin calls, from `Bridge`.
#[cfg(target_os = "android")]
pub(crate) mod android {
    use jni::errors::LogErrorAndDefault;
    use jni::objects::{JByteBuffer, JClass, JIntArray};
    use jni::sys::{jboolean, jint, jlong};
    use jni::{Env, EnvUnowned};

    use super::{Plane, Room, newer, taken, write};

    fn place(env: &Env, buffer: &JByteBuffer) -> jni::errors::Result<(*mut u8, usize)> {
        Ok((env.get_direct_buffer_address(buffer)?, env.get_direct_buffer_capacity(buffer)?))
    }

    /// The bytes of a direct buffer.
    ///
    /// # Safety
    ///
    /// Nobody writes into them for as long as the slice is used.
    unsafe fn bytes<'a>(env: &Env, buffer: &'a JByteBuffer) -> jni::errors::Result<&'a [u8]> {
        let (start, count) = place(env, buffer)?;
        // SAFETY: Java keeps a direct buffer in its place for as long as it exists.
        Ok(unsafe { std::slice::from_raw_parts(start, count) })
    }

    /// The same, to write into them.
    ///
    /// # Safety
    ///
    /// Nobody else uses them for as long as the slice is used.
    unsafe fn bytes_mut<'a>(env: &Env, buffer: &'a mut JByteBuffer) -> jni::errors::Result<&'a mut [u8]> {
        let (start, count) = place(env, buffer)?;
        // SAFETY: as above.
        Ok(unsafe { std::slice::from_raw_parts_mut(start, count) })
    }

    pub extern "system" fn newer_frame(
        mut env: EnvUnowned,
        _class: JClass,
        feed: jint,
        count: jint,
        found: JIntArray,
    ) -> jboolean {
        let Some(newest) = newer(feed as u32, count as u32) else { return false };
        env.with_env(|env| -> jni::errors::Result<bool> {
            found.set_region(env, 0, &newest.map(|number| number as jint))?;
            Ok(true)
        })
        .resolve::<LogErrorAndDefault>()
    }

    pub extern "system" fn write_frame(
        mut env: EnvUnowned,
        _class: JClass,
        feed: jint,
        width: jint,
        height: jint,
        mut y: JByteBuffer,
        mut uv: JByteBuffer,
    ) -> jboolean {
        env.with_env(|env| -> jni::errors::Result<bool> {
            let (y_row, uv_row) = (width as usize, (width as usize).div_ceil(2) * 2);
            // SAFETY: two buffers of the element, which waits for this call.
            let room = unsafe { Room { y: bytes_mut(env, &mut y)?, y_row, uv: bytes_mut(env, &mut uv)?, uv_row } };
            Ok(write(feed as u32, width as u32, height as u32, room))
        })
        .resolve::<LogErrorAndDefault>()
    }

    #[allow(clippy::too_many_arguments)]
    pub extern "system" fn frame_taken(
        mut env: EnvUnowned,
        _class: JClass,
        width: jint,
        height: jint,
        rotation: jint,
        nanoseconds: jlong,
        y: JByteBuffer,
        y_row: jint,
        u: JByteBuffer,
        v: JByteBuffer,
        uv_row: jint,
        uv_step: jint,
    ) {
        env.with_env(|env| -> jni::errors::Result<()> {
            // SAFETY: planes of a picture that Kotlin closes after this call. Nobody writes into them.
            let (y, u, v) = unsafe { (bytes(env, &y)?, bytes(env, &u)?, bytes(env, &v)?) };
            let color = |bytes| Plane { bytes, row: uv_row as usize, step: uv_step as usize };
            let size = [width as u32, height as u32, rotation as u32];
            let light = Plane { bytes: y, row: y_row as usize, step: 1 };
            taken(size, nanoseconds / 1000, light, color(u), color(v));
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> VideoFrame {
        let (wide, high) = (width.div_ceil(2) as usize, height.div_ceil(2) as usize);
        VideoFrame {
            width,
            height,
            y: (0..width * height).map(|at| at as u8).collect(),
            u: vec![100; wide * high],
            v: vec![200; wide * high],
            rotation: 90,
            microseconds: 0,
        }
    }

    #[test]
    fn a_screen_gets_the_newest_frame_once_and_with_room_between_the_rows() {
        let feed = VideoFeed::new();
        let id = feed.0.id;
        assert_eq!(newer(id, 0), None);
        feed.show(frame(4, 2));
        feed.show(frame(3, 3));
        let [count, width, height, rotation] = newer(id, 0).unwrap();
        assert_eq!((width, height, rotation), (3, 3, 90));
        assert_eq!(newer(id, count), None);

        let (mut y, mut uv) = (vec![0; 5 * 3], vec![0; 6 * 2]);
        assert!(!write(id, 4, 2, Room { y: &mut y, y_row: 5, uv: &mut uv, uv_row: 6 }));
        assert!(!write(id, 3, 3, Room { y: &mut y[..9], y_row: 5, uv: &mut uv, uv_row: 6 }));
        assert!(write(id, 3, 3, Room { y: &mut y, y_row: 5, uv: &mut uv, uv_row: 6 }));
        assert_eq!(y, [0, 1, 2, 0, 0, 3, 4, 5, 0, 0, 6, 7, 8, 0, 0]);
        assert_eq!(uv, [100, 200, 100, 200, 0, 0, 100, 200, 100, 200, 0, 0]);

        feed.clear();
        assert_eq!(newer(id, count).unwrap()[1], 0);
        drop(feed);
        assert_eq!(newer(id, 0), None);
    }

    #[test]
    fn a_frame_that_is_not_whole_is_left_out() {
        let feed = VideoFeed::new();
        feed.show(VideoFrame { y: vec![0; 3], ..frame(4, 2) });
        assert_eq!(feed.latest(), None);
    }

    #[test]
    fn a_camera_that_takes_the_place_of_another_goes_on() {
        use crate::headless::Headless;
        use crate::prelude::*;
        let app = Headless::mount(|| {
            let camera = signal(None);
            let start = move |front: bool| async move {
                // In two steps: an old one ends when the new one is there.
                let started = super::CameraVideo::start(front, |_| {}).await;
                if let Ok(started) = started {
                    camera.set(Some(started));
                }
            };
            ux! {
                View {
                    Button { on_click: move || spawn(start(true)), "Front" }
                    Button { on_click: move || spawn(start(false)), "Back" }
                    Button { on_click: move || camera.set(None), "Off" }
                }
            }
        });
        let stops = || app.native_calls().iter().filter(|call| call.starts_with("Camera.stop")).count();
        app.click("Front");
        app.reply_native("Camera.start", serde_json::Value::Null);
        app.click("Back");
        app.reply_native("Camera.start", serde_json::Value::Null);
        assert_eq!(stops(), 0);
        app.click("Off");
        assert_eq!(stops(), 1);

        // Let go while the next one still starts: that one is not stopped.
        app.click("Front");
        app.reply_native("Camera.start", serde_json::Value::Null);
        app.click("Back");
        app.click("Off");
        assert_eq!(stops(), 1);
        app.reply_native("Camera.start", serde_json::Value::Null);
        assert_eq!(stops(), 1);
        app.click("Off");
        assert_eq!(stops(), 2);

        // And when it does not start, nothing is left running.
        app.click("Front");
        app.reply_native("Camera.start", serde_json::Value::Null);
        app.click("Back");
        app.click("Off");
        app.fail_native("Camera.start", "no");
        assert_eq!(stops(), 3);
    }

    #[test]
    fn colors_come_apart_and_together_again_at_every_width() {
        for wide in 1..70 {
            let (u, v): (Vec<u8>, Vec<u8>) = (0..wide as u8).map(|at| (at, 200 - at)).unzip();
            let mut both = vec![7; wide * 2 + 3];
            super::by_turns(&u, &v, &mut both);
            assert_eq!(both[wide * 2..], [7; 3], "{wide}");
            let expected: Vec<u8> = (0..wide as u8).flat_map(|at| [at, 200 - at]).collect();
            assert_eq!(both[..wide * 2], expected);
            for (start, color) in [(0, &u), (1, &v)] {
                let mut apart = vec![0; wide];
                super::every_second(&both[start..start + wide * 2 - 1], &mut apart);
                assert_eq!(apart, *color, "{wide}");
            }
        }
    }

    #[test]
    fn colors_of_a_camera_come_apart() {
        let packed = |plane: Plane, wide, high| {
            let mut values = vec![9; 99];
            plane.pack(wide, high, &mut values).map(|()| values)
        };
        let colors = [1, 2, 3, 4, 0, 5, 6, 7, 8];
        let plane = |start: usize| Plane { bytes: &colors[start..], row: 5, step: 2 };
        assert_eq!(packed(plane(0), 2, 2).unwrap(), [1, 3, 5, 7]);
        assert_eq!(packed(plane(1), 2, 2).unwrap(), [2, 4, 6, 8]);
        assert_eq!(packed(plane(1), 2, 3), None);
    }
}
