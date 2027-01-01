//! The controls of a form or a settings screen, as each platform has them.
//!
//! ```
//! use uxide::prelude::*;
//!
//! #[component]
//! fn Settings() -> impl IntoView {
//!     let (volume, news) = (signal(0.5), signal(true));
//!     let country = signal("pl".to_string());
//!     let size = signal(16);
//!     let countries = [("pl".to_string(), "Poland"), ("de".to_string(), "Germany")];
//!     ux! {
//!         View {
//!             gap: 16,
//!             Slider { value: volume, label: "Volume" }
//!             Select { value: country, options: countries, label: "Country" }
//!             Segments { value: size, options: [(14, "Small"), (16, "Medium"), (20, "Large")], label: "Text size" }
//!             Checkbox { value: news, "Send me news" }
//!             ProgressBar { value: move || volume.get(), label: "Loudness" }
//!         }
//!     }
//! }
//!
//! let app = uxide::headless::Headless::mount(Settings);
//! app.slide("Volume", 0.25);
//! app.choose("Germany");
//! app.choose("Large");
//! app.click("Send me news");
//! assert_eq!(app.native_data("Slider").unwrap()["value"], 0.25);
//! assert_eq!(app.native_data("Select").unwrap()["picked"], 1);
//! assert_eq!(app.native_data("Checkbox").unwrap()["checked"], false);
//! ```

use std::rc::Rc;

use uxv::{Json, json};

use crate::context::handler_with;
use crate::module::ElementRef;
use crate::prop::IntoProp;
use crate::reactive::Signal;
use crate::view::{Appear, Frame, IntoView, Native, Node, Prop, frame_methods, frame_number, wish};

#[cfg(uxide_gtk)]
#[path = "gtk/mod.rs"]
mod native;
#[cfg(uxide_windows)]
#[path = "windows/mod.rs"]
mod native;

/// What one of the controls for choosing shows now.
#[cfg(any(uxide_gtk, uxide_windows))]
struct Choice {
    titles: Vec<String>,
    picked: Option<usize>,
    disabled: bool,
}

/// What a slider shows now.
#[cfg(any(uxide_gtk, uxide_windows))]
struct Range {
    value: f64,
    min: f64,
    max: f64,
    disabled: bool,
}

/// What a control asks for what it shows; inside an effect it hears of changes.
#[cfg(any(uxide_gtk, uxide_windows))]
type Now<T> = Rc<dyn Fn() -> T>;
/// Runs with what the user has picked.
#[cfg(any(uxide_gtk, uxide_windows))]
type Told<T> = Rc<dyn Fn(T)>;
/// Runs with the number, and whether the user has let go.
#[cfg(any(uxide_gtk, uxide_windows))]
type Moved = Rc<dyn Fn(f64, bool)>;
/// Returns the text, whether it is on, and whether it is disabled.
#[cfg(any(uxide_gtk, uxide_windows))]
type Checked = Now<(String, bool, bool)>;

/// The colors that Android needs to draw a control. iOS and browsers have the
/// theme at hand.
#[cfg(target_os = "android")]
pub(crate) fn colors() -> Json<'static> {
    use crate::Color;
    let color = |color| crate::android::argb(color) as i64;
    json!({
        "accent": color(Color::Accent),
        "onAccent": color(Color::OnAccent),
        "text": color(Color::Text),
        "secondary": color(Color::SecondaryText),
        "surface": color(Color::Surface),
        "background": color(Color::Background),
        "separator": color(Color::Separator),
    })
}

#[cfg(not(target_os = "android"))]
pub(crate) fn colors() -> Json<'static> {
    Json::Null
}

fn is(disabled: Option<&Prop<bool>>) -> bool {
    disabled.is_some_and(Prop::current)
}

