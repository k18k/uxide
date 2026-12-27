//! What crosses the boundary between a package and its base, in both directions.
//! Everything is data: no view, no closure and no pointer into the other side.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Raised with every change of the types here. A base runs only packages with its number.
pub const VERSION: u32 = 2;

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
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Fixed(Scalar),
    /// It can change: its number, and what it is now.
    Live(u32, Scalar),
}

/// What every element has.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Frame {
    pub grow: f64,
    pub width: Option<Value>,
    pub height: Option<Value>,
    pub opacity: Option<Value>,
    pub label: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Container {
    pub is_row: bool,
    pub padding: f64,
    /// x, y, top, bottom, start, end
    pub sides: [Option<f64>; 6],
    pub gap: f64,
    pub corner_radius: f64,
    pub border: f64,
    pub background: Option<Value>,
    pub align: u8,
    pub justify: u8,
    pub on_click: Option<u32>,
    pub disabled: Option<Value>,
    pub children: Vec<Element>,
    pub frame: Frame,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Element {
    Container(Box<Container>),
    Text {
        content: Value,
        font_size: Option<f64>,
        weight: u8,
        color: Option<Value>,
        align: u8,
        max_lines: u32,
        frame: Frame,
    },
    Button {
        label: Value,
        on_click: Option<u32>,
        disabled: Value,
        frame: Frame,
    },
    /// Children that come and go. Its number stands in [`Change::Children`].
    Place(u32, Vec<Element>),
}

/// From the package to the base, in the order in which it happened. They wait until
/// the package has returned, so that nothing calls into it while it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Change {
    /// What a component shows that the base has mounted.
    Show(u32, Vec<Element>),
    /// A signal of the base has a new value.
    Write(u32, Vec<u8>),
    /// Calls a closure of the base.
    Invoke(u32),
    Set(u32, Scalar),
    Children(u32, Vec<Element>),
    /// Answers with [`Event::Done`].
    Timer {
        id: u32,
        milliseconds: u32,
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
    },
    Error(String),
}

/// A property that the base gives to a component of a package. Values are bytes here,
/// because only the two ends know their type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Passed {
    Value(Vec<u8>),
    Signal(u32, Vec<u8>),
    Callback(u32),
}

/// From the base to the package.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Event {
    Mount {
        id: u32,
        component: String,
        props: Vec<Passed>,
    },
    Unmount(u32),
    /// A signal that a component was given has a new value.
    Write(u32, Vec<u8>),
    Click(u32),
    Done(u32),
    Answer(u32, String),
}

/// What the package needs at once, while it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Question {
    Now,
    Timestamp,
    Locale,
    Load(String),
    /// Written when this returns, so that it is there also if the app closes right after.
    Save(String, Option<String>),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Reply {
    Nothing,
    Number(f64),
    Text(Option<String>),
}

pub fn write(value: &impl Serialize) -> Vec<u8> {
    postcard::to_stdvec(value).expect("the types here can always be written")
}

pub fn read<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    postcard::from_bytes(bytes).map_err(|error| error.to_string())
}
