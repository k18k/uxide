//! What crosses the boundary between a package and its base, in both directions.
//! Everything is data: no view, no closure and no pointer into the other side.
//!
//! A number that the package gives out has its highest bit set, and one of the base has
//! not, so that both can stand in the same lists.

use serde::{Deserialize, Serialize};

/// Raised with every change of the types here. A base runs only packages with its number.
pub const VERSION: u32 = 4;

/// The first number that a package gives out.
#[cfg(target_os = "wasi")]
pub const OF_THE_PACKAGE: u32 = 1 << 31;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Hue {
    /// The place in the list of the named colors.
    Role(u8),
    Custom(String),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Paint {
    pub hue: Hue,
    pub alpha: f64,
}

/// The value of a property.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Scalar {
    Text(String),
    Bool(bool),
    Number(f64),
    Paint(Paint),
    Gradient(Gradient),
    Shapes(Vec<Shape>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gradient {
    /// vertical, horizontal, diagonal, rising, radial
    pub direction: u8,
    pub stops: Vec<(f64, Paint)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Segment {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}

/// One thing on a canvas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Mark {
    Outline {
        segments: Vec<Segment>,
        /// A color or a gradient.
        fill: Option<Box<Scalar>>,
        stroke: Option<(f64, Paint)>,
        dash: f64,
    },
    Label {
        text: String,
        at: (f64, f64),
        size: f64,
        weight: u8,
        font: Option<String>,
        color: Paint,
        align: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub mark: Mark,
    pub opacity: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Fixed(Scalar),
    /// It can change: its number, and what it is now.
    Live(u32, Scalar),
}

/// A signal that both sides have: its number, and what it is now.
pub type Linked<T> = Option<(u32, T)>;

/// What every element has.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Frame {
    pub grow: f64,
    /// width, height, min_width, max_width, opacity, offset_x, offset_y, scale, rotate,
    /// flip, spin, pulse
    pub numbers: [Option<Value>; 12],
    pub label: Option<Value>,
    pub selected: Option<Value>,
    /// The number under which calls of modules name it.
    pub element: Option<u64>,
    pub animate: Option<f64>,
    pub appear: Option<u8>,
    pub disappear: Option<u8>,
}

/// all, then x, y, top, bottom, start, end
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sides(pub f64, pub [Option<f64>; 6]);

/// What makes something that scrolls load again, and whether it does.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scrolls {
    pub refresh: Option<u32>,
    pub refreshing: Option<Value>,
    /// The number in [`Change::Scroll`].
    pub handle: Option<u32>,
    pub stick_to_end: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Holder {
    View,
    Row,
    ScrollView,
    Layers,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub holder: Holder,
    pub padding: Sides,
    pub gap: f64,
    pub corner_radius: f64,
    pub corner_radius_top: Option<f64>,
    pub corner_radius_bottom: Option<f64>,
    pub border: f64,
    pub borders: Sides,
    pub border_color: Option<Value>,
    pub shadow: f64,
    pub wrap: bool,
    pub animate_layout: Option<f64>,
    pub background: Option<Value>,
    pub align: u8,
    pub justify: u8,
    pub on_click: Option<u32>,
    pub on_long_press: Option<u32>,
    pub on_drag: Option<u32>,
    pub on_pinch: Option<u32>,
    pub disabled: Option<Value>,
    pub scrolls: Scrolls,
    pub children: Vec<Element>,
    pub frame: Frame,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Text {
    pub content: Value,
    pub font_size: Option<f64>,
    pub weight: u8,
    pub line_height: Option<f64>,
    pub font: Option<String>,
    pub color: Option<Value>,
    pub align: u8,
    pub max_lines: u32,
    pub max_scale: Option<f64>,
    pub selectable: bool,
    pub frame: Frame,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Input {
    pub value: Linked<String>,
    pub placeholder: String,
    pub secure: bool,
    pub keyboard: u8,
    pub content: Option<u8>,
    pub multiline: bool,
    pub autofocus: bool,
    pub plain: bool,
    pub bare: bool,
    pub font_size: Option<f64>,
    pub weight: u8,
    pub on_submit: Option<u32>,
    /// The number in [`Change::Focus`].
    pub focus: Option<u32>,
    pub focus_changed: u32,
    pub return_key: Option<u8>,
    pub frame: Frame,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Lines {
    None,
    Usual,
    Inset(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct List {
    pub count: Value,
    /// What builds a row, for [`Event::Build`].
    pub row: Option<u32>,
    pub on_select: Option<u32>,
    pub on_swipe: Option<(String, u32)>,
    pub on_move: Option<u32>,
    pub separators: Option<Lines>,
    pub row_padding: Option<f64>,
    pub gap: f64,
    pub scrolls: Scrolls,
    pub frame: Frame,
}

/// An element written in the language of the platform, by its names there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Native {
    pub name: String,
    pub swift: Option<String>,
    pub kotlin: Option<String>,
    pub js: Option<String>,
    pub value: Linked<f64>,
    pub data: Option<Value>,
    pub on_event: Option<u32>,
    pub frame: Frame,
}

/// One of [`Element::Tabs`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    /// What screens are opened from here say in `from`.
    pub place: u32,
    pub title: String,
    pub icon: String,
    pub badge: Option<Value>,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    /// The number in [`Change::Header`], and as in [`Tab`].
    pub place: u32,
    pub title: String,
    pub actions: Vec<Action>,
    pub hide_header: bool,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Element {
    Container(Box<Container>),
    Text(Box<Text>),
    Button {
        label: Value,
        on_click: Option<u32>,
        disabled: Value,
        frame: Frame,
    },
    Input(Box<Input>),
    Image {
        source: Value,
        corner_radius: f64,
        placeholder: Option<Scalar>,
        headers: Vec<(String, String)>,
        alt: String,
        on_load: Option<u32>,
        on_error: Option<u32>,
        frame: Frame,
    },
    Switch(Linked<bool>, Frame),
    Spinner(Frame),
    Icon {
        path: String,
        size: f64,
        stroke: f64,
        color: Option<Value>,
        frame: Frame,
    },
    List(Box<List>),
    Canvas {
        /// The number in [`Change::Set`], with the shapes for the last size.
        shapes: u32,
        /// Hears of a new size.
        size: u32,
        on_hold: Option<u32>,
        frame: Frame,
    },
    Native(Box<Native>),
    /// The tabs, and which of them is selected.
    Tabs(Linked<usize>, Vec<Tab>),
    Stack(Box<Stack>),
    /// A component of the native part of the app, by its name, and what it is given.
    Own(String, Vec<Passed>),
    /// Children that come and go. Its number stands in [`Change::Children`].
    Place(u32, Vec<Element>),
    /// The rows of a `for` with a `key`, by their numbers, for [`Change::Rows`].
    Rows(u32, Vec<(u32, Element)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ScrollWish {
    Start,
    End,
    Offset(f64),
    Row(u64),
}

/// A button in a title bar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub icon: Option<String>,
    pub label: String,
    pub leading: bool,
    pub destructive: bool,
    pub on_click: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub title: String,
    pub message: String,
    pub action: Option<String>,
    pub cancel: Option<String>,
    pub destructive: bool,
    /// What answers [`Event::Done`] if the user agrees. Without it there is one button.
    pub agreed: Option<u32>,
}

/// A color of the theme: light, dark, and how much there is of both.
pub type Tint = (Hue, u32, u32, f64, f64);

/// The colors of a theme in a fixed order, and its font.
pub type Look = (Vec<Tint>, Option<String>);

/// What the system does and answers nothing about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Deed {
    Pop,
    PopToRoot,
    HoldSheet(u64, bool),
    DismissSheet(u64),
    Share(String),
    OpenUrl(String),
    Copy(String),
    Haptic,
    HideKeyboard,
    ForgetPictures,
    OpenSettings,
    /// Opens an address of the app's routes.
    Go(String),
}

/// From the package to the base, in the order in which it happened. They wait until
/// the package has returned, so that nothing calls into it while it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Change {
    /// What stands in a place that the base has asked for.
    Show(u32, Vec<Element>),
    /// A signal that both sides have has a new value.
    Write(u32, Vec<u8>),
    /// Calls a closure of the base with these arguments.
    Invoke(u32, Vec<u8>),
    Set(u32, Scalar),
    Children(u32, Vec<Element>),
    /// All rows in their order, and what is in the new ones.
    Rows(u32, Vec<(u32, Option<Element>)>),
    Focus(u32, bool),
    Scroll(u32, ScrollWish),
    /// The title bar of the screen in this place, or of the first one of a stack.
    Header(u32, String, Vec<Action>),
    /// A screen on top. The number is for [`Event::Build`], and `from` is the screen or
    /// the place that opens it.
    Push {
        title: String,
        builder: u32,
        replaces: bool,
        from: Option<u32>,
    },
    Sheet {
        id: u64,
        builder: u32,
        from: Option<u32>,
    },
    /// A screen over everything, until [`Change::Uncover`].
    Cover {
        id: u64,
        builder: u32,
        from: Option<u32>,
    },
    Uncover(u64),
    Ask(Question),
    Do(Deed),
    /// Answers with [`Event::Done`].
    Timer {
        id: u32,
        milliseconds: u32,
    },
    /// Answers with [`Event::Frame`].
    Frame(u32),
    /// Answers with [`Event::Response`].
    Http {
        id: u32,
        method: String,
        url: String,
        headers: Vec<(String, String)>,
        body: Option<Vec<u8>>,
    },
    /// Answers with [`Event::Answer`]. The arguments are a JSON object.
    Call {
        id: u32,
        module: String,
        swift: String,
        kotlin: String,
        js: String,
        function: String,
        arguments: String,
        events: bool,
    },
    Cancel(u32),
    Theme(Look),
    Mode(u8),
    /// See [`Event::News`].
    News(String),
    /// Asks for [`Event::Returned`] for this screen.
    Returns(u32),
    /// Asks for [`Event::Visited`].
    Visits,
    /// The app in the package has routes. This is the address, and the route of it, that is
    /// shown while no screen is open.
    At(String, String),
    /// What follows belongs to [`Event::Open`], up to [`Change::Opened`].
    Opening,
    /// The address as the app writes it, and its route; nothing for one that it does not have.
    Opened(Option<(String, String)>),
    /// The state of the app, for its next version.
    Saved(String),
    Error(String),
}

/// A property that one side gives to a component of the other. Values are bytes here,
/// because only the two ends know their type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Passed {
    Value(Vec<u8>),
    Signal(u32, Vec<u8>),
    Callback(u32),
}

/// What an event says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Argument {
    Nothing,
    Flag(bool),
    Index(u64),
    Move(u64, u64),
    Drag {
        x: f64,
        y: f64,
        done: bool,
    },
    Pinch {
        scale: f64,
        done: bool,
    },
    Size(f64, f64),
    /// Where a finger rests on a canvas.
    Hold(Option<(f64, f64)>),
    Text(String),
    /// The arguments of a closure that the base was given.
    Given(Vec<u8>),
}

/// What a package has to know before anything of it runs.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Start {
    /// `ios`, `android`, or `headless` in tests.
    pub platform: String,
    /// Another one for each package, and for each new version of one.
    pub place: u32,
    /// What the app has learned so far, as in [`Event::News`].
    pub news: Vec<String>,
    pub name: String,
    pub id: String,
    pub version: String,
    pub build: u32,
    pub variant: Option<String>,
    /// What the version before has said in [`Change::Saved`].
    pub state: Option<String>,
}

/// What every part of an app can read.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Around {
    pub width: f64,
    pub height: f64,
    pub text_scale: f64,
    pub state: u8,
    pub is_keyboard_visible: bool,
    pub mode: u8,
    pub address: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// From the base to the package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    /// The first one.
    Start(Start),
    Around(Around),
    Theme(Look),
    /// Builds a component. It answers with [`Change::Show`] at once.
    Mount {
        id: u32,
        component: String,
        props: Vec<Passed>,
    },
    /// Builds a screen, or a row of a list with the signal for its index.
    Build {
        id: u32,
        builder: u32,
        row: Linked<u64>,
    },
    Unmount(u32),
    Write(u32, Vec<u8>),
    Call(u32, Argument),
    Done(u32),
    Frame(u32, f64),
    Answer(u32, String),
    Response(u32, Result<Response, String>),
    SheetClosed(u64),
    /// Something that every part of the app has to know, as `uxide::boundary` writes it.
    News(String),
    /// The user is back on this screen.
    Returned(u32),
    /// The user sees another screen.
    Visited {
        address: String,
        route: String,
        title: String,
        is_sheet: bool,
        is_return: bool,
    },
    /// Opens an address of the app's routes.
    Open(String),
    /// New code comes. Only a package for development answers, with [`Change::Saved`].
    Save,
    /// Everything of the version before is there again.
    Resumed,
}

/// What the package needs at once, while it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Wanted {
    Now,
    Timestamp,
    Locale,
    LocalTime(Option<f64>),
    /// The text, its size, weight and font.
    TextSize(String, f64, u8, Option<String>),
    Env(String),
    Asset(String),
    HasModule(String),
    /// Whether nothing lies over the screen with this number.
    OnTop(u32),
    Load(String),
    /// Written when this returns, so that it is there also if the app closes right after.
    Save(String, Option<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Nothing,
    Number(f64),
    Text(Option<String>),
    /// Width, height above the line of the letters, height.
    Size(f64, f64, f64),
}

pub use super::wire::{read, write};

#[cfg(test)]
mod tests {
    use super::VERSION;

    /// An app in a store reads what a later package writes. When this fails, raise
    /// `VERSION` if it is the same as in the last release, and write down the new number:
    /// apps with another version are then not offered the patch.
    #[test]
    fn whoever_changes_the_protocol_raises_its_version() {
        let (code, _) = include_str!("protocol.rs").split_once("#[cfg(test)]").unwrap();
        let says_something = |line: &&str| !line.trim_start().starts_with("//") && !line.trim().is_empty();
        let code = code.lines().filter(says_something).flat_map(str::bytes).filter(|byte| !byte.is_ascii_whitespace());
        let add = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        let hash = code.fold(0xcbf2_9ce4_8422_2325, add);
        assert_eq!((VERSION, format!("{hash:016x}").as_str()), (4, "8f2fd09f05acee1a"));
    }
}