macro_rules! disabled {
    () => {
        /// Whether the user cannot change it now.
        pub fn disabled<M>(mut self, disabled: impl IntoProp<bool, M>) -> Self {
            self.disabled = Some(disabled.into_prop());
            self
        }

        #[doc(hidden)]
        pub fn disabled_with(mut self, disabled: impl Fn() -> bool + 'static) -> Self {
            self.disabled = Some(Prop::Dynamic(Rc::new(disabled)));
            self
        }
    };
}

/// A number that the user sets by sliding: a volume, a price, a place in a song.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Price(most: Signal<f64>) -> impl IntoView {
///     ux! {
///         View {
///             Text { "Up to {most} zł" }
///             Slider { value: most, min: 0, max: 500, step: 10, label: "Highest price" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Price { most: signal(100.0) } });
/// # app.slide("Highest price", 252.0);
/// # assert_eq!(app.texts(), ["Up to 250 zł"]);
/// ```
#[derive(Default)]
pub struct Slider {
    value: Option<Signal<f64>>,
    range: Option<(Prop<f64>, Prop<f64>)>,
    step: f64,
    disabled: Option<Prop<bool>>,
    on_release: Option<Rc<dyn Fn(f64)>>,
    frame: Frame,
}

impl Slider {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Slider { frame: Frame::here(), ..Self::default() }
    }

    /// The number, both ways.
    pub fn value(mut self, value: Signal<f64>) -> Self {
        self.value = Some(value);
        self
    }

    fn range(&mut self) -> &mut (Prop<f64>, Prop<f64>) {
        self.range.get_or_insert((Prop::Static(0.0), Prop::Static(1.0)))
    }

    /// The number at the start; 0 by default.
    pub fn min<M>(mut self, min: impl IntoProp<f64, M>) -> Self {
        self.range().0 = min.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn min_with<N: Into<f64>>(mut self, min: impl Fn() -> N + 'static) -> Self {
        self.range().0 = Prop::Dynamic(Rc::new(move || min().into()));
        self
    }

    /// The number at the end; 1 by default.
    pub fn max<M>(mut self, max: impl IntoProp<f64, M>) -> Self {
        self.range().1 = max.into_prop();
        self
    }

    #[doc(hidden)]
    pub fn max_with<N: Into<f64>>(mut self, max: impl Fn() -> N + 'static) -> Self {
        self.range().1 = Prop::Dynamic(Rc::new(move || max().into()));
        self
    }

    /// Only whole steps of this size, from `min` on. Without it every number.
    pub fn step(mut self, step: impl Into<f64>) -> Self {
        self.step = step.into();
        self
    }

    /// Runs when the finger lets go, for what is too much work while it moves,
    /// such as asking a server.
    #[track_caller]
    pub fn on_release(mut self, run: impl Fn(f64) + 'static) -> Self {
        self.on_release = Some(Rc::new(handler_with("on_release", run)));
        self
    }

    disabled!();
    frame_methods!();
}

/// The nearest number that the slider can have.
fn on_step(value: f64, min: f64, max: f64, step: f64) -> f64 {
    let value = if step > 0.0 { min + ((value - min) / step).round() * step } else { value };
    // Without the noise of 0.1 + 0.2.
    let value = if step > 0.0 { (value * 1e9).round() / 1e9 } else { value };
    value.clamp(min, max.max(min))
}

impl IntoView for Slider {
    fn into_view(mut self) -> Node {
        let (min, max) = std::mem::replace(self.range(), (Prop::Static(0.0), Prop::Static(1.0)));
        let Slider { value, step, disabled, on_release, frame, .. } = self;
        let (low, high) = (min.clone(), max.clone());
        #[cfg(any(uxide_gtk, uxide_windows))]
        let widget = {
            let (least, most, disabled) = (min.clone(), max.clone(), disabled.clone());
            let now = move || {
                let (min, max) = (least.current(), most.current());
                let value = value.map_or(min, |value| value.get());
                Range { value, min, max, disabled: is(disabled.as_ref()) }
            };
            let (low, high, on_release) = (min.clone(), max.clone(), on_release.clone());
            let moved = move |moved: f64, released: bool| {
                let moved = on_step(moved, low.current(), high.current(), step);
                if let Some(value) = value.filter(|value| value.get_untracked() != moved) {
                    value.set(moved);
                }
                if let Some(run) = on_release.as_ref().filter(|_| released) {
                    run(moved);
                }
            };
            let (now, moved): (Now<_>, Moved) = (Rc::new(now), Rc::new(moved));
            move || native::slider(step, now.clone(), moved.clone())
        };
        let mut native = Native::new("Slider")
            .swift("UxideSlider")
            .kotlin("dev.uxide.SliderView")
            .js("uxide-slider")
            .data_with(move || {
                let (min, max) = (min.current(), max.current());
                let value = value.map_or(min, |value| value.get());
                json!({
                    "value": value, "min": min, "max": max.max(min), "step": step,
                    "disabled": is(disabled.as_ref()), "colors": colors(),
                })
            })
            // `value` while the finger moves, and `released` when it lets go.
            .on_event(move |event: Json<'static>| {
                let released = event["released"].as_number::<f64>();
                let Some(moved) = released.or(event["value"].as_number::<f64>()) else { return };
                let moved = on_step(moved, low.current(), high.current(), step);
                if let Some(value) = value
                    && value.get_untracked() != moved
                {
                    value.set(moved);
                }
                if let (Some(run), Some(_)) = (&on_release, released) {
                    run(moved);
                }
            });
        #[cfg(any(uxide_gtk, uxide_windows))]
        {
            native = native.widget(widget);
        }
        native.frame = frame;
        native.into_view()
    }
}

/// Something to choose: what the app gets, and what the user reads. A pair of
/// both, or for texts just the text.
pub trait IntoChoice<T> {
    fn into_choice(self) -> (T, String);
}

impl<T, S: Into<String>> IntoChoice<T> for (T, S) {
    fn into_choice(self) -> (T, String) {
        (self.0, self.1.into())
    }
}

impl IntoChoice<String> for String {
    fn into_choice(self) -> (String, String) {
        (self.clone(), self)
    }
}

impl IntoChoice<String> for &str {
    fn into_choice(self) -> (String, String) {
        (self.to_string(), self.to_string())
    }
}

impl IntoChoice<&'static str> for &'static str {
    fn into_choice(self) -> (&'static str, String) {
        (self, self.to_string())
    }
}

type Choices<T> = Rc<Vec<(T, String)>>;

fn choices<T, C: IntoChoice<T>>(options: impl IntoIterator<Item = C>) -> Choices<T> {
    Rc::new(options.into_iter().map(IntoChoice::into_choice).collect())
}

/// What `options` can be given: a list, or a closure that makes one and can follow
/// signals.
pub trait IntoChoices<T, M> {
    #[doc(hidden)]
    fn into_choices(self) -> Prop<Choices<T>>;
}

impl<T, C: IntoChoice<T>, L: IntoIterator<Item = C>> IntoChoices<T, (C, L)> for L {
    fn into_choices(self) -> Prop<Choices<T>> {
        Prop::Static(choices(self))
    }
}

impl<T, C: IntoChoice<T>, L: IntoIterator<Item = C>, F: Fn() -> L + 'static> IntoChoices<T, fn() -> (C, L)> for F {
    fn into_choices(self) -> Prop<Choices<T>> {
        Prop::Dynamic(Rc::new(move || choices(self())))
    }
}

macro_rules! choice_element {
    ($(#[$doc:meta])* $Name:ident, $name:literal, $swift:literal, $kotlin:literal, $js:literal, { $($own:tt)* }) => {
        $(#[$doc])*
        pub struct $Name<T> {
            value: Option<Signal<T>>,
            options: Prop<Choices<T>>,
            placeholder: String,
            disabled: Option<Prop<bool>>,
            frame: Frame,
        }

        impl<T: Clone + PartialEq + 'static> Default for $Name<T> {
            #[track_caller]
            fn default() -> Self {
                Self::new()
            }
        }

        impl<T: Clone + PartialEq + 'static> $Name<T> {
            /// An empty one. `ux!` calls this.
            #[track_caller]
            pub fn new() -> Self {
                $Name {
                    value: None,
                    options: Prop::Static(Rc::default()),
                    placeholder: String::new(),
                    disabled: None,
                    frame: Frame::here(),
                }
            }

            /// What is chosen, both ways.
            pub fn value(mut self, value: Signal<T>) -> Self {
                self.value = Some(value);
                self
            }

            /// What there is to choose, each with the text for the user:
            /// `[(1, "One"), (2, "Two")]`. For texts the text is enough. With a
            /// closure it can follow signals.
            pub fn options<M>(mut self, options: impl IntoChoices<T, M>) -> Self {
                self.options = options.into_choices();
                self
            }

            #[doc(hidden)]
            pub fn options_with<M>(self, options: impl IntoChoices<T, M>) -> Self {
                self.options(options)
            }

            $($own)*
            disabled!();
            frame_methods!();
        }

        impl<T: Clone + PartialEq + 'static> IntoView for $Name<T> {
            fn into_view(self) -> Node {
                let $Name { value, options, placeholder, disabled, frame } = self;
                let shown = options.clone();
                #[cfg(any(uxide_gtk, uxide_windows))]
                let widget = {
                    let (shown, disabled, placeholder) = (options.clone(), disabled.clone(), placeholder.clone());
                    let now: Now<Choice> = Rc::new(move || {
                        let options = shown.current();
                        let chosen = value.map(|value| value.get());
                        Choice {
                            picked: chosen.and_then(|chosen| options.iter().position(|(own, _)| *own == chosen)),
                            titles: options.iter().map(|(_, title)| title.clone()).collect(),
                            disabled: is(disabled.as_ref()),
                        }
                    });
                    let options = options.clone();
                    let pick: Told<usize> = Rc::new(move |picked| {
                        let options = crate::untrack(|| options.current());
                        if let (Some(value), Some((picked, _))) = (value, options.get(picked))
                            && value.is_alive()
                            && value.with_untracked(|value| value != picked)
                        {
                            value.set(picked.clone());
                        }
                    });
                    move || match $name {
                        "Select" => native::select(&placeholder, now.clone(), pick.clone()),
                        name => native::group(name == "Segments", now.clone(), pick.clone()),
                    }
                };
                let mut native = Native::new($name)
                    .swift($swift)
                    .kotlin($kotlin)
                    .js($js)
                    .data_with(move || {
                        let options = shown.current();
                        let chosen = value.map(|value| value.get());
                        let picked = chosen.and_then(|chosen| options.iter().position(|(own, _)| *own == chosen));
                        let titles: Vec<_> = options.iter().map(|(_, title)| title).collect();
                        json!({
                            "titles": titles, "picked": picked, "placeholder": placeholder,
                            "disabled": is(disabled.as_ref()), "colors": colors(),
                        })
                    })
                    .on_event(move |event: Json<'static>| {
                        let picked = event["picked"].as_number::<u64>().map(|picked| picked as usize);
                        let options = options.current();
                        if let (Some(value), Some((picked, _))) = (value, picked.and_then(|picked| options.get(picked)))
                            && value.with_untracked(|value| value != picked)
                        {
                            value.set(picked.clone());
                        }
                    });
                #[cfg(any(uxide_gtk, uxide_windows))]
                {
                    native = native.widget(widget);
                }
                native.frame = frame;
                native.into_view()
            }
        }
    };
}

choice_element! {
    /// One of several values, chosen from the menu of the system.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[derive(Clone, Copy, PartialEq)]
    /// enum Speed { Slow, Fast }
    ///
    /// #[component]
    /// fn Machine(speed: Signal<Option<Speed>>) -> impl IntoView {
    ///     let options = [(Some(Speed::Slow), "Slow"), (Some(Speed::Fast), "Fast")];
    ///     ux! { Select { value: speed, options: options, placeholder: "Choose a speed", label: "Speed" } }
    /// }
    ///
    /// let speed = signal(None);
    /// let app = uxide::headless::Headless::mount(move || ux! { Machine { speed: speed } });
    /// app.choose("Fast");
    /// assert!(speed.get() == Some(Speed::Fast));
    /// ```
    ///
    /// For two to four short ones that should all be seen, use [`Segments`] or
    /// [`RadioGroup`].
    Select, "Select", "UxideSelect", "dev.uxide.SelectView", "uxide-select", {
        /// What it shows while the value is none of the options.
        pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
            self.placeholder = placeholder.into();
            self
        }
    }
}

choice_element! {
    /// A few short values side by side, of which one is chosen: what a list shows, a
    /// size, a unit.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Period() -> impl IntoView {
    ///     let days = signal(7);
    ///     ux! {
    ///         View {
    ///             Segments { value: days, options: [(1, "Day"), (7, "Week"), (30, "Month")], label: "Period" }
    ///             Text { "{days} days" }
    ///         }
    ///     }
    /// }
    /// # let app = uxide::headless::Headless::mount(Period);
    /// # app.choose("Month");
    /// # assert_eq!(app.texts(), ["30 days"]);
    /// ```
    Segments, "Segments", "UxideSegments", "dev.uxide.SegmentsView", "uxide-segments", {}
}

choice_element! {
    /// Values under each other, of which one is chosen, with a round button beside
    /// each.
    ///
    /// ```
    /// use uxide::prelude::*;
    ///
    /// #[component]
    /// fn Delivery(way: Signal<&'static str>) -> impl IntoView {
    ///     ux! { RadioGroup { value: way, options: ["By mail", "I collect it"], label: "Delivery" } }
    /// }
    /// # let way = signal("By mail");
    /// # let app = uxide::headless::Headless::mount(move || ux! { Delivery { way: way } });
    /// # app.choose("I collect it");
    /// # assert_eq!(way.get(), "I collect it");
    /// ```
    RadioGroup, "RadioGroup", "UxideRadioGroup", "dev.uxide.RadioGroupView", "uxide-radio-group", {}
}

/// Yes or no, with a text beside it: for terms to accept and lists to tick off.
/// For a setting that works at once use `Switch`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Terms() -> impl IntoView {
///     let agreed = signal(false);
///     ux! {
///         View {
///             Checkbox { value: agreed, "I agree to the terms" }
///             Button { on_click: || {}, disabled: move || !agreed.get(), "Go on" }
///         }
///     }
/// }
/// # let app = uxide::headless::Headless::mount(Terms);
/// # assert!(!app.click("Go on"));
/// # app.click("I agree to the terms");
/// # assert!(app.click("Go on"));
/// ```
#[derive(Default)]
pub struct Checkbox {
    value: Option<Signal<bool>>,
    checked: Option<Prop<bool>>,
    on_change: Option<Rc<dyn Fn(bool)>>,
    text: Option<Prop<String>>,
    disabled: Option<Prop<bool>>,
    frame: Frame,
}

impl Checkbox {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        Checkbox { frame: Frame::here(), ..Self::default() }
    }

    /// Whether it is ticked, both ways.
    pub fn value(mut self, value: Signal<bool>) -> Self {
        self.value = Some(value);
        self
    }

    /// Whether it is ticked, for something that is saved elsewhere, such as in a database or
    /// on a server: it shows this and nothing else. When the user changes it, [`on_change`](Self::on_change)
    /// is told, and it goes back until this has the new value.
    pub fn checked<M>(mut self, checked: impl IntoProp<bool, M>) -> Self {
        self.checked = Some(checked.into_prop());
        self
    }

    /// Like [`checked`](Self::checked), from a closure. `ux!` calls this.
    #[doc(hidden)]
    pub fn checked_with(mut self, checked: impl Fn() -> bool + 'static) -> Self {
        self.checked = Some(Prop::Dynamic(Rc::new(checked)));
        self
    }

    /// Runs with what the user wants, and not when the app changes it.
    #[track_caller]
    pub fn on_change(mut self, handler: impl Fn(bool) + 'static) -> Self {
        self.on_change = Some(Rc::new(crate::context::handler_with("on_change", handler)));
        self
    }

    /// What it is about, beside it. Tapping the text ticks it too.
    pub fn text<M>(mut self, text: impl IntoProp<String, M>) -> Self {
        self.text = Some(text.into_prop());
        self
    }

    #[doc(hidden)]
    pub fn text_with<S: Into<String>>(mut self, text: impl Fn() -> S + 'static) -> Self {
        self.text = Some(Prop::Dynamic(Rc::new(move || text().into())));
        self
    }

    disabled!();
    frame_methods!();
}

impl IntoView for Checkbox {
    fn into_view(self) -> Node {
        let Checkbox { value, checked, on_change, text, disabled, frame } = self;
        let value = wish(value, checked, on_change);
        #[cfg(any(uxide_gtk, uxide_windows))]
        let widget = {
            let (text, disabled) = (text.clone(), disabled.clone());
            let now = move || {
                let title = text.as_ref().map(Prop::current).unwrap_or_default();
                (title, value.is_some_and(|value| value.get()), is(disabled.as_ref()))
            };
            let set = move |checked| {
                if let Some(value) = value {
                    value.set(checked);
                }
            };
            let (now, set): (Checked, Told<bool>) = (Rc::new(now), Rc::new(set));
            move || native::checkbox(now.clone(), set.clone())
        };
        let mut native = Native::new("Checkbox")
            .swift("UxideCheckbox")
            .kotlin("dev.uxide.CheckboxView")
            .js("uxide-checkbox")
            .data_with(move || {
                json!({
                    "checked": value.is_some_and(|value| value.get()),
                    "title": text.as_ref().map(Prop::current).unwrap_or_default(),
                    "disabled": is(disabled.as_ref()), "colors": colors(),
                })
            })
            .on_event(move |event: Json<'static>| {
                if let (Some(value), Some(checked)) = (value, event["checked"].as_bool()) {
                    value.set(checked);
                }
            });
        #[cfg(any(uxide_gtk, uxide_windows))]
        {
            native = native.widget(widget);
        }
        native.frame = frame;
        native.into_view()
    }
}

/// How much of something is done. Without a `value` it only says that something
/// goes on; see also `Spinner`.
///
/// ```
/// use uxide::prelude::*;
///
/// #[component]
/// fn Upload(sent: Signal<f64>) -> impl IntoView {
///     ux! { ProgressBar { value: sent, label: "Upload" } }
/// }
/// # let app = uxide::headless::Headless::mount(|| ux! { Upload { sent: signal(0.5) } });
/// # assert_eq!(app.native_data("ProgressBar").unwrap()["value"], 0.5);
/// ```
#[derive(Default)]
pub struct ProgressBar {
    value: Option<Prop<f64>>,
    frame: Frame,
}

impl ProgressBar {
    /// An empty one. `ux!` calls this.
    #[track_caller]
    pub fn new() -> Self {
        ProgressBar { frame: Frame::here(), ..Self::default() }
    }

    /// From 0 for nothing to 1 for all.
    pub fn value<M>(mut self, value: impl IntoProp<f64, M>) -> Self {
        self.value = Some(value.into_prop());
        self
    }

    #[doc(hidden)]
    pub fn value_with<N: Into<f64>>(mut self, value: impl Fn() -> N + 'static) -> Self {
        self.value = Some(Prop::Dynamic(Rc::new(move || value().into())));
        self
    }

    frame_methods!();
}

impl IntoView for ProgressBar {
    fn into_view(self) -> Node {
        let ProgressBar { value, frame } = self;
        #[cfg(any(uxide_gtk, uxide_windows))]
        let widget = {
            let value = value.clone();
            let now: Now<Option<f64>> = Rc::new(move || value.as_ref().map(|value| value.current().clamp(0.0, 1.0)));
            move || native::progress(now.clone())
        };
        let mut native = Native::new("ProgressBar")
            .swift("UxideProgressBar")
            .kotlin("dev.uxide.ProgressView")
            .js("uxide-progress-bar")
            .data_with(move || {
                let value = value.as_ref().map(|value| value.current().clamp(0.0, 1.0));
                json!({ "value": value, "colors": colors() })
            });
        #[cfg(any(uxide_gtk, uxide_windows))]
        {
            native = native.widget(widget);
        }
        native.frame = frame;
        native.into_view()
    }
}

/// For `Headless`: the event with which a control answers when the user picks
/// this text.
pub(crate) fn picks(name: &str, data: &Json<'_>, text: &str) -> Option<Json<'static>> {
    if data["disabled"] == true || !["Select", "Segments", "RadioGroup"].contains(&name) {
        return None;
    }
    let titles = data["titles"].items();
    titles.iter().position(|title| title == text).map(|picked| json!({ "picked": picked }))
}

#[cfg(test)]
mod tests {
    use crate::headless::Headless;
    use crate::prelude::*;

    #[test]
    fn a_slider_keeps_to_its_steps_and_its_ends() {
        let step = |value| super::on_step(value, 1.0, 2.0, 0.1);
        assert_eq!((step(1.26), step(0.0), step(7.0)), (1.3, 1.0, 2.0));
        // The end counts even if no step leads there.
        assert_eq!(super::on_step(10.0, 0.0, 10.0, 3.0), 9.0);
        assert_eq!(super::on_step(0.123, 0.0, 1.0, 0.0), 0.123);
    }

    #[test]
    fn a_slider_says_when_the_finger_lets_go() {
        let (value, released) = (signal(0.0), signal(Vec::new()));
        let app = Headless::mount(move || {
            ux! {
                Slider {
                    value: value,
                    max: 10,
                    step: 1,
                    label: "Volume",
                    on_release: move |value: f64| released.update(|all: &mut Vec<f64>| all.push(value)),
                }
            }
        });
        app.native_event("Slider", uxv::json!({ "value": 3.4 }));
        assert_eq!((value.get(), released.get()), (3.0, vec![]));
        assert!(app.slide("Volume", 5.0));
        assert_eq!((value.get(), released.get()), (5.0, vec![5.0]));
        assert!(!app.slide("Brightness", 5.0));
    }

    #[test]
    fn options_can_follow_a_signal() {
        let (all, picked) = (signal(vec!["a".to_string()]), signal("b".to_string()));
        let app = Headless::mount(move || {
            ux! { Select { value: picked, options: move || all.get(), placeholder: "None", label: "Letter" } }
        });
        assert_eq!(app.native_data("Select").unwrap()["picked"], uxv::Json::Null);
        assert!(!app.choose("b"));
        all.set(vec!["a".to_string(), "b".to_string()]);
        assert_eq!(app.native_data("Select").unwrap()["picked"], 1);
        assert!(app.choose("a"));
        assert_eq!(picked.get(), "a");
    }

    #[test]
    fn a_disabled_control_does_not_change() {
        let (way, on) = (signal("One"), signal(false));
        let app = Headless::mount(move || {
            ux! {
                View {
                    RadioGroup { value: way, options: ["One", "Two"], disabled: true, label: "Way" }
                    Checkbox { value: on, disabled: move || way.get() == "One", "On" }
                }
            }
        });
        assert!(!app.choose("Two"));
        assert!(!app.click("On"));
        way.set("Two");
        assert!(app.click("On"));
        assert!(on.get());
    }
}
