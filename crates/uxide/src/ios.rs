//! iOS backend: creates one UIKit view per element, once.
//!
//! | Element      | UIKit                                        |
//! |--------------|----------------------------------------------|
//! | `View`       | `UIView` that places its children (`layout.rs`) |
//! | `Row`        | the same                                     |
//! | `ScrollView` | `UIScrollView` holding a vertical stack      |
//! | `Text`       | `UILabel`                                    |
//! | `Button`     | system `UIButton`                            |
//! | `TextInput`  | `UITextField`                                |
//! | `Image`      | `UIImageView`                                |
//! | `Switch`     | `UISwitch`                                   |
//! | `Spinner`    | `UIActivityIndicatorView`                    |
//! | `List`       | `UITableView` with reused cells              |
//! | `Tabs`       | `UITabBarController`                         |
//! | `Stack`      | `UINavigationController`                     |
//!
//! A property that depends on signals gets an effect that sets that one
//! native property. When a signal changes, only those effects run: the views
//! are never rebuilt and nothing is diffed.
//!
//! An `if`, `match` or `for` becomes a stack of its own that continues its
//! parent's direction and spacing. When it changes, the views inside that
//! stack are replaced; everything outside it stays as it is.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::ptr::{NonNull, null_mut};
use std::rc::Rc;

use block2::{Block, RcBlock};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_core_foundation::{CFRetained, CFType, CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGColorSpace, CGContext, CGGradient, CGGradientDrawingOptions, CGImage, CGLineCap, CGLineJoin,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSBundle, NSCache, NSData, NSDate, NSDateFormatter, NSDictionary, NSError,
    NSHTTPURLResponse, NSHomeDirectory, NSIndexPath, NSInteger, NSItemProvider, NSLocale, NSMutableAttributedString,
    NSMutableURLRequest, NSNotification, NSNotificationCenter, NSNumber, NSOperationQueue, NSProcessInfo, NSRange,
    NSRunLoop, NSRunLoopCommonModes, NSString, NSTemporaryDirectory, NSTimer, NSURL, NSURLCache, NSURLErrorCancelled,
    NSURLRequestCachePolicy, NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSURLSessionDataTask,
    NSUserDefaults, NSValue,
};
use objc2_quartz_core::{
    CABasicAnimation, CACornerMask, CADisplayLink, CAGradientLayer, CAMediaTiming, CAMediaTimingFunction,
    CATransaction, CATransform3D, kCAGradientLayerAxial, kCAGradientLayerRadial, kCAMediaTimingFunctionEaseInEaseOut,
};
use objc2_ui_kit::{
    NSAttributedStringNSStringDrawing, NSBackgroundColorAttributeName, NSFontAttributeName,
    NSForegroundColorAttributeName, NSIndexPathUIKitAdditions, NSLinkAttributeName, NSMutableParagraphStyle,
    NSObjectUIAccessibility, NSObjectUIAccessibilityContainer, NSParagraphStyleAttributeName,
    NSStrikethroughStyleAttributeName, NSTextAlignment, NSTextContainer, NSUnderlineStyleAttributeName,
    NSValueUIGeometryExtensions, UIAccessibilityContainerType, UIAccessibilityIsReduceMotionEnabled,
    UIAccessibilityReduceMotionStatusDidChangeNotification, UIAccessibilityTraitSelected, UIAction,
    UIActivityIndicatorView, UIActivityViewController, UIAdaptivePresentationControllerDelegate, UIAlertAction,
    UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIApplication, UIApplicationOpenSettingsURLString,
    UIApplicationState, UIBarButtonItem, UIBezierPath, UIButton, UIButtonType, UIColor, UIContextMenuConfiguration,
    UIContextualAction, UIContextualActionStyle, UIControl, UIControlEvents, UIControlState, UIDragItem, UIDragSession,
    UIEvent, UIFont, UIFontDescriptor, UIFontDescriptorFamilyAttribute, UIFontDescriptorSymbolicTraits,
    UIFontDescriptorTraitsAttribute, UIFontMetrics, UIFontWeightBold, UIFontWeightMedium, UIFontWeightRegular,
    UIFontWeightSemibold, UIFontWeightTrait, UIGestureRecognizer, UIGestureRecognizerDelegate,
    UIGestureRecognizerState, UIGraphicsGetCurrentContext, UIGraphicsImageRenderer, UIGraphicsImageRendererContext,
    UIImage, UIImageRenderingMode, UIImageView, UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UIKeyboardType,
    UILabel, UILongPressGestureRecognizer, UIMenu, UIMenuElement, UIMenuElementAttributes, UINavigationController,
    UIPanGestureRecognizer, UIPasteboard, UIPinchGestureRecognizer, UIPopoverArrowDirection, UIPresentationController,
    UIRefreshControl, UIResponder, UIReturnKeyType, UIScrollView, UIScrollViewDelegate,
    UIScrollViewKeyboardDismissMode, UISheetPresentationControllerDelegate, UISheetPresentationControllerDetent,
    UISheetPresentationControllerDetentResolutionContext, UISwipeActionsConfiguration, UISwitch, UISwitchStyle,
    UITabBarController, UITabBarControllerDelegate, UITabBarControllerMode, UITabBarItem, UITableView, UITableViewCell,
    UITableViewCellSeparatorStyle, UITableViewCellStyle, UITableViewDataSource, UITableViewDelegate,
    UITableViewDragDelegate, UITableViewScrollPosition, UITableViewSeparatorInsetReference,
    UITextAutocapitalizationType, UITextAutocorrectionType, UITextBorderStyle, UITextContentTypeEmailAddress,
    UITextContentTypeName, UITextContentTypeNewPassword, UITextContentTypeOneTimeCode, UITextContentTypePassword,
    UITextDraggable, UITextField, UITextInput, UITextInputTraits, UITextView, UITextViewDelegate, UIToolTipInteraction,
    UITraitCollection, UITraitEnvironment, UIUserInterfaceLayoutDirection, UIUserInterfaceStyle, UIView,
    UIViewAnimationOptions, UIViewAutoresizing, UIViewContentMode, UIViewController, UIWindow, UIWindowLevelAlert,
    UIWindowScene,
};
#[cfg(not(target_abi = "macabi"))]
use objc2_ui_kit::{UIBarButtonSystemItem, UIToolbar};

#[cfg(not(target_abi = "macabi"))]
use objc2_ui_kit::{UIScreen, UITapGestureRecognizer, UITouch};

#[cfg(target_abi = "macabi")]
pub(crate) mod mac;

/// Whether the app runs on a Mac.
const ON_MAC: bool = cfg!(target_abi = "macabi");

use crate::canvas::{Mark, Point, Shape, Size};
use crate::gradient::{Fill, Gradient};
use crate::handles::{Focus, ScrollTo};
use crate::header::{Header, HeaderAction};
use crate::icon::{Segment, parse_path};
use crate::language::{self, right_to_left, words};
use crate::late;

/// What an element becomes, and the app's root.
pub(crate) type Built = Retained<UIView>;
pub(crate) type BuiltRoot = Retained<UIViewController>;

use crate::layout::{self, Extent, Flow, Place, Space, Wish};
use crate::module::{Cancel, NativeCall};
use crate::platform::{
    BuildScreen, Confirmed, Dialog, Folder, HttpDone, Platform, Request, Response, finish_reload, guard, set_platform,
};
use crate::reactive::{Scope, Signal, effect, hot, on_cleanup, permanent_signal, signal, untrack};
use crate::theme::{Mode, Rgb, Theme, theme, theme_mode};
use crate::view::{
    Align, Appear, Color, ContentType, Drag, Edges, Frame, Keyboard, KeyedRows, List, Native, Node, Pinch, Prop,
    Refresh, ReturnKey, Scrolling, Separators, Span, SwipeAction, Weight, moved_index,
};
use crate::window::{
    AppState, set_app_state, set_keyboard_visible, set_reduced_motion, set_text_scale, set_window_size, text_scale,
};

// For custom native elements: the bindings they are written with.
pub use objc2;
pub use objc2_foundation as foundation;
pub use objc2_ui_kit as uikit;

/// Creates the native view of a custom element on iOS.
pub type NativeView = Rc<dyn Fn(MainThreadMarker) -> Retained<UIView>>;

impl Native {
    /// Sets what this element is on iOS: a function that creates its UIKit
    /// view. It runs once, when the element is placed on screen.
    pub fn ios(mut self, build: impl Fn(MainThreadMarker) -> Retained<UIView> + 'static) -> Self {
        self.ios = Some(Rc::new(build));
        self
    }
}

/// Marks the view that holds the body of an `if`, `for` or `match`.
const REGION: NSInteger = 0x4B56;
/// Marks a line on one side of a container.
const EDGE: NSInteger = 0x4B57;
/// How see-through a tappable container is while a finger is on it.
const PRESSED_ALPHA: f64 = 0.55;
/// The size of text that does not say otherwise: what the system itself uses, on a phone and on a
/// Mac.
const TEXT_SIZE: f64 = if ON_MAC { 13.0 } else { 17.0 };

thread_local! {
    /// The controller handed to the iOS project.
    static ROOT: RefCell<Option<Retained<UIViewController>>> = const { RefCell::new(None) };
    /// Whether the device is in dark appearance.
    static SYSTEM_DARK: OnceCell<Signal<bool>> = const { OnceCell::new() };
    /// The signals and effects of the screens created at launch.
    static APP_SCOPE: RefCell<Option<Scope>> = const { RefCell::new(None) };
    /// A panic message from before there was a screen to show it on.
    static EARLY_ERROR: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The view of an element, while it is on the screen.
#[cfg(target_abi = "macabi")]
pub(crate) fn view_of(element: crate::ElementRef) -> Option<Retained<UIView>> {
    let modules = AnyClass::get(c"UxideModules")?;
    // SAFETY: `UxideModules` in UxideModules.swift has this method.
    unsafe { msg_send![modules, view: element.id() as NSInteger] }
}

fn text(value: &str) -> Retained<NSString> {
    NSString::from_str(value)
}

// ---------------------------------------------------------------------------
// Theme: colors, appearance, fonts
// ---------------------------------------------------------------------------

fn fixed_color((red, green, blue): Rgb, alpha: f64) -> Retained<UIColor> {
    UIColor::colorWithRed_green_blue_alpha(
        f64::from(red) / 255.0,
        f64::from(green) / 255.0,
        f64::from(blue) / 255.0,
        alpha,
    )
}

/// The UIKit color for a role: the theme's pair if it sets one (switching
/// with the appearance by itself), otherwise the system's own color.
fn ui_color(color: Color, theme: &Theme) -> Retained<UIColor> {
    let (color, alpha) = color.parts();
    faded_color(color, alpha, theme)
}

/// Some of a color that is not see-through itself.
fn faded_color(color: Color, alpha: f64, theme: &Theme) -> Retained<UIColor> {
    if let Some((light, dark)) = theme.colors_of(color) {
        let (in_light, in_dark) = theme.alphas_of(color);
        let (light, dark) = (fixed_color(light, in_light * alpha), fixed_color(dark, in_dark * alpha));
        let provider = RcBlock::new(move |traits: NonNull<UITraitCollection>| -> NonNull<UIColor> {
            // SAFETY: UIKit passes a valid trait collection for the call.
            let dark_now = unsafe { traits.as_ref().userInterfaceStyle() } == UIUserInterfaceStyle::Dark;
            // The block owns both colors, so the returned one stays valid.
            NonNull::from(if dark_now { &*dark } else { &*light })
        });
        // SAFETY: the block returns a color it keeps alive.
        return unsafe { UIColor::colorWithDynamicProvider(&provider) };
    }
    let color = match color {
        Color::Text | Color::Custom(_) => UIColor::labelColor(),
        Color::SecondaryText => UIColor::secondaryLabelColor(),
        Color::Background => UIColor::systemBackgroundColor(),
        Color::Surface => UIColor::secondarySystemBackgroundColor(),
        Color::Accent => UIColor::tintColor(),
        Color::OnAccent => UIColor::whiteColor(),
        Color::Danger => UIColor::systemRedColor(),
        Color::Success => UIColor::systemGreenColor(),
        Color::Warning => UIColor::systemOrangeColor(),
        Color::Separator => UIColor::separatorColor(),
        Color::Rgb(red, green, blue) => fixed_color((red, green, blue), 1.0),
        // `parts` returns neither.
        Color::Clear | Color::Translucent(_) => UIColor::clearColor(),
    };
    if alpha < 1.0 { color.colorWithAlphaComponent(alpha) } else { color }
}

/// Keeps `apply` in sync with a color: again when the signals it reads
/// change, and again when the theme changes.
fn bind_color(color: &Prop<Color>, apply: impl Fn(&UIColor) + 'static) {
    let color = color.clone();
    effect(move || apply(&ui_color(color.current(), &theme())));
}

/// A color for a layer. Layers do not follow the appearance by themselves,
/// so the color is settled here for the theme's mode; an effect that calls
/// this runs again when the mode or the device's appearance changes.
fn resolved(color: &UIColor) -> Retained<UIColor> {
    let style = match theme_mode() {
        Mode::System if system_dark().get() => UIUserInterfaceStyle::Dark,
        Mode::System => UIUserInterfaceStyle::Light,
        mode => interface_style(mode),
    };
    color.resolvedColorWithTraitCollection(&UITraitCollection::traitCollectionWithUserInterfaceStyle(style))
}

fn system_dark() -> Signal<bool> {
    SYSTEM_DARK.with(|cell| {
        *cell.get_or_init(|| {
            // SAFETY: called on the main thread, which has a current collection.
            let style = unsafe { UITraitCollection::currentTraitCollection().userInterfaceStyle() };
            permanent_signal(style == UIUserInterfaceStyle::Dark)
        })
    })
}

fn interface_style(mode: Mode) -> UIUserInterfaceStyle {
    match mode {
        Mode::System => UIUserInterfaceStyle::Unspecified,
        Mode::Light => UIUserInterfaceStyle::Light,
        Mode::Dark => UIUserInterfaceStyle::Dark,
    }
}

/// Makes a controller follow the theme's appearance and accent color.
fn follow_theme(controller: &UIViewController) {
    let target = controller.retain();
    effect(move || target.setOverrideUserInterfaceStyle(interface_style(theme_mode())));
    if let Some(view) = controller.view() {
        // Buttons, switches and links take their color from the tint.
        // SAFETY: the color is a valid, non-null UIColor.
        bind_color(&Prop::Static(Color::Accent), move |color| unsafe { view.setTintColor(Some(color)) });
    }
}

/// The font for a size and weight: the given family, or the system font.
fn font(size: f64, weight: Weight, family: Option<&str>) -> Retained<UIFont> {
    let size = size * text_scale();
    // SAFETY: these are constants exported by UIKit.
    let weight = unsafe {
        match weight {
            Weight::Regular => UIFontWeightRegular,
            Weight::Medium => UIFontWeightMedium,
            Weight::Semibold => UIFontWeightSemibold,
            Weight::Bold => UIFontWeightBold,
        }
    };
    let Some(family) = family else {
        return UIFont::systemFontOfSize_weight(size, weight);
    };
    if family == "monospace" {
        // What the web and Linux call it; no family has that name here.
        return UIFont::monospacedSystemFontOfSize_weight(size, weight);
    }
    // Ask for the family's face at this weight; UIKit picks the closest one.
    // SAFETY: the keys are UIKit's constants and the values have the types
    // those keys expect (a dictionary of traits, a string).
    unsafe {
        let traits =
            NSDictionary::<NSString, AnyObject>::from_slices(&[UIFontWeightTrait], &[&**NSNumber::new_f64(weight)]);
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
            &[UIFontDescriptorFamilyAttribute, UIFontDescriptorTraitsAttribute],
            &[&**text(family), &**traits],
        );
        UIFont::fontWithDescriptor_size(&UIFontDescriptor::fontDescriptorWithFontAttributes(&attributes), size)
    }
}

/// The width of a text, how far it goes above its line, and the height of a line.
pub(crate) fn measure_text(content: &str, size: f64, weight: Weight, family: Option<&str>) -> (f64, f64, f64) {
    let font = font(size, weight, family);
    // SAFETY: the key is a constant of UIKit with a value of its type, and the others are plain
    // numbers of a valid font.
    unsafe {
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(&[NSFontAttributeName], &[&**font]);
        let label = NSAttributedString::alloc();
        let label = NSAttributedString::initWithString_attributes(label, &text(content), Some(&attributes));
        (label.size().width, font.ascender(), font.lineHeight())
    }
}

/// The same font, leaning. One that has no such letters stays as it is.
fn italic(font: &UIFont) -> Retained<UIFont> {
    // SAFETY: both only read what the font is.
    let (descriptor, traits) = unsafe {
        let descriptor = font.fontDescriptor();
        let traits = descriptor.symbolicTraits();
        (descriptor, traits | UIFontDescriptorSymbolicTraits::TraitItalic)
    };
    let leaning = descriptor.fontDescriptorWithSymbolicTraits(traits);
    // 0 keeps the size.
    leaning.map_or_else(|| font.retain(), |leaning| UIFont::fontWithDescriptor_size(&leaning, 0.0))
}

/// What a text looks like where none of its parts says otherwise.
struct TextLook<'a> {
    size: f64,
    weight: Weight,
    family: Option<&'a str>,
    color: Color,
    paragraph: Option<Retained<NSMutableParagraphStyle>>,
    /// The text size of the user that this text follows, as a part of the one that others follow.
    scale: f64,
}

/// A text made of parts, each with a look of its own.
fn styled_parts(spans: &[Span], look: &TextLook, theme: &Theme) -> Retained<NSMutableAttributedString> {
    let whole = NSMutableAttributedString::new();
    for (index, span) in spans.iter().enumerate() {
        let size = span.font_size.map_or(look.size, |size| size * look.scale);
        let mut own = font(size, span.weight.unwrap_or(look.weight), span.font.as_deref().or(look.family));
        if span.italic {
            own = italic(&own);
        }
        let color = ui_color(span.color.unwrap_or(look.color), theme);
        let one = NSNumber::new_isize(1);
        // SAFETY: constants exported by UIKit.
        let mut looks: Vec<(&NSString, Retained<AnyObject>)> =
            unsafe { vec![(NSFontAttributeName, own.into()), (NSForegroundColorAttributeName, color.into())] };
        // SAFETY: as above.
        unsafe {
            if let Some(background) = span.background {
                looks.push((NSBackgroundColorAttributeName, ui_color(background, theme).into()));
            }
            if span.underline {
                looks.push((NSUnderlineStyleAttributeName, one.clone().into()));
            }
            if span.strike {
                looks.push((NSStrikethroughStyleAttributeName, one.into()));
            }
            if let Some(paragraph) = &look.paragraph {
                looks.push((NSParagraphStyleAttributeName, paragraph.clone().into()));
            }
            // `LinkText` knows by it which part was tapped.
            if span.on_click.is_some()
                && let Some(link) = NSURL::URLWithString(&text(&format!("{LINK}{index}")))
            {
                looks.push((NSLinkAttributeName, link.into()));
            }
        }
        let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) =
            looks.iter().map(|(key, value)| (*key, &**value)).unzip();
        let attributes = NSDictionary::<NSString, AnyObject>::from_slices(&keys, &values);
        // SAFETY: each key is UIKit's constant, with a value of its type.
        let part = unsafe {
            NSAttributedString::initWithString_attributes(
                NSAttributedString::alloc(),
                &text(&span.text),
                Some(&attributes),
            )
        };
        whole.appendAttributedString(&part);
    }
    whole
}

/// Draws SVG path data as a tintable image of `size` points.
fn icon_image(path: &str, size: f64, stroke: f64) -> Retained<UIImage> {
    let scale = size / 24.0;
    let outline = bezier(&parse_path(path), scale);
    outline.setLineWidth(stroke * scale);
    outline.setLineCapStyle(CGLineCap::Round);
    outline.setLineJoinStyle(CGLineJoin::Round);

    let renderer = UIGraphicsImageRenderer::initWithSize(UIGraphicsImageRenderer::alloc(), CGSize::new(size, size));
    let draw = RcBlock::new(move |_context: NonNull<UIGraphicsImageRendererContext>| {
        UIColor::blackColor().setStroke();
        outline.stroke();
    });
    // SAFETY: `draw` is a valid block, called before this returns.
    let image = unsafe { renderer.imageWithActions(RcBlock::as_ptr(&draw)) };
    // A template image is drawn in its view's tint color.
    image.imageWithRenderingMode(UIImageRenderingMode::AlwaysTemplate)
}

// ---------------------------------------------------------------------------
// Screens and controllers
// ---------------------------------------------------------------------------

define_class!(
    /// The root view of a screen. A pushed screen keeps its signals and
    /// effects here, so they live exactly as long as the screen does.
    // SAFETY: UIView may be subclassed without overriding anything, and
    // `ScreenView` does not implement `Drop`.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideScreenView"]
    #[ivars = ScreenState]
    struct ScreenView;

    impl ScreenView {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            self.fit_sheet();
        }

        #[unsafe(method(didMoveToWindow))]
        fn moved_to_window(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), didMoveToWindow] };
            if self.window().is_none() && self.ivars().scope.borrow().is_some() {
                let screen = self.retain();
                Ios { mtm: self.mtm() }.timeout(0, Box::new(move || screen.end_if_closed()));
            }
        }
    }
);

#[derive(Default)]
struct ScreenState {
    scope: RefCell<Option<Scope>>,
    /// What a sheet is as high as.
    content: RefCell<Option<Retained<BoxView>>>,
    /// The width and height the sheet was last made for.
    fitted: Cell<(f64, f64)>,
}

impl ScreenView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ScreenState::default());
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
    }

    /// Ends the effects, timers and connections of a screen that was closed,
    /// whoever still holds its views. One that is only covered has a parent.
    fn end_if_closed(&self) {
        let controller = self.nextResponder().and_then(|next| next.downcast::<UIViewController>().ok());
        let is_open = controller.is_some_and(|controller| {
            controller.parentViewController().is_some() || controller.presentingViewController().is_some()
        });
        if self.window().is_none() && !is_open {
            let scope = self.ivars().scope.take();
            drop(scope);
        }
    }

    /// How high the content of a sheet wants to be.
    fn content_height(&self, width: f64) -> Option<f64> {
        let content = self.ivars().content.borrow();
        content.as_ref().map(|content| content.measure(Space::Exactly(width)).height.ceil())
    }

    /// Makes the window of a sheet on a Mac as large as its content.
    fn fit_window(&self, controller: &UIViewController) {
        const WIDTH: f64 = 480.0;
        /// More of it scrolls.
        const MOST: f64 = 640.0;
        const LEAST: f64 = 80.0;
        if let Some(height) = self.content_height(WIDTH) {
            controller.setPreferredContentSize(CGSize::new(WIDTH, height.clamp(LEAST, MOST)));
        }
    }

    /// Lets the sheet around it follow a content that got larger or smaller.
    fn fit_sheet(&self) {
        let width = self.safeAreaLayoutGuide().layoutFrame().size.width;
        let Some(height) = self.content_height(width).filter(|_| width > 0.0 && self.window().is_some()) else {
            return;
        };
        if self.ivars().fitted.replace((width, height)) == (width, height) {
            return;
        }
        let controller = self.nextResponder().and_then(|next| next.downcast::<UIViewController>().ok());
        if ON_MAC {
            return controller.iter().for_each(|controller| self.fit_window(controller));
        }
        if let Some(sheet) = controller.and_then(|controller| controller.sheetPresentationController()) {
            let fit = sheet.clone();
            sheet.animateChanges(&RcBlock::new(move || fit.invalidateDetents()));
        }
    }
}

/// Builds a screen: a controller whose view shows `nodes` as a column inside
/// the safe area and above the keyboard.
fn screen(title: &str, nodes: &[Node], mtm: MainThreadMarker) -> (Retained<UIViewController>, Retained<ScreenView>) {
    screen_of(title, nodes, false, mtm)
}

/// Like [`screen`]. With `fits`, for a sheet, content that does not scroll by
/// itself does so when there is more of it than fits.
fn screen_of(
    title: &str,
    nodes: &[Node],
    fits: bool,
    mtm: MainThreadMarker,
) -> (Retained<UIViewController>, Retained<ScreenView>) {
    let host = ScreenView::new(mtm);
    // The screen owns this effect, which must not keep the screen.
    let background = Weak::from_retained(&host);
    bind_color(&Prop::Static(Color::Background), move |color| {
        if let Some(background) = background.load() {
            background.setBackgroundColor(Some(color));
        }
    });

    let content = BoxView::new(Arrangement::Flow(Flow::column()), mtm);
    for node in nodes {
        content.insert(build(node, mtm), None);
    }
    let content: Retained<UIView> = if fits && !content.fills() {
        *host.ivars().content.borrow_mut() = Some(content.clone());
        let scroll = Scroller::new(content, &Scrolling::default(), mtm);
        scroll.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::OnDrag);
        scroll.setAlwaysBounceVertical(false);
        Retained::into_super(Retained::into_super(scroll))
    } else {
        Retained::into_super(content)
    };
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    host.addSubview(&content);

    let safe_area = host.safeAreaLayoutGuide();
    // Follows the keyboard: its top is the screen's bottom when none is shown.
    let keyboard = host.keyboardLayoutGuide();
    content.topAnchor().constraintEqualToAnchor(&safe_area.topAnchor()).setActive(true);
    content.leadingAnchor().constraintEqualToAnchor(&safe_area.leadingAnchor()).setActive(true);
    content.trailingAnchor().constraintEqualToAnchor(&safe_area.trailingAnchor()).setActive(true);
    content.bottomAnchor().constraintEqualToAnchor(&keyboard.topAnchor()).setActive(true);

    let controller = UIViewController::new(mtm);
    controller.setView(Some(&host));
    if !title.is_empty() {
        controller.setTitle(Some(&text(title)));
    }
    (controller, host)
}

/// Shows a screen's title and buttons in the bar of its stack.
fn follow_header(controller: &UIViewController, header: Header, mtm: MainThreadMarker) {
    let (titled, item) = (controller.navigationItem(), controller.navigationItem());
    effect(move || titled.setTitle(Some(&text(&header.title()))));
    effect(move || {
        let (first, last): (Vec<_>, Vec<_>) = header.actions().into_iter().partition(|action| action.leading);
        // UIKit starts at the edge of the screen, on both sides.
        let first: Vec<_> = first.iter().map(|action| bar_button(action, mtm)).collect();
        let last: Vec<_> = last.iter().rev().map(|action| bar_button(action, mtm)).collect();
        item.setLeftItemsSupplementBackButton(true);
        item.setLeftBarButtonItems(Some(&NSArray::from_retained_slice(&first)));
        item.setRightBarButtonItems(Some(&NSArray::from_retained_slice(&last)));
    });
}

fn bar_button(action: &HeaderAction, mtm: MainThreadMarker) -> Retained<UIBarButtonItem> {
    let run = action.on_click.clone();
    let block = RcBlock::new(move |_action: NonNull<UIAction>| guard(|| run()));
    // SAFETY: `block` is a valid block; UIAction copies it.
    let native = unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&block), mtm) };
    let button = UIBarButtonItem::initWithPrimaryAction(UIBarButtonItem::alloc(mtm), Some(&native));
    match action.icon {
        Some(icon) => button.setImage(Some(&icon_image(icon, 24.0, 2.0))),
        None => button.setTitle(Some(&text(&action.label))),
    }
    button.setAccessibilityLabel(Some(&text(&action.label)), mtm);
    if action.destructive {
        // Read by the effect that makes the buttons, so they are made again with the theme.
        button.setTintColor(Some(&ui_color(Color::Danger, &theme())));
    }
    button
}

/// Makes `view` as large as `space`, also after `space` changes.
fn fill(view: &UIView, space: &UIView) {
    view.setFrame(space.bounds());
    view.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
}

/// Makes the sheet around a controller follow the theme's appearance too: its
/// glass does not take that from the screen in it.
fn follow_theme_around(controller: &UIViewController) {
    let Some(sheet) = controller.presentationController() else {
        return;
    };
    effect(move || {
        let style = match theme_mode() {
            Mode::System => None,
            mode => Some(UITraitCollection::traitCollectionWithUserInterfaceStyle(interface_style(mode))),
        };
        // `traitOverrides`, which replaces this, has no short way to remove one.
        #[allow(deprecated)]
        sheet.setOverrideTraitCollection(style.as_deref());
    });
}

/// What waits for the next frame.
type Frames = RefCell<Vec<Box<dyn FnOnce(f64)>>>;

define_class!(
    /// Hears of every frame, while somebody waits for one.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideFrames"]
    #[ivars = Frames]
    struct FrameTarget;

    impl FrameTarget {
        #[unsafe(method(frame:))]
        fn frame(&self, link: &CADisplayLink) {
            let waiting = self.ivars().take();
            // Seconds on the clock of `systemUptime`.
            let time = link.timestamp() * 1000.0;
            for done in waiting {
                guard(|| done(time));
            }
            link.setPaused(self.ivars().borrow().is_empty());
        }
    }
);

thread_local! {
    /// Made for the first frame that somebody waits for, and kept.
    static FRAMES: OnceCell<(Retained<FrameTarget>, Retained<CADisplayLink>)> = const { OnceCell::new() };
}

define_class!(
    /// Tells a signal which tab the user chose.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideTabsDelegate"]
    #[ivars = Signal<usize>]
    struct TabsDelegate;

    unsafe impl NSObjectProtocol for TabsDelegate {}

    unsafe impl UITabBarControllerDelegate for TabsDelegate {
        #[unsafe(method(tabBarController:didSelectViewController:))]
        fn selected(&self, tabs: &UITabBarController, _chosen: &UIViewController) {
            let (selected, position) = (*self.ivars(), tabs.selectedIndex());
            guard(|| {
                if selected.get_untracked() != position {
                    selected.set(position);
                }
            });
        }
    }
);

impl TabsDelegate {
    fn new(selected: Signal<usize>, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(selected);
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    /// An empty view behind the app that reports the window's size.
    // SAFETY: UIView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideSizeView"]
    #[ivars = ()]
    struct SizeView;

    impl SizeView {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            #[cfg(target_abi = "macabi")]
            mac::dress(self.window().and_then(|window| window.windowScene()));
            let size = self.bounds().size;
            // Not now: a new layout must not be built while this one is measured.
            Ios { mtm: self.mtm() }.timeout(0, Box::new(move || set_window_size(size.width, size.height)));
        }

        #[unsafe(method(traitCollectionDidChange:))]
        fn traits_changed(&self, previous: Option<&UITraitCollection>) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), traitCollectionDidChange: previous] };
            report_text_size(&self.traitCollection());
            // SAFETY: a view on the main thread; the value is a plain number.
            let dark = unsafe { self.traitCollection().userInterfaceStyle() } == UIUserInterfaceStyle::Dark;
            // In a mode of its own the app does not see the device's.
            let follows = untrack(theme_mode) == Mode::System;
            if follows && system_dark().get_untracked() != dark {
                Ios { mtm: self.mtm() }.timeout(0, Box::new(move || system_dark().set(dark)));
            }
        }
    }
);

/// Tells how large the user wants texts, from the size that UIKit gives a
/// text of the usual size.
fn report_text_size(traits: &UITraitCollection) {
    let usual =
        UIFontMetrics::defaultMetrics().scaledValueForValue_compatibleWithTraitCollection(TEXT_SIZE, Some(traits));
    let scale = usual / TEXT_SIZE;
    if (untrack(text_scale) - scale).abs() > 0.001 {
        set_text_scale(scale);
    }
}

impl SizeView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
    }
}

/// A finger that rests this long on a canvas moves over it; before that it
/// scrolls. In seconds.
const HOLD_TIME: f64 = 0.15;

struct CanvasState {
    size: Signal<Size>,
    shapes: RefCell<Vec<Shape>>,
    on_hold: Option<Rc<dyn Fn(Option<Point>)>>,
}

define_class!(
    /// Draws the shapes of a `Canvas` with Core Graphics.
    // SAFETY: UIView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideCanvasView"]
    #[ivars = CanvasState]
    struct CanvasView;

    impl CanvasView {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            let CGSize { width, height } = self.bounds().size;
            let (size, now) = (self.ivars().size, Size { width, height });
            // Not now: the app must not change views while they are laid out.
            Ios { mtm: self.mtm() }.timeout(
                0,
                Box::new(move || {
                    if size.is_alive() && size.get_untracked() != now {
                        size.set(now);
                    }
                }),
            );
        }

        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _part: CGRect) {
            for shape in self.ivars().shapes.borrow().iter() {
                draw(shape);
            }
        }

        #[unsafe(method(held:))]
        fn held(&self, gesture: &UILongPressGestureRecognizer) {
            let Some(on_hold) = self.ivars().on_hold.clone() else {
                return;
            };
            let CGPoint { x, y } = gesture.locationInView(Some(self));
            let state = gesture.state();
            if state == UIGestureRecognizerState::Began || state == UIGestureRecognizerState::Changed {
                guard(|| on_hold(Some(Point { x, y })));
            } else {
                guard(|| on_hold(None));
            }
        }
    }
);

impl CanvasView {
    fn new(canvas: &crate::Canvas, mtm: MainThreadMarker) -> Retained<Self> {
        let state = CanvasState {
            size: signal(Size::default()),
            shapes: RefCell::new(Vec::new()),
            on_hold: canvas.on_hold.clone(),
        };
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `init` is UIView's designated no-argument initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        // What is not drawn shows what is behind it.
        this.setOpaque(false);
        // Drawn again for a new size instead of being stretched.
        this.setContentMode(UIViewContentMode::Redraw);
        if canvas.on_hold.is_some() {
            let hold = UILongPressGestureRecognizer::new(mtm);
            hold.setMinimumPressDuration(HOLD_TIME);
            // SAFETY: `held:` takes the gesture; the view outlives its gestures.
            unsafe { hold.addTarget_action(&this, sel!(held:)) };
            this.addGestureRecognizer(&hold);
        }
        this
    }
}

/// An outline as UIKit's path, enlarged by `scale`.
fn bezier(segments: &[Segment], scale: f64) -> Retained<UIBezierPath> {
    let point = |x: f64, y: f64| CGPoint::new(x * scale, y * scale);
    let path = UIBezierPath::bezierPath();
    for segment in segments {
        match *segment {
            Segment::MoveTo(x, y) => path.moveToPoint(point(x, y)),
            Segment::LineTo(x, y) => path.addLineToPoint(point(x, y)),
            Segment::CurveTo(x1, y1, x2, y2, x, y) => {
                path.addCurveToPoint_controlPoint1_controlPoint2(point(x, y), point(x1, y1), point(x2, y2));
            }
            Segment::Close => path.closePath(),
        }
    }
    path
}

/// Draws a gradient over the area of a path.
fn fill_gradient(path: &UIBezierPath, gradient: &Gradient, opacity: f64, theme: &Theme) {
    let area = path.bounds();
    let context = UIGraphicsGetCurrentContext();
    if context.is_none() || area.size.width <= 0.0 || area.size.height <= 0.0 {
        return;
    }
    let (mut places, mut parts) = (Vec::new(), Vec::new());
    for (at, color, alpha) in gradient.stops() {
        let color = faded_color(color, alpha * opacity, theme);
        let mut part: [CGFloat; 4] = [0.0; 4];
        let [red, green, blue, alpha] = &mut part;
        // SAFETY: four valid places for numbers.
        unsafe { color.getRed_green_blue_alpha(red, green, blue, alpha) };
        places.push(at);
        parts.extend(part);
    }
    let space = CGColorSpace::new_device_rgb();
    // SAFETY: there are four numbers for each of the places.
    let colors =
        unsafe { CGGradient::with_color_components(space.as_deref(), parts.as_ptr(), places.as_ptr(), places.len()) };
    let (context, colors) = (context.as_deref(), colors.as_deref());
    CGContext::save_g_state(context);
    path.addClip();
    // In parts of the area, as the gradient says.
    CGContext::translate_ctm(context, area.origin.x, area.origin.y);
    CGContext::scale_ctm(context, area.size.width, area.size.height);
    let beyond = CGGradientDrawingOptions::DrawsBeforeStartLocation | CGGradientDrawingOptions::DrawsAfterEndLocation;
    match gradient.ends() {
        Some((from, to)) => {
            let (from, to) = (CGPoint::new(from.0, from.1), CGPoint::new(to.0, to.1));
            CGContext::draw_linear_gradient(context, colors, from, to, beyond);
        }
        None => {
            let middle = CGPoint::new(0.5, 0.5);
            CGContext::draw_radial_gradient(context, colors, middle, 0.0, middle, 0.5, beyond);
        }
    }
    CGContext::restore_g_state(context);
}

/// Draws one shape into the view that is being drawn now. The colors settle
/// for its appearance, and UIKit draws it again when that changes.
fn draw(shape: &Shape) {
    let theme = untrack(theme);
    match &shape.mark {
        Mark::Outline { segments, fill, stroke, dash } => {
            let path = bezier(segments, 1.0);
            match fill {
                Some(Fill::Color(color)) => {
                    ui_color(color.alpha(shape.opacity), &theme).setFill();
                    path.fill();
                }
                Some(Fill::Gradient(gradient)) => fill_gradient(&path, gradient, shape.opacity, &theme),
                None => {}
            }
            if let Some((width, color)) = stroke {
                ui_color(color.alpha(shape.opacity), &theme).setStroke();
                path.setLineWidth(*width);
                path.setLineJoinStyle(CGLineJoin::Round);
                if *dash > 0.0 {
                    let pattern: [CGFloat; 2] = [*dash, *dash];
                    // SAFETY: the pattern has the two numbers it says; UIKit copies them.
                    unsafe { path.setLineDash_count_phase(pattern.as_ptr(), 2, 0.0) };
                } else {
                    path.setLineCapStyle(CGLineCap::Round);
                }
                path.stroke();
            }
        }
        Mark::Label { text: content, at, size, weight, font: family, color, align } => {
            let font = font(*size, *weight, family.as_deref().or(theme.font_family()));
            let color = ui_color(color.alpha(shape.opacity), &theme);
            // SAFETY: the keys are UIKit's constants, each with its value type.
            let label = unsafe {
                let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
                    &[NSFontAttributeName, NSForegroundColorAttributeName],
                    &[&**font, &**color],
                );
                NSAttributedString::initWithString_attributes(
                    NSAttributedString::alloc(),
                    &text(content),
                    Some(&attributes),
                )
            };
            let before = match align {
                Align::Start | Align::Stretch => 0.0,
                Align::Center => label.size().width / 2.0,
                Align::End => label.size().width,
            };
            // UIKit places the top of the line, not its baseline.
            // SAFETY: a plain number of a valid font.
            let above = unsafe { font.ascender() };
            label.drawAtPoint(CGPoint::new(at.x - before, at.y - above));
        }
    }
}

define_class!(
    /// Allows the swipe back from the left edge, which UIKit turns off
    /// together with the title bar.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideSwipeBack"]
    #[ivars = Weak<UINavigationController>]
    struct SwipeBack;

    unsafe impl NSObjectProtocol for SwipeBack {}

    unsafe impl UIGestureRecognizerDelegate for SwipeBack {
        #[unsafe(method(gestureRecognizerShouldBegin:))]
        fn should_begin(&self, _gesture: &UIGestureRecognizer) -> bool {
            // On the first screen the swipe would freeze the app.
            self.ivars().load().is_some_and(|navigation| navigation.viewControllers().count() > 1)
        }
    }
);

fn keep_swipe_back(navigation: &UINavigationController, mtm: MainThreadMarker) {
    let Some(swipe) = navigation.interactivePopGestureRecognizer() else {
        return;
    };
    let delegate = SwipeBack::alloc(mtm).set_ivars(Weak::new(navigation));
    // SAFETY: `init` is NSObject's initializer.
    let delegate: Retained<SwipeBack> = unsafe { msg_send![super(delegate), init] };
    swipe.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    // The gesture does not retain its delegate: keep it as long as the stack.
    on_cleanup(move || drop(delegate));
}

/// Everything is built on the main thread.
fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("views are built on the main thread")
}

/// Builds the rows of a `for` with a key.
pub(crate) fn build_keyed(keyed: &crate::view::Keyed) -> Retained<UIView> {
    let mtm = main_thread();
    let region = BoxView::new(Arrangement::Region, mtm);
    let (target, keyed) = (region.clone(), keyed.clone());
    let mut shown = KeyedRows::default();
    effect(move || {
        let places = Places::before(&target);
        keyed.update(
            &mut shown,
            |node| build(node, mtm),
            |row: &Rc<Item>| take_away(&row.view),
            |row, position| target.insert(row.clone(), Some(position)),
        );
        changed(&target);
        if let Some(places) = places {
            places.glide();
        }
    });
    Retained::into_super(region)
}

/// Builds a `Button`.
pub(crate) fn build_button(button: &crate::Button) -> Retained<UIView> {
    let mtm = main_thread();
    let native = UIButton::buttonWithType(UIButtonType::System, mtm);
    // In the theme's font, like the rest of the text.
    if let Some(label) = native.titleLabel() {
        // A large text gets smaller before it is cut off.
        label.setAdjustsFontSizeToFitWidth(true);
        label.setMinimumScaleFactor(0.5);
        effect(move || {
            let font = font(TEXT_SIZE, Weight::Regular, theme().font_family());
            // SAFETY: the label is alive (the button owns it) and takes any font.
            unsafe { label.setFont(Some(&font)) };
            changed(&label);
        });
    }
    let target = native.clone();
    button.label.bind(move |label| {
        target.setTitle_forState(Some(&text(&label)), UIControlState::Normal);
        changed(&target);
    });
    let target = native.clone();
    button.disabled.bind(move |disabled| target.setEnabled(!disabled));
    if let Some(on_click) = button.on_click.clone() {
        on_event(&native, UIControlEvents::TouchUpInside, mtm, move || on_click());
    }
    Retained::into_super(Retained::into_super(native))
}

/// Builds a `Switch`.
pub(crate) fn build_switch(switch: &crate::Switch) -> Retained<UIView> {
    let mtm = main_thread();
    let native = UISwitch::new(mtm);
    if ON_MAC {
        // Otherwise it is a box to tick there, which `Checkbox` is for.
        native.setPreferredStyle(UISwitchStyle::Sliding);
    }
    if let Some(value) = switch.value {
        let target = native.clone();
        effect(move || target.setOn_animated(value.get(), true));
        let source = native.clone();
        on_event(&native, UIControlEvents::ValueChanged, mtm, move || {
            value.set(source.isOn());
        });
    }
    Retained::into_super(Retained::into_super(native))
}

/// Builds a `Spinner`.
pub(crate) fn build_spinner(_: &crate::Spinner) -> Retained<UIView> {
    let mtm = main_thread();
    let spinner = UIActivityIndicatorView::new(mtm);
    spinner.startAnimating();
    Retained::into_super(spinner)
}

/// Builds an `Icon`.
pub(crate) fn build_icon(icon: &crate::Icon) -> Retained<UIView> {
    let mtm = main_thread();
    let native = UIImageView::new(mtm);
    native.setImage(Some(&icon_image(&icon.path, icon.size, icon.stroke)));
    native.setContentMode(UIViewContentMode::Center);
    let target = native.clone();
    let color = icon.color.clone().unwrap_or(Prop::Static(Color::Text));
    // SAFETY: the color is a valid, non-null UIColor.
    bind_color(&color, move |color| unsafe { target.setTintColor(Some(color)) });
    Retained::into_super(native)
}

/// Builds a `Canvas`.
pub(crate) fn build_canvas(canvas: &crate::Canvas) -> Retained<UIView> {
    let mtm = main_thread();
    let native = CanvasView::new(canvas, mtm);
    let target = native.clone();
    canvas.bind(native.ivars().size, move |shapes| {
        target.ivars().shapes.replace(shapes);
        target.setNeedsDisplay();
    });
    let target = native.clone();
    effect(move || {
        // Colors and the font are settled while drawing.
        let _ = (theme(), theme_mode(), text_scale());
        target.setNeedsDisplay();
    });
    Retained::into_super(native)
}

/// Builds an `Image`.
pub(crate) fn build_image(image: &crate::Image) -> Retained<UIView> {
    let mtm = main_thread();
    let native = UIImageView::new(mtm);
    native.setContentMode(UIViewContentMode::ScaleAspectFill);
    native.setClipsToBounds(true);
    if !image.alt.is_empty() {
        native.setIsAccessibilityElement(true, mtm);
        native.setAccessibilityLabel(Some(&text(&image.alt)), mtm);
    }
    let background = native.clone();
    let color = image.placeholder.unwrap_or(Color::Surface);
    bind_color(&Prop::Static(color), move |color| background.setBackgroundColor(Some(color)));
    if image.corner_radius > 0.0 {
        round_corners(&native, image.corner_radius);
    }
    let picture = Rc::new(Picture {
        view: native.clone(),
        size: {
            let now = |size: &Option<Prop<f64>>| size.as_ref().map_or(0.0, Prop::current);
            CGSize::new(now(&image.frame.width), now(&image.frame.height))
        },
        headers: image.headers.clone(),
        fade: image.frame.appear.map(|_| image.frame.animate.unwrap_or(APPEAR_TIME)),
        on_load: image.on_load.clone(),
        on_error: image.on_error.clone(),
        wanted: RefCell::new(String::new()),
        turn: Cell::new(0),
        loading: RefCell::new(None),
    });
    // An address that never changes does not keep it.
    let kept = picture.clone();
    on_cleanup(move || drop(kept));
    image.source.bind(move |source| picture.show(source));
    Retained::into_super(native)
}

/// Builds a `Native` element.
pub(crate) fn build_native(native: &crate::Native) -> Retained<UIView> {
    let mtm = main_thread();
    match (&native.ios, &native.swift) {
        (Some(build), _) => build(mtm),
        (None, Some(class)) => swift_view(class, native, mtm),
        (None, None) => missing(&format!("`{}` has no iOS implementation", native.name), mtm),
    }
}

/// Builds a `TextInput`.
pub(crate) fn build_text_input(input: &crate::TextInput) -> Retained<UIView> {
    if input.multiline { text_area(input) } else { text_field(input) }
}

fn text_area(input: &crate::TextInput) -> Retained<UIView> {
    let mtm = main_thread();
    let field = UITextView::new(mtm);
    // Grows with its text instead of scrolling inside itself, unless its height comes from outside.
    field.setScrollEnabled(input.frame.grow > 0.0 || input.frame.height.is_some() || input.max_lines > 0);
    if input.max_lines > 0 {
        note(&field, MOST_LINES, f64::from(input.max_lines));
    }
    let (target, size, weight) = (field.clone(), input.font_size.unwrap_or(TEXT_SIZE), input.weight);
    let own_font = input.font.clone();
    effect(move || {
        target.setFont(Some(&font(size, weight, own_font.as_deref().or(theme().font_family()))));
        changed(&target);
    });
    if input.bare {
        no_space_around(&field);
        field.setBackgroundColor(None);
    } else {
        let layer = field.layer();
        layer.setCornerRadius(8.0);
        layer.setBorderWidth(1.0);
        // SAFETY: the color is valid; a layer keeps its own copy of the CGColor.
        bind_color(&Prop::Static(Color::Separator), move |color| {
            layer.setBorderColor(Some(&*unsafe { resolved(color).CGColor() }))
        });
    }
    input_traits(&field, input);
    if let Some(value) = input.value {
        let target = field.clone();
        effect(move || {
            let wanted = value.get();
            if target.text().to_string() != wanted {
                target.setText(Some(&text(&wanted)));
                changed(&target);
            }
        });

        // A UITextView has no placeholder of its own.
        let hint = UILabel::new(mtm);
        hint.setText(Some(&text(&input.placeholder)));
        // The field reads it; the hint is only for the eye.
        field.setAccessibilityLabel(Some(&text(&input.placeholder)), mtm);
        // SAFETY: the color is a valid, non-null UIColor.
        unsafe { hint.setTextColor(Some(&UIColor::placeholderTextColor())) };
        hint.setIsAccessibilityElement(false, mtm);
        let target = hint.clone();
        let own_font = input.font.clone();
        effect(move || {
            let font = font(size, weight, own_font.as_deref().or(theme().font_family()));
            // SAFETY: the font is a valid, non-null UIFont.
            unsafe { target.setFont(Some(&font)) }
        });
        hint.setTranslatesAutoresizingMaskIntoConstraints(false);
        field.addSubview(&hint);
        // Where the text begins: UITextView's own insets.
        let (above, beside) = if input.bare { (0.0, 0.0) } else { (8.0, 5.0) };
        hint.topAnchor().constraintEqualToAnchor_constant(&field.topAnchor(), above).setActive(true);
        hint.leadingAnchor().constraintEqualToAnchor_constant(&field.leadingAnchor(), beside).setActive(true);
        effect(move || hint.setHidden(value.with(|value| !value.is_empty())));
    }
    let delegate = TextViewDelegate::alloc(mtm).set_ivars((input.value, Box::new(input.focus_changed())));
    // SAFETY: `init` is NSObject's initializer.
    let delegate: Retained<TextViewDelegate> = unsafe { msg_send![super(delegate), init] };
    // SAFETY: the delegate implements the protocol and is kept below.
    unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    // The field does not retain its delegate: keep it as long as the screen.
    on_cleanup(move || drop(delegate));
    follow_focus(&field, input.focus);
    focus_soon(&field, input.autofocus, mtm);
    Retained::into_super(Retained::into_super(field))
}

fn text_field(input: &crate::TextInput) -> Retained<UIView> {
    let mtm = main_thread();
    let field = UITextField::new(mtm);
    field.setBorderStyle(if input.bare { UITextBorderStyle::None } else { UITextBorderStyle::RoundedRect });
    field.setPlaceholder(Some(&text(&input.placeholder)));
    field.setSecureTextEntry(input.secure);
    let (target, size, weight) = (field.clone(), input.font_size.unwrap_or(TEXT_SIZE), input.weight);
    let own_font = input.font.clone();
    effect(move || {
        target.setFont(Some(&font(size, weight, own_font.as_deref().or(theme().font_family()))));
        changed(&target);
    });
    input_traits(&field, input);
    if let Some(value) = input.value {
        // Signal -> field, unless the field already shows that text.
        let target = field.clone();
        effect(move || {
            let wanted = value.get();
            let shown = target.text().map(|shown| shown.to_string()).unwrap_or_default();
            if shown != wanted {
                target.setText(Some(&text(&wanted)));
            }
        });
        // Field -> signal, on every keystroke.
        let source = field.clone();
        on_event(&field, UIControlEvents::EditingChanged, mtm, move || {
            value.set(source.text().map(|shown| shown.to_string()).unwrap_or_default());
        });
    }
    // Fires on return, and UIKit then closes the keyboard.
    let on_submit = input.on_submit.clone();
    #[cfg(not(target_abi = "macabi"))]
    key_above_pad(&field, input, mtm);
    on_event(&field, UIControlEvents::EditingDidEndOnExit, mtm, move || {
        if let Some(on_submit) = &on_submit {
            on_submit();
        }
    });
    #[cfg(not(target_abi = "macabi"))]
    {
        let own = Weak::from_retained(&field);
        on_event(&field, UIControlEvents::EditingDidBegin, mtm, move || {
            if let Some(field) = own.load() {
                leave_by_tap(&field);
            }
        });
    }
    let changed = Rc::new(input.focus_changed());
    for (events, has_it) in [(UIControlEvents::EditingDidBegin, true), (UIControlEvents::EditingDidEnd, false)] {
        let changed = changed.clone();
        on_event(&field, events, mtm, move || changed(has_it));
    }
    follow_focus(&field, input.focus);
    focus_soon(&field, input.autofocus, mtm);
    Retained::into_super(Retained::into_super(field))
}

/// The keyboards with only digits have no return key, so it goes above them.
#[cfg(not(target_abi = "macabi"))]
fn key_above_pad(field: &UITextField, input: &crate::TextInput, mtm: MainThreadMarker) {
    let is_pad = matches!(input.keyboard, Keyboard::Number | Keyboard::Decimal | Keyboard::Phone);
    if !is_pad || (input.return_key.is_none() && input.on_submit.is_none()) {
        return;
    }
    let goes_on = input.return_key == Some(ReturnKey::Next);
    let (own, on_submit) = (Weak::new(field), input.on_submit.clone());
    let block = RcBlock::new(move |_action: NonNull<UIAction>| {
        guard(|| {
            // On to the next field the keyboard stays.
            if let Some(field) = own.load().filter(|_| !goes_on) {
                field.resignFirstResponder();
            }
            if let Some(on_submit) = &on_submit {
                on_submit();
            }
        });
    });
    // SAFETY: `block` is a valid block; UIAction copies it.
    let action = unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&block), mtm) };
    // VoiceOver reads both in the language of the phone.
    let button = UIBarButtonItem::alloc(mtm);
    let button = if goes_on {
        let button = UIBarButtonItem::initWithPrimaryAction(button, Some(&action));
        button.setImage(UIImage::systemImageNamed(&text("chevron.forward")).as_deref());
        button
    } else {
        UIBarButtonItem::initWithBarButtonSystemItem_primaryAction(button, UIBarButtonSystemItem::Done, Some(&action))
    };
    let bar = UIToolbar::new(mtm);
    bar.setItems(Some(&NSArray::from_retained_slice(&[UIBarButtonItem::flexibleSpaceItem(mtm), button])));
    bar.sizeToFit();
    field.setInputAccessoryView(Some(&bar));
}

/// Builds the `Tabs` of the app.
pub(crate) fn build_tabs(tabs: &crate::Tabs) -> Retained<UIViewController> {
    let mtm = main_thread();
    let mut controllers = Vec::new();
    for (position, child) in tabs.children.iter().enumerate() {
        let Node::Tab(tab) = child else {
            continue;
        };
        let content = match tab.children.as_slice() {
            [stack @ Node::Stack(_)] => controller(stack, mtm),
            children => screen(&tab.title, children, mtm).0,
        };
        let icon = (!tab.icon.is_empty()).then(|| icon_image(&tab.icon, 24.0, 2.0));
        let item = UITabBarItem::initWithTitle_image_tag(
            UITabBarItem::alloc(mtm),
            Some(&text(&tab.title)),
            icon.as_deref(),
            position as NSInteger,
        );
        // SAFETY: `item` is a valid tab bar item.
        unsafe { content.setTabBarItem(Some(&item)) };
        if let Some(badge) = &tab.badge {
            badge.bind(move |badge| {
                item.setBadgeValue((!badge.is_empty()).then(|| text(&badge)).as_deref());
            });
        }
        controllers.push(content);
    }
    let bar = UITabBarController::new(mtm);
    bar.setViewControllers(Some(&NSArray::from_retained_slice(&controllers)));
    // On an iPad the tabs can be a sidebar (iOS 18 and newer).
    if bar.respondsToSelector(sel!(setMode:)) {
        bar.setMode(UITabBarControllerMode::TabSidebar);
    }
    if let Some(selected) = tabs.selected {
        let delegate = TabsDelegate::new(selected, mtm);
        bar.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // The controller does not keep its delegate alive.
        on_cleanup(move || drop(delegate));
        let (target, last) = (bar.clone(), controllers.len().saturating_sub(1));
        effect(move || target.setSelectedIndex(selected.get().min(last)));
    }
    Retained::into_super(bar)
}

/// Builds a `Stack`.
pub(crate) fn build_stack(stack: &crate::Stack) -> Retained<UIViewController> {
    let mtm = main_thread();
    let (first, _) = screen("", &stack.children, mtm);
    follow_header(&first, stack.header, mtm);
    let navigation = UINavigationController::initWithRootViewController(UINavigationController::alloc(mtm), &first);
    if stack.hide_header {
        navigation.setNavigationBarHidden_animated(true, false);
        keep_swipe_back(&navigation, mtm);
    }
    Retained::into_super(navigation)
}

define_class!(
    /// Shows a controller, such as that of a `Stack`, among other views.
    // SAFETY: UIView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideControllerView"]
    #[ivars = Retained<UIViewController>]
    struct ControllerView;

    impl ControllerView {
        #[unsafe(method(didMoveToWindow))]
        fn moved_to_window(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), didMoveToWindow] };
            let inner = self.ivars();
            if self.window().is_none() || inner.parentViewController().is_some() {
                return;
            }
            // UIKit wants to know which controller is around it.
            let mut next = self.nextResponder();
            while let Some(responder) = next {
                if let Some(outer) = responder.downcast_ref::<UIViewController>() {
                    outer.addChildViewController(inner);
                    inner.didMoveToParentViewController(Some(outer));
                    return;
                }
                next = responder.nextResponder();
            }
        }
    }
);

impl ControllerView {
    fn holding(controller: Retained<UIViewController>, mtm: MainThreadMarker) -> Retained<UIView> {
        let this = Self::alloc(mtm).set_ivars(controller.clone());
        // SAFETY: `init` is UIView's designated no-argument initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        if let Some(view) = controller.view() {
            fill(&view, &this);
            this.addSubview(&view);
        }
        on_cleanup(move || {
            // Its screens have a parent, so they would think they are open.
            let screens = controller.downcast_ref::<UINavigationController>().map(|stack| stack.viewControllers());
            for screen in screens.iter().flatten() {
                let view = screen.view().and_then(|view| view.downcast::<ScreenView>().ok());
                drop(view.and_then(|view| view.ivars().scope.take()));
            }
            controller.willMoveToParentViewController(None);
            controller.removeFromParentViewController();
        });
        Retained::into_super(this)
    }
}

/// Turns the app's root element into the controller that shows it.
fn controller(node: &Node, mtm: MainThreadMarker) -> Retained<UIViewController> {
    match node {
        Node::Tabs(tabs) => late::tabs(tabs),
        Node::Stack(stack) => late::stack(stack),
        Node::Fragment(children) if children.len() == 1 => controller(&children[0], mtm),
        Node::Dynamic(dynamic) => {
            // Whole layouts that replace each other, such as one for phones
            // and one for tablets, inside a controller that stays.
            let holder = UIViewController::new(mtm);
            let (target, dynamic) = (holder.clone(), dynamic.clone());
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                for old in &target.childViewControllers() {
                    old.willMoveToParentViewController(None);
                    if let Some(view) = old.view() {
                        view.removeFromSuperview();
                    }
                    old.removeFromParentViewController();
                }
                children_scope.replace(None);
                let (shown, scope) = Scope::run(|| match nodes.as_slice() {
                    [single] => controller(single, mtm),
                    many => screen("", many, mtm).0,
                });
                children_scope.replace(Some((scope, state)));
                target.addChildViewController(&shown);
                if let (Some(space), Some(view)) = (target.view(), shown.view()) {
                    fill(&view, &space);
                    space.addSubview(&view);
                }
                shown.didMoveToParentViewController(Some(&target));
            });
            holder
        }
        other => screen("", std::slice::from_ref(other), mtm).0,
    }
}

/// Connects the system, so that the app's `main` can already use it. Called by
/// the code `#[uxide::main]` generates.
pub fn begin() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    crate::tasks::set_call_home(|| {
        let go_on = RcBlock::new(crate::tasks::run_ready);
        // SAFETY: the block captures nothing, so any thread may run it.
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&go_on) };
    });
    set_platform(Rc::new(Ios { mtm }));
    #[cfg(target_abi = "macabi")]
    mac::begin();
}

/// Hands a message to what `ready` sets up, the function marked `#[uxide::wake]`. The app may have no screen,
/// and the program for messages never has one.
///
/// # Safety
///
/// `message` is a C string, and `done` takes `context` from the main thread, once.
pub unsafe fn wake(
    ready: fn(),
    message: *const c_char,
    context: *mut c_void,
    done: extern "C" fn(*mut c_void, *const c_char),
) {
    thread_local! {
        static IS_READY: Cell<bool> = const { Cell::new(false) };
    }
    if MainThreadMarker::new().is_none() {
        return;
    }
    // SAFETY: the caller's promise.
    let message = unsafe { CStr::from_ptr(message) }.to_string_lossy().into_owned();
    // An app that runs is ready: its `main` has called the same function. Beginning again would take away the routes
    // of its screens, and no address would open any more.
    let app_runs = crate::platform::try_platform().is_some();
    if !IS_READY.replace(true) && !app_runs {
        begin();
        guard(ready);
    }
    guard(|| {
        crate::wake::woken(&message, move |answer| {
            let answer = CString::new(answer).unwrap_or_default();
            done(context, answer.as_ptr());
        });
    });
}

/// Runs the root component once and returns the controller that shows it.
pub fn mount(root: impl FnOnce() -> Node, mtm: MainThreadMarker) -> Retained<UIViewController> {
    begin();
    if language::is_known() {
        // The app may have other languages than the system.
        if let Some(modules) = AnyClass::get(c"UxideModules") {
            // SAFETY: a class method of the generated project with this argument.
            let () = unsafe { msg_send![modules, turn: right_to_left()] };
        }
    }
    // The first guess; `SizeView` corrects it when the app has only a part of
    // the screen.
    #[cfg(not(target_abi = "macabi"))]
    #[allow(deprecated)]
    let CGSize { width, height } = UIScreen::mainScreen(mtm).bounds().size;
    #[cfg(target_abi = "macabi")]
    let CGSize { width, height } = mac::first_size();
    set_window_size(width, height);
    // SAFETY: called on the main thread; the traits are read at once.
    let traits = unsafe { UITraitCollection::currentTraitCollection() };
    report_text_size(&traits);

    // If a version of the app is already running, this is a hot reload: the
    // new version's signals take over the values of the old one's.
    let reloading = APP_SCOPE.with_borrow(Option::is_some);
    if reloading {
        hot::begin();
    } else {
        receive_events();
    }
    set_reduced_motion(UIAccessibilityIsReduceMotionEnabled());
    let mut mounted = None;
    guard(|| {
        let (controller, scope) = Scope::run(|| {
            let controller = controller(&root(), mtm);
            follow_theme(&controller);
            controller
        });
        // Replacing the scope stops the previous version's effects.
        APP_SCOPE.set(Some(scope));
        mounted = Some(controller);
    });
    if reloading {
        // After the caller has shown the new controller.
        finish_reload();
    }
    let controller = mounted.unwrap_or_else(|| {
        // The root component panicked: show why instead of a blank screen.
        let message = EARLY_ERROR.take().unwrap_or_default();
        let node = Node::Text(crate::Text::new().text(message).color(Color::Danger));
        screen("", &[Node::View(crate::View::new().padding(24).child(node))], mtm).0
    });
    if let Some(space) = controller.view() {
        let size = SizeView::new(mtm);
        size.setUserInteractionEnabled(false);
        fill(&size, &space);
        space.insertSubview_atIndex(&size, 0);
    }
    ROOT.set(Some(controller.clone()));
    controller
}

/// Ends the app's effects, timers and connections before the program ends.
#[cfg(target_abi = "macabi")]
fn end() {
    for sheet in SHEETS.take() {
        drop(sheet.screen.ivars().scope.take());
    }
    COVERS.take();
    drop(APP_SCOPE.take());
}

/// Calls `run` with the text that comes with a system-wide notification.
fn observe(name: &str, run: impl Fn(String) + 'static) {
    let received = RcBlock::new(move |notification: NonNull<NSNotification>| {
        // SAFETY: the notification is valid for the duration of the call.
        let object = unsafe { notification.as_ref() }.object();
        let value = object.and_then(|value| value.downcast::<NSString>().ok()).map(|value| value.to_string());
        guard(|| run(value.unwrap_or_default()));
    });
    // SAFETY: the block is valid, and these notifications are posted on the
    // main thread, where the block then runs. The center keeps it for as long
    // as the app lives.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
            Some(&text(name)),
            None,
            None,
            &received,
        );
    }
}

/// Follows what the system tells the app: links, passed on by the Swift side,
/// and whether the app is in front.
fn receive_events() {
    observe("UxideOpenLink", |link| {
        crate::router::open_link(&link);
    });
    if let Some(mtm) = MainThreadMarker::new()
        && UIApplication::sharedApplication(mtm).applicationState() == UIApplicationState::Background
    {
        // A call was answered on a locked phone.
        set_app_state(AppState::Background);
    }
    observe("UIApplicationDidBecomeActiveNotification", |_| set_app_state(AppState::Active));
    observe("UIApplicationWillResignActiveNotification", |_| set_app_state(AppState::Covered));
    observe("UIApplicationDidEnterBackgroundNotification", |_| set_app_state(AppState::Background));
    observe("UIApplicationWillEnterForegroundNotification", |_| set_app_state(AppState::Covered));
    // SAFETY: a name that UIKit gives out, and that never changes.
    let less_motion = unsafe { UIAccessibilityReduceMotionStatusDidChangeNotification };
    observe(&less_motion.to_string(), |_| set_reduced_motion(UIAccessibilityIsReduceMotionEnabled()));
    observe("UIKeyboardWillShowNotification", |_| set_keyboard_visible(true));
    observe("UIKeyboardWillHideNotification", |_| set_keyboard_visible(false));
    // From one field to the next the ones above come in any order.
    observe("UIKeyboardDidShowNotification", |_| set_keyboard_visible(true));
    observe("UIKeyboardDidHideNotification", |_| set_keyboard_visible(false));
}

/// Mounts the component passed to [`crate::launch`] and returns its root
/// `UIViewController *` with a +1 retain count, or null if nothing was
/// launched or this is not the main thread. Called by the code
/// `#[uxide::main]` generates.
pub fn mount_launched() -> *mut c_void {
    let Some(mtm) = MainThreadMarker::new() else {
        return null_mut();
    };
    let Some(root) = crate::take_launched() else {
        return null_mut();
    };
    Retained::into_raw(mount(root, mtm)).cast()
}

// ---------------------------------------------------------------------------
// Platform services
// ---------------------------------------------------------------------------

struct Ios {
    mtm: MainThreadMarker,
}

type Cover = (u64, Retained<UIWindow>, Retained<UIViewController>);

struct OpenSheet {
    id: u64,
    over_cover: bool,
    controller: Retained<UIViewController>,
    screen: Retained<ScreenView>,
    watcher: Retained<SheetWatcher>,
}

thread_local! {
    /// The screens over everything, each in a window of its own.
    static COVERS: RefCell<Vec<Cover>> = const { RefCell::new(Vec::new()) };
    /// The open sheets, topmost last.
    static SHEETS: RefCell<Vec<Rc<OpenSheet>>> = const { RefCell::new(Vec::new()) };
}

define_class!(
    /// Tells when the user has closed a sheet.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideSheetWatcher"]
    #[ivars = u64]
    struct SheetWatcher;

    unsafe impl NSObjectProtocol for SheetWatcher {}

    unsafe impl UIAdaptivePresentationControllerDelegate for SheetWatcher {
        #[unsafe(method(presentationControllerDidDismiss:))]
        fn dismissed(&self, _sheet: &UIPresentationController) {
            let id = *self.ivars();
            guard(|| {
                crate::sheets::close_by_user(id);
            });
        }
    }

    unsafe impl UISheetPresentationControllerDelegate for SheetWatcher {}
);

/// The stack that is on screen in a controller: the last one, or the one inside
/// the top screen of another.
fn stack_in(controller: &UIViewController) -> Option<Retained<UINavigationController>> {
    if let Some(tabs) = controller.downcast_ref::<UITabBarController>() {
        // SAFETY: called on the main thread; the controller is alive.
        return stack_in(&*unsafe { tabs.selectedViewController() }?);
    }
    if let Some(stack) = controller.downcast_ref::<UINavigationController>() {
        let inner = stack.topViewController().and_then(|top| stack_in(&top));
        return Some(inner.unwrap_or_else(|| stack.retain()));
    }
    controller.childViewControllers().to_vec().iter().rev().find_map(|child| stack_in(child))
}

/// Closes the sheet on top as the user would, unless the app holds it or a dialog is over it.
/// Returns whether there was one.
#[cfg(target_abi = "macabi")]
fn close_top_sheet() -> bool {
    let top = SHEETS.with_borrow(|sheets| sheets.last().cloned());
    let Some(top) = top.filter(|top| top.controller.presentedViewController().is_none()) else {
        return false;
    };
    if !top.controller.isModalInPresentation() {
        crate::sheets::dismiss();
    }
    true
}

/// The window with the app itself, below the covers.
fn app_window() -> Option<Retained<UIWindow>> {
    ROOT.with_borrow(Clone::clone)?.view()?.window()
}

impl OpenSheet {
    /// Says how high the sheet is. UIKit forgets it when the sheet closes.
    fn prepare(&self, mtm: MainThreadMarker) {
        if ON_MAC && self.screen.ivars().content.borrow().is_some() {
            // There it is a window of its own, which does not know these heights.
            self.screen.fit_window(&self.controller);
        }
        let Some(sheet) = self.controller.sheetPresentationController() else {
            return;
        };
        let detents = if self.screen.ivars().content.borrow().is_some() {
            // The sheet keeps the block, and the screen keeps the sheet.
            let screen = Weak::from_retained(&self.screen);
            let window = ROOT.with_borrow(|root| root.as_ref().and_then(|root| root.view()));
            let width = window.map_or(0.0, |window| window.bounds().size.width);
            let height = RcBlock::new(
                move |context: NonNull<ProtocolObject<dyn UISheetPresentationControllerDetentResolutionContext>>| {
                    // SAFETY: valid for the duration of the call.
                    let most = unsafe { context.as_ref() }.maximumDetentValue();
                    let content = screen.load().and_then(|screen| {
                        let own = screen.safeAreaLayoutGuide().layoutFrame().size.width;
                        screen.content_height(if own > 0.0 { own } else { width })
                    });
                    // UIKit makes lower ones smaller, and cuts what is in them.
                    const LEAST: f64 = 120.0;
                    content.unwrap_or(most).max(LEAST).min(most)
                },
            );
            vec![UISheetPresentationControllerDetent::customDetentWithIdentifier_resolver(None, &height, mtm)]
        } else {
            // Half the screen first; dragging up gives the content the rest.
            vec![
                UISheetPresentationControllerDetent::mediumDetent(mtm),
                UISheetPresentationControllerDetent::largeDetent(mtm),
            ]
        };
        sheet.setDetents(&NSArray::from_retained_slice(&detents));
        // Nobody pulls at it with a mouse.
        sheet.setPrefersGrabberVisible(!ON_MAC);
        // SAFETY: the watcher lives in `SHEETS` for as long as the sheet is open.
        unsafe { sheet.setDelegate(Some(ProtocolObject::from_ref(&*self.watcher))) };
    }
}

/// On an iPad and a Mac some screens of the system are bubbles, and UIKit ends an app that does not
/// say what they point at.
fn point_at_middle(shown: &UIViewController, over: &UIViewController) {
    if let (Some(bubble), Some(view)) = (shown.popoverPresentationController(), over.view()) {
        let CGSize { width, height } = view.bounds().size;
        let middle = CGPoint::new(width / 2.0, height / 2.0);
        bubble.setSourceView(Some(&view));
        bubble.setSourceRect(CGRect::new(middle, CGSize::new(0.0, 0.0)));
        bubble.setPermittedArrowDirections(UIPopoverArrowDirection::empty());
    }
}

impl SheetWatcher {
    fn new(id: u64, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(id);
        // SAFETY: `init` is NSObject's designated initializer.
        unsafe { msg_send![super(this), init] }
    }
}

impl Ios {
    /// Gives a dialog of the system the app's appearance, which it does not
    /// take from the screen below it.
    fn dress(&self, controller: &UIViewController) {
        controller.setOverrideUserInterfaceStyle(interface_style(untrack(theme_mode)));
    }

    /// The navigation stack the user is looking at.
    fn navigation(&self) -> Option<Retained<UINavigationController>> {
        let in_sheets = |over_cover: bool| {
            SHEETS.with_borrow(|sheets| {
                let open = sheets.iter().rev().filter(|sheet| sheet.over_cover == over_cover);
                let open = open.filter(|sheet| sheet.controller.presentingViewController().is_some());
                open.map(|sheet| sheet.controller.clone()).find_map(|controller| stack_in(&controller))
            })
        };
        let in_covers = || COVERS.with_borrow(|covers| covers.iter().rev().find_map(|(_, _, cover)| stack_in(cover)));
        in_sheets(true)
            .or_else(in_covers)
            .or_else(|| in_sheets(false))
            .or_else(|| stack_in(&*ROOT.with_borrow(Clone::clone)?))
    }

    /// The controller on top: the root, or whatever is presented over it.
    fn top(&self) -> Option<Retained<UIViewController>> {
        self.top_of(true)
    }

    /// Keeps screen readers out of the app while something covers it.
    fn shut_under_covers(&self) {
        let is_covered = COVERS.with_borrow(|covers| !covers.is_empty());
        if let Some(window) = app_window() {
            window.setAccessibilityElementsHidden(is_covered, self.mtm);
        }
    }

    /// The controller on top of a cover, or on top of the app under it.
    fn top_of(&self, over_cover: bool) -> Option<Retained<UIViewController>> {
        let cover = COVERS.with_borrow(|covers| covers.last().map(|(_, _, controller)| controller.clone()));
        let mut top = cover.filter(|_| over_cover).or_else(|| ROOT.with_borrow(Clone::clone))?;
        while let Some(presented) = top.presentedViewController() {
            top = presented;
        }
        Some(top)
    }

    /// Builds a screen that owns its signals and effects; a sheet or a cover
    /// without a title. `fits` as for [`screen_of`].
    fn owned_screen(
        &self,
        title: Option<String>,
        fits: bool,
        build: BuildScreen,
    ) -> (Retained<UIViewController>, Retained<ScreenView>) {
        let mtm = self.mtm;
        let ((controller, host), scope) = Scope::run(|| {
            let Some(title) = title else {
                let (controller, host) = screen_of("", &[build()], fits, mtm);
                follow_theme(&controller);
                follow_theme_around(&controller);
                return (controller, host);
            };
            let (header, node) = Header::build(title, build);
            let (controller, host) = screen("", &[node], mtm);
            follow_theme(&controller);
            follow_header(&controller, header, mtm);
            (controller, host)
        });
        *host.ivars().scope.borrow_mut() = Some(scope);
        (controller, host)
    }

    /// Presents a sheet on top, once one that is on its way out is gone: UIKit
    /// ignores the call before that.
    fn present(&self, sheet: Rc<OpenSheet>, animated: bool) {
        let Some(top) = self.top_of(sheet.over_cover) else {
            return;
        };
        let is_moving = top.isBeingDismissed() || top.isBeingPresented();
        if is_moving && top.view().is_some_and(|view| view.window().is_some()) {
            let mtm = self.mtm;
            return self.timeout(30, Box::new(move || Ios { mtm }.present(sheet, animated)));
        }
        // Closed again before it had its turn.
        if !SHEETS.with_borrow(|sheets| sheets.iter().any(|open| Rc::ptr_eq(open, &sheet))) {
            return;
        }
        sheet.prepare(self.mtm);
        top.presentViewController_animated_completion(&sheet.controller, animated && self.is_seen(), None);
    }

    /// Whether anybody can see a change. Behind other apps an animation does not end, and the screens that come
    /// after it are lost.
    fn is_seen(&self) -> bool {
        UIApplication::sharedApplication(self.mtm).applicationState() != UIApplicationState::Background
    }

    fn needs_stack(&self, what: &str) {
        self.show_error(&format!(
            "`{what}` needs a `Stack`: wrap the screen (or the tab's content) in `Stack {{ ... }}`."
        ));
    }
}

/// On any thread.
pub(crate) fn folder(kind: Folder) -> Option<PathBuf> {
    let place = match kind {
        Folder::Data => "Library/Application Support",
        Folder::Cache => "Library/Caches",
    };
    // On a Mac nothing deletes the files of the test before, so each start gets a new folder in
    // the one for temporary files, which macOS empties. `UxideSQLite.swift` does the same.
    if ON_MAC && std::env::var_os("UXIDE_TEST_NAME").is_some() {
        let own = format!("uxidetest-{}", std::process::id());
        return Some(PathBuf::from(NSTemporaryDirectory().to_string()).join(own).join(place));
    }
    // An app with a program for messages of a server shares its files with that.
    if kind == Folder::Data
        && let Some(modules) = AnyClass::get(c"UxideModules")
    {
        // SAFETY: a class method of UxideModules.swift, which returns a string or nothing.
        let shared: Option<Retained<NSString>> = unsafe { msg_send![modules, sharedFolder] };
        if let Some(shared) = shared {
            return Some(PathBuf::from(shared.to_string()));
        }
    }
    Some(PathBuf::from(NSHomeDirectory().to_string()).join(place))
}

impl Platform for Ios {
    fn push(&self, title: String, build: BuildScreen) {
        let Some(navigation) = self.navigation() else {
            return self.needs_stack("push");
        };
        navigation.pushViewController_animated(&self.owned_screen(Some(title), false, build).0, self.is_seen());
    }

    fn pop(&self) {
        if let Some(navigation) = self.navigation() {
            navigation.popViewControllerAnimated(self.is_seen());
        }
    }

    fn pop_to_root(&self) {
        if let Some(navigation) = self.navigation() {
            navigation.popToRootViewControllerAnimated(self.is_seen());
        }
    }

    fn replace(&self, title: String, build: BuildScreen) {
        let Some(navigation) = self.navigation() else {
            return self.needs_stack("replace");
        };
        let screens = NSArray::from_retained_slice(&[self.owned_screen(Some(title), false, build).0]);
        navigation.setViewControllers_animated(&screens, false);
    }

    fn cover(&self, id: u64, build: BuildScreen) {
        let application = UIApplication::sharedApplication(self.mtm);
        let scene = application.connectedScenes().iter().find_map(|scene| scene.downcast::<UIWindowScene>().ok());
        let Some(scene) = scene else {
            return;
        };
        self.hide_keyboard();
        let (controller, _) = self.owned_screen(None, false, build);
        // A window of its own is over everything, also over sheets.
        let window = UIWindow::initWithWindowScene(UIWindow::alloc(self.mtm), &scene);
        window.setRootViewController(Some(&controller));
        // SAFETY: a constant exported by UIKit.
        window.setWindowLevel(unsafe { UIWindowLevelAlert } - 1.0);
        window.setAccessibilityViewIsModal(true, self.mtm);
        window.makeKeyAndVisible();
        COVERS.with_borrow_mut(|covers| covers.push((id, window, controller)));
        self.shut_under_covers();
    }

    fn uncover(&self, id: u64) {
        let gone = COVERS.with_borrow_mut(|covers| {
            let position = covers.iter().position(|(own, ..)| *own == id)?;
            Some(covers.remove(position))
        });
        let Some((_, window, _)) = gone else {
            return;
        };
        window.setHidden(true);
        // UIKit may keep the window for a while, and the screens in it would go on.
        window.setRootViewController(None);
        let below = COVERS.with_borrow(|covers| covers.last().map(|(_, window, _)| window.clone()));
        if let Some(below) = below.or_else(app_window) {
            below.makeKeyWindow();
        }
        self.shut_under_covers();
    }

    fn sheet(&self, id: u64, over_cover: bool, build: BuildScreen) {
        let (controller, screen) = self.owned_screen(None, true, build);
        let sheet = Rc::new(OpenSheet { id, over_cover, controller, screen, watcher: SheetWatcher::new(id, self.mtm) });
        SHEETS.with_borrow_mut(|sheets| sheets.push(sheet.clone()));
        self.present(sheet, true);
    }

    fn dismiss_sheet(&self, id: u64) {
        let (closed, above) = SHEETS.with_borrow_mut(|sheets| {
            let Some(position) = sheets.iter().position(|sheet| sheet.id == id) else {
                return (None, Vec::new());
            };
            let closed = sheets.remove(position);
            (Some(closed), sheets[position..].to_vec())
        });
        // Without one the user has closed it already.
        let Some(under) = closed.and_then(|closed| closed.controller.presentingViewController()) else {
            return;
        };
        if above.is_empty() {
            return under.dismissViewControllerAnimated_completion(self.is_seen(), None);
        }
        // UIKit closes everything above it too, so that comes back.
        let mtm = self.mtm;
        let again = RcBlock::new(move || {
            for sheet in &above {
                Ios { mtm }.present(sheet.clone(), false);
            }
        });
        under.dismissViewControllerAnimated_completion(false, Some(&again));
    }

    fn hold_sheet(&self, id: u64, held: bool) {
        SHEETS.with_borrow(|sheets| {
            if let Some(sheet) = sheets.iter().find(|sheet| sheet.id == id) {
                sheet.controller.setModalInPresentation(held);
            }
        });
    }

    fn timeout(&self, milliseconds: u32, done: Box<dyn FnOnce()>) {
        let done = Cell::new(Some(done));
        let fire = RcBlock::new(move |_timer: NonNull<NSTimer>| {
            if let Some(done) = done.take() {
                guard(done);
            }
        });
        // SAFETY: `fire` is a valid block; the run loop keeps the timer.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_repeats_block(f64::from(milliseconds) / 1000.0, false, &fire);
        }
    }

    fn frame(&self, done: Box<dyn FnOnce(f64)>) {
        FRAMES.with(|frames| {
            let (target, link) = frames.get_or_init(|| {
                let target = FrameTarget::alloc(self.mtm).set_ivars(Frames::default());
                // SAFETY: `init` is NSObject's designated initializer.
                let target: Retained<FrameTarget> = unsafe { msg_send![super(target), init] };
                // SAFETY: the target has the method, with this argument.
                let link = unsafe { CADisplayLink::displayLinkWithTarget_selector(&target, sel!(frame:)) };
                // SAFETY: the mode is a constant. It also covers scrolling.
                unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
                (target, link)
            });
            target.ivars().borrow_mut().push(done);
            link.setPaused(false);
        });
    }

    fn now(&self) -> f64 {
        // Seconds since the device started, which never jumps backwards.
        NSProcessInfo::processInfo().systemUptime() * 1000.0
    }

    fn local_time(&self, at: Option<f64>) -> String {
        let format = NSDateFormatter::new();
        // Without this the user's own calendar and digits would be used.
        format.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&text("en_US_POSIX"))));
        format.setDateFormat(Some(&text("yyyy-MM-dd'T'HH:mm")));
        let moment = at.map_or_else(NSDate::now, |at| NSDate::dateWithTimeIntervalSince1970(at / 1000.0));
        format.stringFromDate(&moment).to_string()
    }

    fn locale(&self) -> String {
        NSLocale::preferredLanguages().firstObject().map_or_else(|| "en".to_string(), |language| language.to_string())
    }

    fn share(&self, value: &str) {
        let Some(top) = self.top() else {
            return;
        };
        let value = text(value);
        let items = NSArray::<AnyObject>::from_slice(&[&**value]);
        // SAFETY: the items are strings, which the share sheet accepts.
        let share = unsafe {
            UIActivityViewController::initWithActivityItems_applicationActivities(
                UIActivityViewController::alloc(self.mtm),
                &items,
                None,
            )
        };
        self.dress(&share);
        point_at_middle(&share, &top);
        top.presentViewController_animated_completion(&share, true, None);
    }

    fn http(&self, request: Request, done: HttpDone) {
        drop(self.http_to_stop(request, done));
    }

    fn http_to_stop(&self, request: Request, done: HttpDone) -> Box<dyn FnOnce()> {
        let Some(address) = NSURL::URLWithString(&text(&request.url)) else {
            done(Err(format!("Not a valid address: {}", request.url)));
            return Box::new(|| {});
        };
        let native = NSMutableURLRequest::requestWithURL(&address);
        native.setHTTPMethod(&text(&request.method));
        for (name, value) in &request.headers {
            native.setValue_forHTTPHeaderField(Some(&text(value)), &text(name));
        }
        if let Some(body) = &request.body {
            native.setHTTPBody(Some(&NSData::with_bytes(body)));
        }
        let done = Cell::new(Some(done));
        let handler = RcBlock::new(move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
            // Runs on a background thread: only copy plain data here.
            // SAFETY: the pointers are valid or null for the duration of the call.
            let result = unsafe {
                match (error.as_ref(), data.as_ref()) {
                    (Some(error), _) => Err(error.localizedDescription().to_string()),
                    (None, data) => {
                        let answer = response.as_ref().and_then(|answer| answer.downcast_ref::<NSHTTPURLResponse>());
                        let headers = answer.map(|answer| {
                            let (names, values) = answer.allHeaderFields().to_vecs();
                            let text = |value: Retained<AnyObject>| {
                                value.downcast::<NSString>().map(|text| text.to_string()).unwrap_or_default()
                            };
                            names.into_iter().map(text).zip(values.into_iter().map(text)).collect()
                        });
                        Ok(Response {
                            status: answer.map_or(200, |answer| answer.statusCode() as u16),
                            body: data.map(NSData::to_vec).unwrap_or_default(),
                            headers: headers.unwrap_or_default(),
                        })
                    }
                }
            };
            // Hand the answer to the app on the main thread.
            let answer = Cell::new(Some((done.take(), result)));
            let deliver = RcBlock::new(move || {
                if let Some((Some(done), result)) = answer.take() {
                    guard(|| done(result));
                }
            });
            // SAFETY: `deliver` is a valid block; the queue copies it.
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&deliver) };
        });
        // SAFETY: `handler` is a valid block with the signature the session expects.
        let task = unsafe { NSURLSession::sharedSession().dataTaskWithRequest_completionHandler(&native, &handler) };
        task.resume();
        Box::new(move || task.cancel())
    }

    fn asset(&self, path: &str) -> String {
        // On an iPhone this is the bundle itself, on a Mac a folder in it.
        let bundle = NSBundle::mainBundle().resourceURL().and_then(|url| url.absoluteString());
        format!("{}assets/{path}", bundle.map(|url| url.to_string()).unwrap_or_default())
    }

    fn folder(&self, kind: Folder) -> Option<PathBuf> {
        folder(kind)
    }

    fn storage_get(&self, key: &str) -> Option<String> {
        NSUserDefaults::standardUserDefaults().stringForKey(&text(key)).map(|value| value.to_string())
    }

    fn storage_set(&self, key: &str, value: Option<&str>) {
        let defaults = NSUserDefaults::standardUserDefaults();
        match value {
            // SAFETY: an NSString is a valid property-list value.
            Some(value) => unsafe { defaults.setObject_forKey(Some(&text(value)), &text(key)) },
            None => defaults.removeObjectForKey(&text(key)),
        }
    }

    fn open_app_settings(&self) {
        // SAFETY: a constant of UIKit.
        let address = unsafe { UIApplicationOpenSettingsURLString };
        self.open_url(&address.to_string());
    }

    fn open_url(&self, url: &str) {
        if let Some(address) = NSURL::URLWithString(&text(url)) {
            // SAFETY: the options dictionary is empty and there is no completion block.
            unsafe {
                UIApplication::sharedApplication(self.mtm).openURL_options_completionHandler(
                    &address,
                    &NSDictionary::new(),
                    None,
                );
            }
        }
    }

    #[cfg(target_abi = "macabi")]
    fn set_window_title(&self, title: Option<&str>) {
        mac::set_title(title);
    }

    #[cfg(target_abi = "macabi")]
    fn close_window(&self) {
        mac::close();
    }

    fn clipboard_set(&self, value: &str) {
        // SAFETY: the string is a valid, non-null NSString.
        unsafe { UIPasteboard::generalPasteboard().setString(Some(&text(value))) };
    }

    fn hide_keyboard(&self) {
        if let Some(view) = self.top().and_then(|top| top.view()) {
            view.endEditing(true);
        }
    }

    fn forget_pictures(&self) {
        // SAFETY: the cache is used on the main thread alone.
        READY.with(|ready| unsafe { ready.removeAllObjects() });
        // SAFETY: as above.
        MOVING.with(|moving| unsafe { moving.removeAllObjects() });
        if let Some(kept) = PICTURES.with(|session| session.configuration().URLCache()) {
            kept.removeAllCachedResponses();
        }
    }

    fn haptic(&self) {
        // The replacement initializer needs a view; this one still works.
        #[allow(deprecated)]
        let generator = UIImpactFeedbackGenerator::initWithStyle(
            UIImpactFeedbackGenerator::alloc(self.mtm),
            UIImpactFeedbackStyle::Light,
        );
        generator.impactOccurred();
    }

    fn dialog(&self, dialog: &Dialog, confirmed: Option<Confirmed>) {
        let Some(root) = ROOT.with_borrow(Clone::clone) else {
            return;
        };
        let message = (!dialog.message.is_empty()).then(|| text(&dialog.message));
        let alert = UIAlertController::alertControllerWithTitle_message_preferredStyle(
            Some(&text(&dialog.title)),
            message.as_deref(),
            UIAlertControllerStyle::Alert,
            self.mtm,
        );
        self.dress(&alert);
        let add = |label: &str, style: UIAlertActionStyle, handler: Option<Confirmed>| {
            let handler = handler.map(|handler| {
                let handler = Cell::new(Some(handler));
                RcBlock::new(move |_action: NonNull<UIAlertAction>| {
                    if let Some(handler) = handler.take() {
                        guard(handler);
                    }
                })
            });
            alert.addAction(&UIAlertAction::actionWithTitle_style_handler(
                Some(&text(label)),
                style,
                handler.as_deref(),
                self.mtm,
            ));
        };
        let words = words();
        if confirmed.is_some() {
            add(dialog.cancel.as_deref().unwrap_or(&words.cancel), UIAlertActionStyle::Cancel, None);
        }
        let style = if dialog.destructive { UIAlertActionStyle::Destructive } else { UIAlertActionStyle::Default };
        add(dialog.action.as_deref().unwrap_or(&words.ok), style, confirmed);
        // Present from whatever is on top, so a dialog can follow a dialog.
        self.top().unwrap_or(root).presentViewController_animated_completion(&alert, true, None);
    }

    fn native_call(&self, call: NativeCall) -> Cancel {
        let NativeCall { swift: module, function, arguments, reply, .. } = call;
        let Some(modules) = AnyClass::get(c"UxideModules") else {
            reply(r#"{"Err":"this app was built without support for native modules"}"#);
            return Box::new(|| {});
        };
        let reply = RcBlock::new(move |answer: NonNull<NSString>| {
            // SAFETY: Swift passes a string that is valid during the call.
            reply(&unsafe { answer.as_ref() }.to_string());
        });
        // SAFETY: `UxideModules` in RustView.swift has this method. It calls
        // the block only on the main thread, and keeps it as long as needed.
        let running: Option<Retained<NSObject>> = unsafe {
            msg_send![
                modules,
                call: &*text(module),
                function: &*text(function),
                arguments: &*text(&arguments),
                reply: &*reply
            ]
        };
        Box::new(move || {
            if let Some(running) = running {
                // SAFETY: the object is a `UxideCall`, which has this method.
                let () = unsafe { msg_send![&running, cancel] };
            }
        })
    }

    fn show_error(&self, message: &str) {
        if ON_MAC {
            // `uxide run mac` shows it in the terminal too.
            eprintln!("{message}");
        }
        if ROOT.with_borrow(Option::is_none) {
            EARLY_ERROR.set(Some(message.to_string()));
            return;
        }
        self.dialog(&Dialog::new("Something went wrong").message(message), None);
    }
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

/// Calls `handler` when `control` sends `events`, such as a value change.
/// For custom native elements built on a `UIControl`.
pub fn on_event(control: &UIControl, events: UIControlEvents, mtm: MainThreadMarker, handler: impl Fn() + 'static) {
    let block = RcBlock::new(move |_action: NonNull<UIAction>| guard(&handler));
    // SAFETY: `block` is a valid block; UIAction copies it.
    let action = unsafe { UIAction::actionWithHandler(RcBlock::as_ptr(&block), mtm) };
    control.addAction_forControlEvents(&action, events);
}

define_class!(
    /// A scroll view that may take a touch back from a button when it turns
    /// into a drag. By default a UIScrollView never does that for controls.
    // SAFETY: UIScrollView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIScrollView, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideScroller"]
    #[ivars = ScrollState]
    struct Scroller;

    impl Scroller {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            self.place_content();
            fit_gradient(self);
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            // The keyboard has come, or a higher one.
            let height = self.bounds().size.height;
            if height < self.ivars().height.replace(height)
                && let Some(typing) = typing_in(self)
                && let Some(area) = typing.downcast_ref::<UITextView>()
            {
                show_caret(area);
            }
        }

        /// UIKit calls it for the field that gets the keyboard, with no more than the field itself. Its name is
        /// above it, and what is wrong below it.
        #[unsafe(method(scrollRectToVisible:animated:))]
        fn scroll_rect_to_visible(&self, rect: CGRect, animated: bool) {
            let around = if typing_in(self).is_some() { UIFontMetrics::defaultMetrics().scaledValueForValue(32.0) } else { 0.0 };
            let (top, end) = (rect.origin.y, rect.origin.y + rect.size.height);
            let from = (top - around).max(top.min(0.0));
            let to = (end + around).min(end.max(self.contentSize().height));
            let rect = CGRect::new(CGPoint::new(rect.origin.x, from), CGSize::new(rect.size.width, to - from));
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), scrollRectToVisible: rect, animated: animated] };
        }

        #[unsafe(method(touchesShouldCancelInContentView:))]
        fn touches_should_cancel(&self, view: &UIView) -> bool {
            // SAFETY: calls the method this one overrides.
            let usually: bool = unsafe { msg_send![super(self), touchesShouldCancelInContentView: view] };
            usually || view.downcast_ref::<UIButton>().is_some()
        }
    }
);

/// What the user types into, if it is in `view`.
fn typing_in(view: &UIView) -> Option<Retained<UIView>> {
    if view.isFirstResponder() {
        return Some(view.retain());
    }
    view.subviews().iter().find_map(|inside| typing_in(&inside))
}

/// Scrolls to where the user types. UIKit does that for a `UITextField`, but for a `UITextView` only inside of it.
fn show_caret(area: &UITextView) {
    let area = area.retain();
    // The text that was just typed has made it higher, and that is laid out first.
    crate::after(0, move || {
        let mut next = area.superview();
        while let Some(view) = next {
            if let Some(scroll) = view.downcast_ref::<Scroller>() {
                let Some(place) = area.selectedTextRange().filter(|_| area.isFirstResponder()) else { return };
                scroll.layoutIfNeeded();
                let caret = area.caretRectForPosition(&place.end());
                return scroll.scrollRectToVisible_animated(area.convertRect_toView(caret, Some(scroll)), true);
            }
            next = view.superview();
        }
    });
}

struct ScrollState {
    content: Retained<BoxView>,
    /// The size the content was placed for; `None` after it changed.
    placed: Cell<Option<CGSize>>,
    /// As it was laid out last.
    height: Cell<f64>,
    position: Position,
}

/// What is asked of the position of something that scrolls.
struct Position {
    sticks: bool,
    /// Whether the end was in view before the last change.
    at_end: Cell<bool>,
    wanted: Cell<Option<ScrollTo>>,
}

impl Position {
    fn new(scrolling: &Scrolling) -> Position {
        Position { sticks: scrolling.stick_to_end, at_end: Cell::new(true), wanted: Cell::new(None) }
    }

    /// Lets a handle move `scroll` once it has been laid out.
    fn follow(scrolling: &Scrolling, scroll: &UIScrollView, position: fn(&UIScrollView) -> Option<&Position>) {
        if let Some(handle) = scrolling.handle {
            let target = scroll.retain();
            handle.bind(move |place| {
                if let Some(position) = position(&target) {
                    position.wanted.set(Some(place));
                }
                changed_inside(&target);
            });
        }
    }
}

/// The furthest that something can be scrolled.
fn end_of(scroll: &UIScrollView) -> f64 {
    let insets = scroll.adjustedContentInset();
    (scroll.contentSize().height + insets.bottom - scroll.bounds().size.height).max(-insets.top)
}

fn scroll_to(scroll: &UIScrollView, place: ScrollTo) {
    let top = -scroll.adjustedContentInset().top;
    let y = match place {
        ScrollTo::Start | ScrollTo::Row(_) => top,
        ScrollTo::End => end_of(scroll),
        ScrollTo::Offset(points) => (top + points).min(end_of(scroll)).max(top),
    };
    scroll.setContentOffset_animated(CGPoint::new(0.0, y), scroll.window().is_some());
}

/// Lets something that scrolls look at its content and its position again.
fn changed_inside(scroll: &UIScrollView) {
    if let Some(scroll) = scroll.downcast_ref::<Scroller>() {
        scroll.ivars().placed.set(None);
    }
    scroll.setNeedsLayout();
}

impl Scroller {
    fn new(content: Retained<BoxView>, scrolling: &Scrolling, mtm: MainThreadMarker) -> Retained<Self> {
        let state = ScrollState {
            content: content.clone(),
            placed: Cell::new(None),
            height: Cell::new(0.0),
            position: Position::new(scrolling),
        };
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `init` is UIView's designated no-argument initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.addSubview(&content);
        Position::follow(scrolling, &this, |scroll| Some(&scroll.downcast_ref::<Scroller>()?.ivars().position));
        this
    }

    /// Makes the content as wide as the scroll view, and at least as high.
    /// Runs again and again while scrolling, so mostly it does nothing.
    fn place_content(&self) {
        let (size, state) = (self.bounds().size, self.ivars());
        let position = &state.position;
        if state.placed.replace(Some(size)) == Some(size) {
            // The user or an animation has moved it.
            return position.at_end.set(self.contentOffset().y >= end_of(self) - 2.0);
        }
        let insets = self.adjustedContentInset();
        let natural = state.content.measure(Space::Exactly(size.width)).height;
        let height = natural.max(size.height - insets.top - insets.bottom);
        let content = CGSize::new(size.width, height);
        state.content.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), content));
        self.setContentSize(content);
        if let Some(place) = position.wanted.take() {
            scroll_to(self, place);
        } else if position.sticks && position.at_end.get() {
            self.setContentOffset(CGPoint::new(0.0, end_of(self)));
        }
    }
}

define_class!(
    /// The invisible button that makes a container tappable. For screen
    /// readers it is the container: it says the texts inside it, or the label.
    // SAFETY: UIButton may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIButton, UIControl, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideTapCatcher"]
    #[ivars = RefCell<Option<String>>]
    struct TapCatcher;

    impl TapCatcher {
        #[unsafe(method_id(accessibilityLabel))]
        fn accessibility_label(&self) -> Option<Retained<NSString>> {
            self.name()
        }
    }
);

impl TapCatcher {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(None));
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
    }

    fn name(&self) -> Option<Retained<NSString>> {
        if let Some(label) = &*self.ivars().borrow() {
            return Some(text(label));
        }
        let mut texts = Vec::new();
        spoken(&*self.superview()?, &mut texts);
        Some(text(&texts.join(", ")))
    }

    /// The catcher of a tappable container.
    fn of(container: &UIView) -> Option<Retained<TapCatcher>> {
        container.subviews().firstObject()?.downcast::<TapCatcher>().ok()
    }
}

/// Collects what a screen reader says for the views in `view`.
fn spoken(view: &UIView, texts: &mut Vec<String>) {
    let mtm = view.mtm();
    for inner in view.subviews().iter() {
        if inner.isHidden() || inner.downcast_ref::<UIControl>().is_some() || TapCatcher::of(&inner).is_some() {
            continue;
        }
        if inner.isAccessibilityElement(mtm) {
            texts
                .extend(inner.accessibilityLabel(mtm).map(|label| label.to_string()).filter(|label| !label.is_empty()));
        } else {
            spoken(&inner, texts);
        }
    }
}

/// Whether there is something in `view` that takes touches of its own.
fn has_controls(view: &UIView) -> bool {
    // Only the container's own catcher does not count; one further in does.
    view.subviews().iter().any(|inner| inner.downcast_ref::<TapCatcher>().is_none() && holds_control(&inner))
}

fn holds_control(view: &UIView) -> bool {
    view.downcast_ref::<UIControl>().is_some()
        || view.downcast_ref::<UIScrollView>().is_some()
        || view.subviews().iter().any(|inner| holds_control(&inner))
}

/// A tappable container is one element for screen readers, unless there are
/// other controls in it.
fn elements_of(container: &UIView) -> Option<Retained<NSArray>> {
    let catcher = TapCatcher::of(container)?;
    (!has_controls(container)).then(|| NSArray::from_slice(&[&***catcher as &AnyObject]))
}

/// Makes a container tappable: it dims while a finger is on it and calls
/// `handler` when the finger lifts inside it. Controls inside the container
/// still get their own touches.
fn on_tap(view: &UIView, mtm: MainThreadMarker, handler: Rc<dyn Fn()>) {
    // An invisible button under the container's content catches the touches
    // that texts and images let through.
    let catcher = TapCatcher::new(mtm);
    catcher.setTranslatesAutoresizingMaskIntoConstraints(false);
    view.insertSubview_atIndex(&catcher, 0);
    catcher.topAnchor().constraintEqualToAnchor(&view.topAnchor()).setActive(true);
    catcher.bottomAnchor().constraintEqualToAnchor(&view.bottomAnchor()).setActive(true);
    catcher.leadingAnchor().constraintEqualToAnchor(&view.leadingAnchor()).setActive(true);
    catcher.trailingAnchor().constraintEqualToAnchor(&view.trailingAnchor()).setActive(true);

    // The container may have an opacity of its own.
    let before = Rc::new(Cell::new(1.0));
    let pressed = view.retain();
    on_event(&catcher, UIControlEvents::TouchDown, mtm, {
        let before = before.clone();
        move || {
            before.set(pressed.alpha());
            pressed.setAlpha(before.get() * PRESSED_ALPHA);
        }
    });
    let released = view.retain();
    let lifted = UIControlEvents::TouchUpInside | UIControlEvents::TouchUpOutside | UIControlEvents::TouchCancel;
    on_event(&catcher, lifted, mtm, move || released.setAlpha(before.get()));
    on_event(&catcher, UIControlEvents::TouchUpInside, mtm, move || handler());
}

struct GestureState {
    happened: Box<dyn Fn(&UIGestureRecognizer)>,
    /// Whether only sideways movements count in something that scrolls.
    is_drag: bool,
}

define_class!(
    /// Hands what a gesture recognizer sees to a closure.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideGesture"]
    #[ivars = GestureState]
    struct Gesture;

    unsafe impl NSObjectProtocol for Gesture {}

    impl Gesture {
        #[unsafe(method(happened:))]
        fn happened(&self, gesture: &UIGestureRecognizer) {
            guard(|| (self.ivars().happened)(gesture));
        }
    }

    unsafe impl UIGestureRecognizerDelegate for Gesture {
        #[unsafe(method(gestureRecognizerShouldBegin:))]
        fn should_begin(&self, gesture: &UIGestureRecognizer) -> bool {
            !self.ivars().is_drag || may_drag(gesture)
        }

        /// A pinch may begin while a finger drags the same container.
        #[unsafe(method(gestureRecognizer:shouldRecognizeSimultaneouslyWithGestureRecognizer:))]
        fn together(&self, gesture: &UIGestureRecognizer, other: &UIGestureRecognizer) -> bool {
            let is_pinch = |gesture: &UIGestureRecognizer| gesture.downcast_ref::<UIPinchGestureRecognizer>().is_some();
            gesture.view() == other.view() && (is_pinch(gesture) || is_pinch(other))
        }
    }
);

/// Whether a movement is a drag: in something that scrolls only a sideways one.
fn may_drag(gesture: &UIGestureRecognizer) -> bool {
    let Some(pan) = gesture.downcast_ref::<UIPanGestureRecognizer>() else {
        return true;
    };
    if pan.numberOfTouches() > 1 {
        return false;
    }
    let mut around = gesture.view().and_then(|view| view.superview());
    while let Some(view) = around {
        if view.downcast_ref::<UIScrollView>().is_some() {
            let speed = pan.velocityInView(Some(&view));
            return speed.x.abs() > speed.y.abs();
        }
        around = view.superview();
    }
    true
}

/// Lets `gesture` on `view` call `happened`, for as long as the screen exists.
fn add_gesture(
    view: &UIView,
    gesture: &UIGestureRecognizer,
    is_drag: bool,
    mtm: MainThreadMarker,
    happened: impl Fn(&UIGestureRecognizer) + 'static,
) {
    let target = Gesture::alloc(mtm).set_ivars(GestureState { happened: Box::new(happened), is_drag });
    // SAFETY: `init` is NSObject's initializer.
    let target: Retained<Gesture> = unsafe { msg_send![super(target), init] };
    // SAFETY: `happened:` takes the recognizer.
    unsafe { gesture.addTarget_action(&target, sel!(happened:)) };
    gesture.setDelegate(Some(ProtocolObject::from_ref(&*target)));
    view.addGestureRecognizer(gesture);
    // The recognizer retains neither: keep it as long as the screen.
    on_cleanup(move || drop(target));
}

fn on_long_press(view: &UIView, handler: Rc<dyn Fn()>, mtm: MainThreadMarker) {
    let press = UILongPressGestureRecognizer::new(mtm);
    add_gesture(view, &press, false, mtm, move |gesture| {
        if gesture.state() == UIGestureRecognizerState::Began {
            Ios { mtm }.haptic();
            handler();
        }
    });
}

fn on_drag(view: &UIView, handler: Rc<dyn Fn(Drag)>, mtm: MainThreadMarker) {
    let pan = UIPanGestureRecognizer::new(mtm);
    // The window stays where it is while the handler moves the view.
    let own = view.retain();
    add_gesture(view, &pan, true, mtm, move |gesture| {
        let Some(pan) = gesture.downcast_ref::<UIPanGestureRecognizer>() else {
            return;
        };
        let space = own.window();
        let CGPoint { x, y } = pan.translationInView(space.as_deref().map(|window| &**window));
        let state = pan.state();
        handler(Drag {
            x,
            y,
            done: ![UIGestureRecognizerState::Began, UIGestureRecognizerState::Changed].contains(&state),
        });
    });
}

fn on_pinch(view: &UIView, handler: Rc<dyn Fn(Pinch)>, mtm: MainThreadMarker) {
    let pinch = UIPinchGestureRecognizer::new(mtm);
    add_gesture(view, &pinch, false, mtm, move |gesture| {
        let Some(pinch) = gesture.downcast_ref::<UIPinchGestureRecognizer>() else {
            return;
        };
        let state = pinch.state();
        if state == UIGestureRecognizerState::Began {
            // The second finger ends a drag: this cancels it.
            for other in pinch.view().and_then(|view| view.gestureRecognizers()).iter().flatten() {
                if other.downcast_ref::<UIPanGestureRecognizer>().is_some() {
                    other.setEnabled(false);
                    other.setEnabled(true);
                }
            }
        }
        let done = ![UIGestureRecognizerState::Began, UIGestureRecognizerState::Changed].contains(&state);
        handler(Pinch { scale: pinch.scale(), done });
    });
}

/// Adds the system's wheel for pulling down to something that scrolls.
fn on_refresh(scroll: &UIScrollView, refresh: &Refresh, mtm: MainThreadMarker) {
    if ON_MAC {
        // UIKit has no such wheel on a Mac, and nobody pulls with a mouse.
        return;
    }
    let wheel = UIRefreshControl::new(mtm);
    let turning = wheel.clone();
    if let Some(pulled) = refresh.connect(move || turning.endRefreshing()) {
        on_event(&wheel, UIControlEvents::ValueChanged, mtm, pulled);
        scroll.setRefreshControl(Some(&wheel));
    }
}

define_class!(
    /// Tells a signal what a multi-line text field holds.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideTextViewDelegate"]
    #[ivars = (Option<Signal<String>>, Box<dyn Fn(bool)>)]
    struct TextViewDelegate;

    unsafe impl NSObjectProtocol for TextViewDelegate {}

    unsafe impl UIScrollViewDelegate for TextViewDelegate {}

    unsafe impl UITextViewDelegate for TextViewDelegate {
        #[unsafe(method(textViewDidChange:))]
        fn changed(&self, field: &UITextView) {
            changed(field);
            show_caret(field);
            if let Some(value) = self.ivars().0 {
                let typed = field.text().to_string();
                guard(|| value.set(typed));
            }
        }

        #[unsafe(method(textViewDidBeginEditing:))]
        #[cfg_attr(target_abi = "macabi", allow(unused_variables))]
        fn focused(&self, field: &UITextView) {
            #[cfg(not(target_abi = "macabi"))]
            leave_by_tap(field);
            show_caret(field);
            guard(|| (self.ivars().1)(true));
        }

        #[unsafe(method(textViewDidEndEditing:))]
        fn left(&self, _field: &UITextView) {
            guard(|| (self.ivars().1)(false));
        }
    }
);

// ---------------------------------------------------------------------------
// Lists
// ---------------------------------------------------------------------------

struct ListState {
    count: Cell<usize>,
    row: Option<Rc<dyn Fn(Signal<usize>) -> Node>>,
    on_select: Option<Rc<dyn Fn(usize)>>,
    on_swipe: Option<SwipeAction>,
    on_move: Option<Rc<dyn Fn(usize, usize)>>,
    /// The space above and below the content of a row, and at its sides.
    row_space: (f64, f64),
}

define_class!(
    /// A table cell that hosts one reusable row. It owns the row's index
    /// signal and effects; showing another item means setting the signal.
    // SAFETY: UITableViewCell may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UITableViewCell, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideRowCell"]
    #[ivars = RefCell<Option<Row>>]
    struct RowCell;

    impl RowCell {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            if let Some(row) = &*self.ivars().borrow() {
                row.content.setFrame(self.contentView().bounds());
            }
        }

        #[unsafe(method(systemLayoutSizeFittingSize:withHorizontalFittingPriority:verticalFittingPriority:))]
        fn fitting_size(&self, target: CGSize, _horizontal: f32, _vertical: f32) -> CGSize {
            let height = match &*self.ivars().borrow() {
                Some(row) => row.content.measure(Space::Exactly(target.width)).height,
                None => 0.0,
            };
            // One more for the line between the rows.
            CGSize::new(target.width, height.ceil() + 1.0)
        }
    }
);

struct TableState {
    position: Position,
    /// The sizes of the table and its content when it was last looked at.
    seen: Cell<(CGSize, CGSize)>,
}

define_class!(
    /// The table of a `List`, which can keep its last row in view.
    // SAFETY: UITableView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UITableView, UIScrollView, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideTable"]
    #[ivars = TableState]
    struct Table;

    impl Table {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            self.keep_position();
        }
    }
);

impl Table {
    fn new(scrolling: &Scrolling, mtm: MainThreadMarker) -> Retained<Self> {
        let state = TableState { position: Position::new(scrolling), seen: Cell::default() };
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `init` is UIView's designated no-argument initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        Position::follow(scrolling, &this, |scroll| Some(&scroll.downcast_ref::<Table>()?.ivars().position));
        this
    }

    fn keep_position(&self) {
        let TableState { position, seen } = self.ivars();
        let now = (self.bounds().size, self.contentSize());
        let is_other = seen.replace(now) != now;
        let rows = self.numberOfRowsInSection(0);
        let wanted = position.wanted.take();
        if rows == 0 || now.0.height <= 0.0 {
            return position.wanted.set(wanted);
        }
        let row = |row: NSInteger| NSIndexPath::indexPathForRow_inSection(row.clamp(0, rows - 1), 0);
        let show = |path: &NSIndexPath, edge, animated| {
            self.scrollToRowAtIndexPath_atScrollPosition_animated(path, edge, animated);
        };
        match wanted {
            Some(ScrollTo::Row(index)) => {
                show(&row(index as NSInteger), UITableViewScrollPosition::Top, true);
            }
            // The heights of rows out of sight are guesses, so go to a row.
            Some(ScrollTo::End) => {
                position.at_end.set(true);
                show(&row(rows - 1), UITableViewScrollPosition::Bottom, true);
            }
            Some(place) => scroll_to(self, place),
            None if is_other && position.sticks && position.at_end.get() => {
                show(&row(rows - 1), UITableViewScrollPosition::Bottom, false);
            }
            None => position.at_end.set(self.contentOffset().y >= end_of(self) - 2.0),
        }
    }
}

/// What a cell shows. It owns the row's index signal and effects.
struct Row {
    index: Signal<usize>,
    content: Retained<BoxView>,
    _scope: Scope,
}

define_class!(
    /// Feeds a `UITableView` from a `List` element.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideListSource"]
    #[ivars = ListState]
    struct ListSource;

    unsafe impl NSObjectProtocol for ListSource {}

    unsafe impl UITableViewDataSource for ListSource {
        #[unsafe(method(tableView:numberOfRowsInSection:))]
        fn row_count(&self, _table: &UITableView, _section: NSInteger) -> NSInteger {
            self.ivars().count.get() as NSInteger
        }

        #[unsafe(method_id(tableView:cellForRowAtIndexPath:))]
        fn cell(&self, table: &UITableView, path: &NSIndexPath) -> Retained<UITableViewCell> {
            self.cell_for(table, path)
        }

        #[unsafe(method(tableView:moveRowAtIndexPath:toIndexPath:))]
        fn moved(&self, table: &UITableView, from: &NSIndexPath, to: &NSIndexPath) {
            self.move_row(table, from.row() as usize, to.row() as usize);
        }
    }

    // Only a list with `on_move` gets it, see `build_list`.
    unsafe impl UITableViewDragDelegate for ListSource {
        #[unsafe(method_id(tableView:itemsForBeginningDragSession:atIndexPath:))]
        fn drag_items(
            &self,
            _table: &UITableView,
            _session: &ProtocolObject<dyn UIDragSession>,
            _path: &NSIndexPath,
        ) -> Retained<NSArray<UIDragItem>> {
            // Empty, so that no other element or app takes it.
            let item = UIDragItem::initWithItemProvider(UIDragItem::alloc(self.mtm()), &NSItemProvider::new());
            NSArray::from_retained_slice(&[item])
        }

        #[unsafe(method(tableView:dragSessionIsRestrictedToDraggingApplication:))]
        fn stays_in_app(&self, _table: &UITableView, _session: &ProtocolObject<dyn UIDragSession>) -> bool {
            true
        }
    }

    unsafe impl UIScrollViewDelegate for ListSource {}

    unsafe impl UITableViewDelegate for ListSource {
        #[unsafe(method_id(tableView:trailingSwipeActionsConfigurationForRowAtIndexPath:))]
        fn swipe_actions(
            &self,
            _table: &UITableView,
            path: &NSIndexPath,
        ) -> Option<Retained<UISwipeActionsConfiguration>> {
            self.swipe_action_for(path.row() as usize)
        }

        #[unsafe(method_id(tableView:contextMenuConfigurationForRowAtIndexPath:point:))]
        fn menu(
            &self,
            table: &UITableView,
            path: &NSIndexPath,
            _point: CGPoint,
        ) -> Option<Retained<UIContextMenuConfiguration>> {
            // On a phone the row is swiped, and holding it is for what the app does with that.
            if ON_MAC { self.menu_for(table, path.row() as usize) } else { None }
        }

        #[unsafe(method(tableView:didSelectRowAtIndexPath:))]
        fn selected(&self, table: &UITableView, path: &NSIndexPath) {
            table.deselectRowAtIndexPath_animated(path, true);
            if let Some(on_select) = self.ivars().on_select.clone() {
                let position = path.row() as usize;
                guard(|| on_select(position));
            }
        }
    }
);

impl ListSource {
    /// The table has moved the cell already. All cells learn their new place
    /// in the same step in which the app changes its data.
    fn move_row(&self, table: &UITableView, from: usize, to: usize) {
        let Some(on_move) = self.ivars().on_move.clone().filter(|_| from != to) else {
            return;
        };
        let subviews = table.subviews();
        let indexes = subviews.iter().filter_map(|view| {
            let cell = view.downcast_ref::<RowCell>()?;
            cell.ivars().borrow().as_ref().map(|row| row.index)
        });
        let indexes: Vec<Signal<usize>> = indexes.collect();
        guard(|| {
            crate::batch(|| {
                for index in indexes {
                    index.set(moved_index(index.get_untracked(), from, to));
                }
                on_move(from, to);
            });
        });
    }

    /// A mouse cannot swipe. The right button offers the same, and moving a row for people who
    /// cannot drag.
    fn menu_for(&self, table: &UITableView, position: usize) -> Option<Retained<UIContextMenuConfiguration>> {
        let mtm = self.mtm();
        let state = self.ivars();
        let entry = |title: &str, destructive: bool, is_off: bool, run: Rc<dyn Fn()>| {
            let run = RcBlock::new(move |_: NonNull<UIAction>| guard(|| run()));
            // SAFETY: `run` is a valid block; UIAction copies it.
            let action = unsafe {
                UIAction::actionWithTitle_image_identifier_handler(&text(title), None, None, RcBlock::as_ptr(&run), mtm)
            };
            let mut looks = UIMenuElementAttributes::empty();
            looks.set(UIMenuElementAttributes::Destructive, destructive);
            looks.set(UIMenuElementAttributes::Disabled, is_off);
            action.setAttributes(looks);
            Retained::into_super(action)
        };
        let mut entries: Vec<Retained<UIMenuElement>> = Vec::new();
        if state.on_move.is_some() {
            let (words, last) = (words(), state.count.get().saturating_sub(1));
            let move_to = |to: usize| -> Rc<dyn Fn()> {
                let (source, table) = (self.retain(), table.retain());
                Rc::new(move || {
                    let place = |row: usize| NSIndexPath::indexPathForRow_inSection(row as NSInteger, 0);
                    table.moveRowAtIndexPath_toIndexPath(&place(position), &place(to));
                    source.move_row(&table, position, to);
                })
            };
            entries.push(entry(&words.move_up, false, position == 0, move_to(position.saturating_sub(1))));
            entries.push(entry(&words.move_down, false, position >= last, move_to((position + 1).min(last))));
        }
        if let Some((name, run)) = state.on_swipe.clone() {
            entries.push(entry(&name, true, false, Rc::new(move || run(position))));
        }
        if entries.is_empty() {
            return None;
        }
        let menu = UIMenu::menuWithTitle_children(&text(""), &NSArray::from_retained_slice(&entries), mtm);
        let give = RcBlock::new(move |_: NonNull<NSArray<UIMenuElement>>| Retained::autorelease_ptr(menu.clone()));
        // SAFETY: `give` is a valid block that returns a menu; UIKit copies it.
        Some(unsafe {
            UIContextMenuConfiguration::configurationWithIdentifier_previewProvider_actionProvider(
                None,
                std::ptr::null_mut(),
                RcBlock::as_ptr(&give),
                mtm,
            )
        })
    }

    fn swipe_action_for(&self, position: usize) -> Option<Retained<UISwipeActionsConfiguration>> {
        let (name, handler) = self.ivars().on_swipe.clone()?;
        let mtm = self.mtm();
        let run = RcBlock::new(
            move |_action: NonNull<UIContextualAction>, _view: NonNull<UIView>, done: NonNull<Block<dyn Fn(Bool)>>| {
                guard(|| handler(position));
                // SAFETY: UIKit passes a valid block, to be called once.
                unsafe { done.as_ref() }.call((Bool::YES,));
            },
        );
        // SAFETY: `run` is a valid block with the signature UIKit expects; it copies it.
        let action = unsafe {
            UIContextualAction::contextualActionWithStyle_title_handler(
                UIContextualActionStyle::Destructive,
                Some(&text(&name)),
                RcBlock::as_ptr(&run),
                mtm,
            )
        };
        Some(UISwipeActionsConfiguration::configurationWithActions(&NSArray::from_slice(&[&*action]), mtm))
    }

    fn cell_for(&self, table: &UITableView, path: &NSIndexPath) -> Retained<UITableViewCell> {
        let mtm = self.mtm();
        let position = path.row() as usize;
        let identifier = text("row");

        // A cell that scrolled off screen: point it at the new item.
        if let Some(cell) = table.dequeueReusableCellWithIdentifier(&identifier) {
            if let Some(reused) = cell.downcast_ref::<RowCell>()
                && let Some(index) = reused.ivars().borrow().as_ref().map(|row| row.index)
            {
                guard(|| crate::reactive::from_outside(|| index.set(position)));
            }
            return cell;
        }

        let cell = RowCell::alloc(mtm).set_ivars(RefCell::new(None));
        // SAFETY: the designated initializer of UITableViewCell.
        let cell: Retained<RowCell> = unsafe {
            msg_send![
                super(cell),
                initWithStyle: UITableViewCellStyle::Default,
                reuseIdentifier: &*identifier,
            ]
        };
        cell.setBackgroundColor(Some(&UIColor::clearColor()));
        guard(|| {
            let row = self.ivars().row.clone();
            let (above, beside) = self.ivars().row_space;
            let padding = Edges { top: above, bottom: above, start: beside, end: beside };
            let content = BoxView::new(Arrangement::Flow(Flow { padding, ..Flow::column() }), mtm);
            let (index, scope) = Scope::run(|| {
                let index = signal(position);
                if let Some(row) = row {
                    content.insert(build(&row(index), mtm), None);
                }
                index
            });
            cell.contentView().addSubview(&content);
            *cell.ivars().borrow_mut() = Some(Row { index, content, _scope: scope });
        });
        Retained::into_super(cell)
    }
}

pub(crate) fn build_list(list: &List) -> Retained<UIView> {
    let mtm = main_thread();
    let table = Table::new(&list.scrolling, mtm);
    let state = ListState {
        count: Cell::new(0),
        row: list.row.clone(),
        on_select: list.on_select.clone(),
        on_swipe: list.on_swipe.clone(),
        on_move: list.on_move.clone(),
        row_space: list.row_space(),
    };
    match list.separators {
        None | Some(Separators::Usual) => {}
        Some(Separators::None) => table.setSeparatorStyle(UITableViewCellSeparatorStyle::None),
        Some(Separators::Inset(start)) => {
            // Mirrored by UIKit where text starts on the right.
            table.setSeparatorInsetReference(UITableViewSeparatorInsetReference::FromCellEdges);
            table.setSeparatorInset(objc2_ui_kit::UIEdgeInsets { top: 0.0, left: start, bottom: 0.0, right: 0.0 });
        }
    }
    on_refresh(&table, &list.refresh, mtm);
    // What is behind the list shows, as behind any other container.
    table.setBackgroundColor(Some(&UIColor::clearColor()));
    table.setAllowsSelection(state.on_select.is_some());
    table.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::OnDrag);

    let source = ListSource::alloc(mtm).set_ivars(state);
    // SAFETY: `init` is NSObject's initializer.
    let source: Retained<ListSource> = unsafe { msg_send![super(source), init] };
    table.setDataSource(Some(ProtocolObject::from_ref(&*source)));
    // SAFETY: `source` implements UITableViewDelegate and outlives the table (see below).
    unsafe { table.setDelegate(Some(ProtocolObject::from_ref(&*source))) };

    if list.on_move.is_some() {
        // A weak property; `source` outlives the table (see below).
        table.setDragDelegate(Some(ProtocolObject::from_ref(&*source)));
        // Off by default on a phone.
        table.setDragInteractionEnabled(true);
    }

    let (target, feed) = (table.clone(), source.clone());
    list.count.bind(move |count| {
        feed.ivars().count.set(count);
        target.reloadData();
    });
    // The table does not retain its data source: keep it as long as the screen.
    on_cleanup(move || drop(source));

    Retained::into_super(Retained::into_super(Retained::into_super(table)))
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

/// An element on screen, with what it asks of the container around it.
struct Item {
    view: Retained<UIView>,
    wish: Cell<Wish>,
    /// Whether it is an element of the app, which may have no size of its own.
    is_native: bool,
    /// What was measured since the last change.
    sizes: RefCell<Vec<(Space, Extent)>>,
}

impl Item {
    fn region(&self) -> Option<&BoxView> {
        self.view.downcast_ref::<BoxView>().filter(|_| self.view.tag() == REGION)
    }

    /// Whether it wants all the height there is.
    fn fills(&self) -> bool {
        self.wish.get().height.is_none()
            && (fills(&self.view) || self.is_native && natural_size(&self.view, Space::Open).height <= 0.0)
    }
}

/// Whether something in a view scrolls or grows upwards.
fn fills(view: &UIView) -> bool {
    match view.downcast_ref::<BoxView>() {
        Some(container) => container.fills(),
        None => {
            view.downcast_ref::<Scroller>().is_some()
                || view.downcast_ref::<UITableView>().is_some()
                || view.downcast_ref::<ControllerView>().is_some()
        }
    }
}

/// How large a view is with that much width.
fn natural_size(view: &UIView, space: Space) -> Extent {
    // More than any screen: UIKit has no word for "as much as you like".
    const PLENTY: f64 = 100_000.0;
    let limit = match space {
        Space::Open => PLENTY,
        Space::AtMost(width) | Space::Exactly(width) => width,
    };
    if let Some(container) = view.downcast_ref::<BoxView>() {
        return container.measure(space);
    }
    if let Some(scroll) = view.downcast_ref::<Scroller>() {
        return scroll.ivars().content.measure(space);
    }
    if view.downcast_ref::<UITableView>().is_some() || view.downcast_ref::<ControllerView>().is_some() {
        return Extent::default();
    }
    let extent = |size: CGSize| Extent { width: size.width.max(0.0), height: size.height.max(0.0) };
    if view.downcast_ref::<UILabel>().is_some() || view.downcast_ref::<UITextView>().is_some() {
        let mut size = extent(view.sizeThatFits(CGSize::new(limit, PLENTY)));
        if let Some(field) = view.downcast_ref::<UITextView>().filter(|field| field.isEditable()) {
            // Three lines at least, as on the other platforms. Without a frame it is as high as its text.
            let is_bare = field.layer().borderWidth() == 0.0;
            let insets = field.textContainerInset();
            // SAFETY: a plain number of a valid font.
            let line = field.font().map_or(TEXT_SIZE, |font| unsafe { font.lineHeight() });
            let lines = |count: f64| (count * line).ceil() + insets.top + insets.bottom;
            let most = noted(field, MOST_LINES);
            let least = lines(if is_bare { 1.0 } else { most.unwrap_or(3.0).min(3.0) });
            size.height = match most {
                Some(most) => size.height.min(lines(most)).max(least),
                None if field.isScrollEnabled() => least,
                None => size.height.max(least),
            };
        }
        // Half a point less would break the text.
        return Extent { width: size.width.ceil().min(limit), height: size.height.ceil() };
    }
    let own = view.intrinsicContentSize();
    if view.downcast_ref::<UIImageView>().is_some() {
        let Extent { width, height } = extent(own);
        let shown = if let Space::Exactly(width) = space { width } else { width.min(limit) };
        return Extent { width: shown, height: if width > 0.0 { height * shown / width } else { 0.0 } };
    }
    if view.downcast_ref::<UITextField>().is_some() {
        /// It would be as wide as what is typed in it, and grow with it.
        const USUAL_FIELD: f64 = 170.0;
        return Extent { width: USUAL_FIELD.min(limit), height: own.height };
    }
    if own.width >= 0.0 && own.height >= 0.0 {
        return extent(own);
    }
    // An element of the app may arrange its parts with constraints.
    let is_exact = matches!(space, Space::Exactly(_));
    let target = CGSize::new(if limit < PLENTY { limit } else { 0.0 }, 0.0);
    let (keeps, gives) = (1000.0, 50.0);
    let fitted = extent(view.systemLayoutSizeFittingSize_withHorizontalFittingPriority_verticalFittingPriority(
        target,
        if is_exact { keeps } else { gives },
        gives,
    ));
    Extent {
        width: if own.width >= 0.0 { own.width } else { fitted.width },
        height: if own.height >= 0.0 { own.height } else { fitted.height },
    }
}

/// Tells the containers around a view that its size may be another now.
fn changed(view: &UIView) {
    let mut child = view.retain();
    while let Some(parent) = child.superview() {
        if let Some(container) = parent.downcast_ref::<BoxView>() {
            container.forget(&child);
        } else if let Some(scroll) = parent.downcast_ref::<Scroller>() {
            scroll.ivars().placed.set(None);
            scroll.setNeedsLayout();
        } else if let Some(screen) = parent.downcast_ref::<ScreenView>() {
            screen.setNeedsLayout();
        } else if let Some(cell) = parent.downcast_ref::<RowCell>() {
            if cell.window().is_some() {
                // The table asks for the height again.
                cell.invalidateIntrinsicContentSize();
            }
            return;
        }
        child = parent;
    }
}

/// Puts a view at a place without disturbing how it is moved or turned.
fn put(view: &UIView, place: Place, space: CGSize) {
    let is_mirrored = view.effectiveUserInterfaceLayoutDirection() == UIUserInterfaceLayoutDirection::RightToLeft;
    let x = if is_mirrored { space.width - place.x - place.width } else { place.x };
    // SAFETY: this is the main thread, where the traits belong.
    let scale = unsafe { view.traitCollection().displayScale() }.max(1.0);
    let sharp = |value: f64| (value * scale).round() / scale;
    let (left, top) = (sharp(x), sharp(place.y));
    let size = CGSize::new(sharp(x + place.width) - left, sharp(place.y + place.height) - top);
    let bounds = view.bounds();
    if bounds.size != size {
        // The origin is how far something has scrolled.
        view.setBounds(CGRect::new(bounds.origin, size));
        fit_corners(view, size);
    }
    let center = CGPoint::new(left + size.width / 2.0, top + size.height / 2.0);
    if view.center() != center {
        view.setCenter(center);
    }
}

/// What a layer keeps for Uxide: the radius that the app wants.
const RADIUS: &str = "uxideRadius";
/// How many lines a text field shows before it scrolls.
const MOST_LINES: &str = "uxideMostLines";

/// Writes a number on a layer, which has a place for any name.
fn note(view: &UIView, name: &str, number: f64) {
    // SAFETY: a layer takes every key, and copies the text.
    let () = unsafe { msg_send![&*view.layer(), setValue: &*NSNumber::new_f64(number), forKey: &*text(name)] };
}

fn noted(view: &UIView, name: &str) -> Option<f64> {
    // SAFETY: a layer answers with nothing for a key that it does not have.
    let found: Option<Retained<AnyObject>> = unsafe { msg_send![&*view.layer(), valueForKey: &*text(name)] };
    Some(found?.downcast::<NSNumber>().ok()?.as_f64())
}

fn round_corners(view: &UIView, radius: f64) {
    note(view, RADIUS, radius);
    view.layer().setCornerRadius(radius);
}

/// A layer with a radius of more than half its height bends its sides. Elsewhere it becomes a pill.
fn fit_corners(view: &UIView, size: CGSize) {
    // Most views have none, and need no question.
    if view.layer().cornerRadius() > 0.0
        && let Some(wanted) = noted(view, RADIUS)
    {
        // Not to nothing for a view without a size: then nobody would look again.
        let most = (size.width.min(size.height) / 2.0).max(0.01);
        view.layer().setCornerRadius(wanted.min(most));
    }
}

/// How a container arranges its children.
#[derive(Clone, Copy)]
enum Arrangement {
    Flow(Flow),
    /// On top of each other, with a space around them.
    Layers(Edges),
    /// The body of an `if`, `for` or `match`: its views belong to the
    /// container around it.
    Region,
}

struct BoxState {
    arrangement: Arrangement,
    items: RefCell<Vec<Rc<Item>>>,
    /// Whether it wants all the height there is, once that is known.
    fills: Cell<Option<bool>>,
    /// How long children glide to a new place, in milliseconds.
    glide: Cell<Option<f64>>,
}

define_class!(
    /// The view behind every container. It places its children itself, by the
    /// rules in `layout.rs`.
    // SAFETY: UIView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideBox"]
    #[ivars = BoxState]
    struct BoxView;

    impl BoxView {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            self.place_children();
            fit_gradient(self);
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
        }

        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, point: CGPoint, event: Option<&UIEvent>) -> Option<Retained<UIView>> {
            let in_layers = matches!(self.ivars().arrangement, Arrangement::Layers(_));
            let hit: Option<Retained<UIView>> = if in_layers {
                self.touched_layer(point, event)
            } else {
                // SAFETY: calls the method this one overrides.
                unsafe { msg_send![super(self), hitTest: point, withEvent: event] }
            };
            // A box has no use for touches: they go to what is behind it, such
            // as the catcher of a tappable container around it. One that feels a
            // long press or a drag does have a use.
            let has_gesture = self.gestureRecognizers().is_some_and(|own| own.count() > 0);
            hit.filter(|hit| has_gesture || **hit != **self)
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Option<Retained<NSArray>> {
            elements_of(self)
        }
    }
);

/// The items of a container while it is measured or arranged.
struct Shown {
    items: Vec<Rc<Item>>,
    wishes: Vec<Wish>,
}

impl layout::Children for Shown {
    fn count(&self) -> usize {
        self.items.len()
    }

    fn wish(&self, child: usize) -> Wish {
        self.wishes[child]
    }

    fn size(&self, child: usize, space: Space) -> Extent {
        let item = &self.items[child];
        if let Some((_, size)) = item.sizes.borrow().iter().find(|(known, _)| *known == space) {
            return *size;
        }
        let size = natural_size(&item.view, space);
        item.sizes.borrow_mut().push((space, size));
        size
    }
}

impl BoxView {
    fn new(arrangement: Arrangement, mtm: MainThreadMarker) -> Retained<Self> {
        let state = BoxState { arrangement, items: RefCell::default(), fills: Cell::new(None), glide: Cell::new(None) };
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `init` is UIView's designated no-argument initializer.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        if let Arrangement::Region = arrangement {
            this.setTag(REGION);
        }
        this
    }

    /// Puts a child into the box, at the end or at a position. One that is
    /// here already moves there.
    fn insert(&self, item: Rc<Item>, position: Option<usize>) {
        let mut items = self.ivars().items.borrow_mut();
        items.retain(|known| !Rc::ptr_eq(known, &item));
        let position = position.unwrap_or(items.len()).min(items.len());
        match items.get(position) {
            Some(next) => self.insertSubview_belowSubview(&item.view, &next.view),
            None => match items.last() {
                Some(last) => self.insertSubview_aboveSubview(&item.view, &last.view),
                None => self.addSubview(&item.view),
            },
        }
        items.insert(position, item);
        drop(items);
        self.ivars().fills.set(None);
        self.setNeedsLayout();
    }

    /// Calls `visit` for every child, and for those of an `if` or `for`
    /// instead of it.
    fn each_item(&self, visit: &mut dyn FnMut(&Rc<Item>)) {
        for item in &*self.ivars().items.borrow() {
            match item.region() {
                Some(region) => region.each_item(visit),
                None => visit(item),
            }
        }
    }

    fn shown(&self) -> Shown {
        let mut items = Vec::new();
        self.each_item(&mut |item| items.push(item.clone()));
        let wishes = items.iter().map(|item| Wish { fills: item.fills(), ..item.wish.get() }).collect();
        Shown { items, wishes }
    }

    fn fills(&self) -> bool {
        if let Some(known) = self.ivars().fills.get() {
            return known;
        }
        let grows_up = !matches!(self.ivars().arrangement, Arrangement::Flow(flow) if flow.horizontal);
        let mut fills = false;
        self.each_item(&mut |item| {
            fills |= item.fills() || grows_up && item.wish.get().height.is_none() && item.wish.get().grow > 0.0;
        });
        self.ivars().fills.set(Some(fills));
        fills
    }

    /// Forgets what is known about the size of a child.
    fn forget(&self, child: &UIView) {
        for item in &*self.ivars().items.borrow() {
            if *item.view == *child {
                item.sizes.borrow_mut().clear();
            }
        }
        self.ivars().fills.set(None);
        self.setNeedsLayout();
    }

    fn measure(&self, space: Space) -> Extent {
        let shown = self.shown();
        match self.ivars().arrangement {
            Arrangement::Flow(flow) => flow.size(&shown, space),
            Arrangement::Layers(padding) => {
                // Each layer is asked as if it was alone in a column.
                let alone = Flow { padding, ..Flow::column() };
                shown.items.into_iter().zip(shown.wishes).fold(Extent::default(), |most, (item, wish)| {
                    let size = alone.size(&Shown { items: vec![item], wishes: vec![wish] }, space);
                    Extent { width: most.width.max(size.width), height: most.height.max(size.height) }
                })
            }
            Arrangement::Region => Extent::default(),
        }
    }

    fn place_children(&self) {
        let size = self.bounds().size;
        let shown = self.shown();
        let places = match self.ivars().arrangement {
            Arrangement::Flow(flow) => flow.place(&shown, Extent { width: size.width, height: size.height }),
            Arrangement::Layers(Edges { top, bottom, start, end }) => shown
                .wishes
                .iter()
                .map(|wish| Place {
                    x: start,
                    y: top,
                    width: wish.width.unwrap_or(size.width - start - end),
                    height: wish.height.unwrap_or(size.height - top - bottom),
                })
                .collect(),
            // The container around it places them.
            Arrangement::Region => return,
        };
        self.cover_with_regions(size);
        for (item, place) in shown.items.iter().zip(places) {
            put(&item.view, place, size);
        }
    }

    /// Makes the bodies of `if` and `for` as large as the box, so that places
    /// in them are places in the box.
    fn cover_with_regions(&self, size: CGSize) {
        for region in self.ivars().items.borrow().iter().filter_map(|item| item.region()) {
            region.setFrame(CGRect::new(CGPoint::new(0.0, 0.0), size));
            region.cover_with_regions(size);
        }
    }

    /// Finds what a touch is for in views on top of each other. It goes to the
    /// highest layer that has something to touch there; the empty parts of a
    /// layer let it through.
    fn touched_layer(&self, point: CGPoint, event: Option<&UIEvent>) -> Option<Retained<UIView>> {
        if self.isHidden() || !self.isUserInteractionEnabled() || self.alpha() < 0.01 {
            return None;
        }
        self.subviews().to_vec().into_iter().rev().find_map(|layer| {
            let hit = layer.hitTest_withEvent(self.convertPoint_toView(point, Some(&layer)), event)?;
            // Something between the view that was hit and the layer has to
            // want the touch: a control, a scroll view, a view of the app.
            let mut view = Some(hit.clone());
            while let Some(now) = view {
                if !only_shows(&now) {
                    return Some(hit);
                }
                if now == layer {
                    break;
                }
                view = now.superview();
            }
            None
        })
    }
}

/// The box around an `if` or a `for`.
fn box_around(region: &UIView) -> Option<Retained<UIView>> {
    let mut around = region.superview();
    while let Some(view) = around {
        if view.tag() != REGION {
            return Some(view);
        }
        around = view.superview();
    }
    None
}

/// Where the children of the box around a region are before it changes, to let
/// them glide from there.
struct Places {
    time: f64,
    around: Retained<UIView>,
    children: Vec<(Retained<UIView>, CGPoint)>,
}

/// Where a view is in the window, and not where an animation shows it.
fn center_in_window(view: &UIView) -> CGPoint {
    let layer = view.layer();
    match view.superview() {
        Some(parent) => parent.convertPoint_toView(layer.position(), None),
        None => layer.position(),
    }
}

impl Places {
    fn before(region: &UIView) -> Option<Places> {
        let around = box_around(region).filter(|around| around.window().is_some())?;
        let container = around.downcast_ref::<BoxView>()?;
        let time = container.ivars().glide.get().filter(|_| !UIAccessibilityIsReduceMotionEnabled())?;
        let mut children = Vec::new();
        container.each_item(&mut |item| children.push((item.view.clone(), center_in_window(&item.view))));
        Some(Places { time, around: around.clone(), children })
    }

    /// The change is done: lets every child that is still there come from
    /// where it was.
    fn glide(self) {
        // The new places are known only after a layout, from the top.
        if let Some(window) = self.around.window() {
            window.layoutIfNeeded();
        }
        for (view, before) in self.children.into_iter().filter(|(view, _)| view.window().is_some()) {
            let now = center_in_window(&view);
            let (x, y) = (before.x - now.x, before.y - now.y);
            if x.abs() < 0.5 && y.abs() < 0.5 {
                continue;
            }
            // Added to where the view is, so it leaves a transform alone.
            let motion = CABasicAnimation::animationWithKeyPath(Some(&text("position")));
            motion.setAdditive(true);
            motion.setDuration(self.time / 1000.0);
            // SAFETY: the position of a layer is a point; the name is one of
            // Core Animation's.
            unsafe {
                motion.setFromValue(Some(&NSValue::valueWithCGPoint(CGPoint::new(x, y))));
                motion.setToValue(Some(&NSValue::valueWithCGPoint(CGPoint::new(0.0, 0.0))));
                motion.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(
                    kCAMediaTimingFunctionEaseInEaseOut,
                )));
            }
            view.layer().addAnimation_forKey(&motion, None);
        }
    }
}

thread_local! {
    /// How the views with `disappear` go, and in what time.
    static LEAVING: RefCell<Vec<(Weak<UIView>, Appear, f64)>> = const { RefCell::new(Vec::new()) };
}

/// Takes a view away. One with `disappear` leaves a picture of itself in its
/// place that goes slowly; the space is free at once.
fn take_away(view: &UIView) {
    if let Some(region) = view.downcast_ref::<BoxView>()
        && view.tag() == REGION
    {
        // A row of a `for`: what is in it goes by itself.
        let mut children = Vec::new();
        region.each_item(&mut |item| children.push(item.view.clone()));
        children.iter().for_each(|child| take_away(child));
    }
    let leaving = LEAVING.with_borrow_mut(|leaving| {
        leaving.retain(|(known, ..)| known.load().is_some());
        let index = leaving.iter().position(|(known, ..)| known.load().is_some_and(|known| *known == *view))?;
        Some(leaving.swap_remove(index))
    });
    let holder = view.superview();
    let space = box_around(view).filter(|space| space.window().is_some());
    if let (Some((_, motion, time)), Some(space)) = (leaving, space)
        && !UIAccessibilityIsReduceMotionEnabled()
        && let Some(ghost) = view.snapshotViewAfterScreenUpdates(false)
    {
        let mtm = view.mtm();
        ghost.setFrame(view.convertRect_toView(view.bounds(), Some(&space)));
        ghost.setTag(EDGE);
        ghost.setUserInteractionEnabled(false);
        space.addSubview(&ghost);
        let going = ghost.clone();
        let change = RcBlock::new(move || going.after_leaving(motion));
        let gone = RcBlock::new(move |_done: Bool| ghost.removeFromSuperview());
        UIView::animateWithDuration_animations_completion(time / 1000.0, &change, Some(&gone), mtm);
    }
    view.removeFromSuperview();
    if let Some(holder) = &holder
        && let Some(container) = holder.downcast_ref::<BoxView>()
    {
        container.ivars().items.borrow_mut().retain(|item| *item.view != *view);
    }
}

/// The look of a view at the end of its way out.
trait Leaves {
    fn after_leaving(&self, motion: Appear);
}

impl Leaves for UIView {
    fn after_leaving(&self, motion: Appear) {
        let look = Look::default();
        look.opacity.set(0.0);
        look.y.set(if motion == Appear::Rise { 16.0 } else { 0.0 });
        look.scale.set(if motion == Appear::Grow { 0.9 } else { 1.0 });
        look.apply(self);
    }
}

/// Applies what every visible element has: a name, and how it looks.
fn apply_frame(view: &UIView, frame: &Frame) {
    let mtm = view.mtm();
    if let (Some(element), Some(modules)) = (frame.element_ref, AnyClass::get(c"UxideModules")) {
        // SAFETY: `UxideModules` in UxideModules.swift has this method; it does
        // not keep the view alive.
        let () = unsafe { msg_send![modules, keep: element.id() as NSInteger, view: view] };
    }
    if let Some(label) = &frame.label {
        name_for_readers(view, label, mtm);
        // What a screen reader says of a button without words, the pointer shows when it rests there.
        if ON_MAC && (TapCatcher::of(view).is_some() || view.downcast_ref::<UIButton>().is_some()) {
            let tip = UIToolTipInteraction::init(UIToolTipInteraction::alloc(mtm));
            view.addInteraction(ProtocolObject::from_ref(&*tip));
            label.bind(move |label| tip.setDefaultToolTip(Some(&text(&label))));
        }
    }
    if let Some(selected) = &frame.selected {
        let target = view.retain();
        selected.bind(move |selected| {
            // SAFETY: a constant exported by UIKit.
            let trait_selected = unsafe { UIAccessibilityTraitSelected };
            match TapCatcher::of(&target) {
                Some(catcher) => catcher.setSelected(selected),
                None if selected => {
                    target.setAccessibilityTraits(target.accessibilityTraits(mtm) | trait_selected, mtm)
                }
                None => target.setAccessibilityTraits(target.accessibilityTraits(mtm) & !trait_selected, mtm),
            }
        });
    }
    let look = Rc::new(Look::default());
    let shown = Rc::new(Cell::new(false));
    type Set = fn(&Look, f64);
    let parts: [(&Option<Prop<f64>>, Set); 6] = [
        (&frame.opacity, |look, value| look.opacity.set(value)),
        (&frame.offset_x, |look, value| look.x.set(value)),
        (&frame.offset_y, |look, value| look.y.set(value)),
        (&frame.scale, |look, value| look.scale.set(value)),
        (&frame.rotate, |look, value| look.turn.set(value)),
        (&frame.flip, |look, value| look.flip.set(value)),
    ];
    for (value, set) in parts {
        if let Some(value) = value {
            let (target, look, shown) = (view.retain(), look.clone(), shown.clone());
            let animate = frame.animate;
            value.bind(move |value| {
                set(&look, value);
                let (target, look) = (target.clone(), look.clone());
                animated(animate.filter(|_| shown.get()), mtm, move || look.apply(&target));
            });
        }
    }
    shown.set(true);
    for (time, key) in [(&frame.spin, "transform.rotation.z"), (&frame.pulse, "opacity")] {
        if let Some(time) = time {
            let target = view.retain();
            time.bind(move |time| repeat(&target, key, time));
        }
    }
    if let Some(disappear) = frame.disappear {
        let time = frame.animate.unwrap_or(APPEAR_TIME);
        LEAVING.with_borrow_mut(|leaving| leaving.push((Weak::from_retained(&view.retain()), disappear, time)));
    }
    // A picture appears when it is loaded.
    let is_picture = view.downcast_ref::<UIImageView>().is_some();
    if let Some(appear) = frame.appear.filter(|_| !is_picture) {
        let before = Look::default();
        before.opacity.set(0.0);
        before.x.set(look.x.get());
        before.y.set(look.y.get() + if appear == Appear::Rise { 16.0 } else { 0.0 });
        before.scale.set(look.scale.get() * if appear == Appear::Grow { 0.9 } else { 1.0 });
        before.turn.set(look.turn.get());
        before.flip.set(look.flip.get());
        before.apply(view);
        let (target, time) = (view.retain(), frame.animate.unwrap_or(APPEAR_TIME));
        // Once the view is on screen; before that nothing moves.
        Ios { mtm }.timeout(
            0,
            Box::new(move || {
                let view = target.clone();
                animated(Some(time), mtm, move || look.apply(&view));
            }),
        );
    }
}

/// Sets what a screen reader says for a view.
fn name_for_readers(view: &UIView, label: &Prop<String>, mtm: MainThreadMarker) {
    let is_container = [BoxView::class()].contains(&view.class())
        || view.downcast_ref::<UIScrollView>().is_some_and(|_| view.downcast_ref::<UITextView>().is_none());
    if let Some(catcher) = TapCatcher::of(view) {
        return label.bind(move |label| *catcher.ivars().borrow_mut() = Some(label));
    }
    if is_container {
        // A named group: what is in it is still read by itself.
        view.setAccessibilityContainerType(UIAccessibilityContainerType::SemanticGroup, mtm);
    } else {
        view.setIsAccessibilityElement(true, mtm);
    }
    let target = view.retain();
    label.bind(move |label| target.setAccessibilityLabel(Some(&text(&label)), mtm));
}

/// How long an element takes to appear, unless it says otherwise.
const APPEAR_TIME: f64 = 250.0;

/// Runs `change` so that what it sets on views moves there in `time`
/// milliseconds, unless the user asked the system for less motion.
fn animated(time: Option<f64>, mtm: MainThreadMarker, change: impl Fn() + 'static) {
    match time {
        Some(time) if !UIAccessibilityIsReduceMotionEnabled() => {
            UIView::animateWithDuration_animations(time / 1000.0, &RcBlock::new(change), mtm);
        }
        _ => change(),
    }
}

/// Turns a view, or lets it fade and come back, until `time` is 0.
fn repeat(view: &UIView, key: &str, time: f64) {
    /// How much of a view is left in between.
    const LOW: f64 = 0.35;
    let (layer, name) = (view.layer(), text(&format!("uxide {key}")));
    layer.removeAnimationForKey(&name);
    if time <= 0.0 || UIAccessibilityIsReduceMotionEnabled() {
        return;
    }
    let motion = CABasicAnimation::animationWithKeyPath(Some(&text(key)));
    let turns = key != "opacity";
    let end = NSNumber::new_f64(if turns { std::f64::consts::TAU } else { LOW });
    // SAFETY: both properties are numbers.
    unsafe {
        if turns {
            motion.setFromValue(Some(&NSNumber::new_f64(0.0)));
        }
        motion.setToValue(Some(&end));
    }
    // On top of a `rotate`.
    motion.setAdditive(turns);
    motion.setAutoreverses(!turns);
    motion.setDuration(time / if turns { 1000.0 } else { 2000.0 });
    motion.setRepeatCount(f32::INFINITY);
    // UIKit would end it with the app in the background.
    motion.setRemovedOnCompletion(false);
    layer.addAnimation_forKey(&motion, Some(&name));
}

/// The parts of an element's look that can change while it is shown.
struct Look {
    opacity: Cell<f64>,
    x: Cell<f64>,
    y: Cell<f64>,
    scale: Cell<f64>,
    turn: Cell<f64>,
    flip: Cell<f64>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            opacity: Cell::new(1.0),
            x: Cell::new(0.0),
            y: Cell::new(0.0),
            scale: Cell::new(1.0),
            turn: Cell::new(0.0),
            flip: Cell::new(0.0),
        }
    }
}

impl Look {
    fn apply(&self, view: &UIView) {
        let (sin, cos) = self.turn.get().to_radians().sin_cos();
        let scale = self.scale.get();
        view.setAlpha(self.opacity.get());
        let flat = CGAffineTransform {
            a: scale * cos,
            b: scale * sin,
            c: -scale * sin,
            d: scale * cos,
            tx: self.x.get(),
            ty: self.y.get(),
        };
        if self.flip.get() == 0.0 {
            return view.setTransform(flat);
        }
        /// How far the eye is from the screen, in points.
        const DISTANCE: f64 = 800.0;
        let mut deep =
            CATransform3D::new_affine_transform(CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 });
        deep.m34 = -1.0 / DISTANCE;
        let turned = deep.rotate(self.flip.get().to_radians(), 0.0, 1.0, 0.0);
        view.setTransform3D(turned.concat(CATransform3D::new_affine_transform(flat)));
    }
}

/// Whether a view is one of those that show or arrange something and do
/// nothing with touches.
fn only_shows(view: &UIView) -> bool {
    let class = view.class();
    let has_gesture = view.gestureRecognizers().is_some_and(|own| own.count() > 0);
    !has_gesture && [UIView::class(), BoxView::class(), UILabel::class(), UIImageView::class()].contains(&class)
}

// ---------------------------------------------------------------------------
// Elements
// ---------------------------------------------------------------------------

/// Applies what all containers share: background, corners, border, taps.
macro_rules! decorate {
    ($view:expr, $element:expr, $mtm:expr) => {
        decorate_view(
            $view,
            Looks {
                background: &$element.background,
                corners: $element.corners(),
                borders: $element.border_edges(),
                border_color: &$element.border_color,
                shadow: $element.shadow,
                on_click: &$element.on_click,
                on_long_press: &$element.on_long_press,
                on_drag: &$element.on_drag,
                on_pinch: &$element.on_pinch,
                disabled: &$element.disabled,
                animate: $element.frame.animate,
                animate_layout: $element.animate_layout,
            },
            $mtm,
        )
    };
}

/// The fields of a container element that say how it looks.
struct Looks<'a> {
    background: &'a Option<Prop<Fill>>,
    /// The upper and the lower ones.
    corners: (f64, f64),
    borders: Edges,
    border_color: &'a Option<Prop<Color>>,
    shadow: f64,
    on_click: &'a Option<Rc<dyn Fn()>>,
    on_long_press: &'a Option<Rc<dyn Fn()>>,
    on_drag: &'a Option<Rc<dyn Fn(Drag)>>,
    on_pinch: &'a Option<Rc<dyn Fn(Pinch)>>,
    disabled: &'a Option<Prop<bool>>,
    animate: Option<f64>,
    animate_layout: Option<f64>,
}

fn decorate_view(view: &UIView, looks: Looks, mtm: MainThreadMarker) {
    let Looks {
        background,
        corners,
        borders,
        border_color,
        shadow,
        on_click,
        on_long_press: held,
        on_drag: dragged,
        on_pinch: pinched,
        disabled,
        animate,
        animate_layout,
    } = looks;
    if let Some(container) = view.downcast_ref::<BoxView>() {
        container.ivars().glide.set(animate_layout);
    }
    if let Some(background) = background {
        let target = view.retain();
        let shown = Cell::new(false);
        let background = background.clone();
        effect(move || {
            let time = animate.filter(|_| shown.replace(true));
            let theme = theme();
            let color = match background.current() {
                Fill::Color(color) => {
                    if let Some(layer) = gradient_of(&target) {
                        layer.removeFromSuperlayer();
                    }
                    ui_color(color, &theme)
                }
                Fill::Gradient(gradient) => {
                    show_gradient(&target, &gradient, time, &theme);
                    UIColor::clearColor()
                }
            };
            let target = target.clone();
            animated(time, mtm, move || target.setBackgroundColor(Some(&color)));
        });
    }
    let (above, below) = corners;
    if above > 0.0 || below > 0.0 {
        let layer = view.layer();
        // A layer has one radius, for the corners it is told.
        round_corners(view, above.max(below));
        let mut rounded = CACornerMask::empty();
        if above > 0.0 {
            rounded |= CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner;
        }
        if below > 0.0 {
            rounded |= CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner;
        }
        layer.setMaskedCorners(rounded);
        // Clipping would cut off the shadow too.
        view.setClipsToBounds(shadow == 0.0);
    }
    if shadow > 0.0 {
        let layer = view.layer();
        layer.setShadowOpacity(0.2);
        layer.setShadowRadius(shadow);
        layer.setShadowOffset(CGSize::new(0.0, shadow / 2.0));
    }
    let color = border_color.clone().unwrap_or(Prop::Static(Color::Separator));
    let Edges { top, bottom, start, end } = borders;
    if top != bottom || top != start || top != end {
        single_borders(view, borders, &color, mtm);
    } else if top > 0.0 {
        let layer = view.layer();
        layer.setBorderWidth(top);
        // SAFETY: the color is valid; a layer keeps its own copy of the CGColor.
        bind_color(&color, move |color| layer.setBorderColor(Some(&*unsafe { resolved(color).CGColor() })));
    }
    if let Some(on_click) = on_click {
        on_tap(view, mtm, on_click.clone());
    }
    if let (Some(disabled), Some(catcher)) = (disabled, TapCatcher::of(view)) {
        // Screen readers say it, and nothing dims under a finger.
        disabled.bind(move |disabled| catcher.setEnabled(!disabled));
    }
    if let Some(held) = held {
        on_long_press(view, held.clone(), mtm);
    }
    if let Some(dragged) = dragged {
        on_drag(view, dragged.clone(), mtm);
    }
    if let Some(pinched) = pinched {
        on_pinch(view, pinched.clone(), mtm);
    }
}

/// The layer with the gradient behind the content of a container.
fn gradient_of(view: &UIView) -> Option<Retained<CAGradientLayer>> {
    // SAFETY: only read here, on the main thread.
    let layers = unsafe { view.layer().sublayers() }?;
    layers.iter().find_map(|layer| layer.downcast::<CAGradientLayer>().ok())
}

fn show_gradient(view: &UIView, gradient: &Gradient, time: Option<f64>, theme: &Theme) {
    let layer = gradient_of(view).unwrap_or_else(|| {
        let layer = CAGradientLayer::new();
        // Behind everything in the container, also what is added later.
        layer.setZPosition(-1.0);
        view.layer().insertSublayer_atIndex(&layer, 0);
        layer
    });
    let stops = gradient.stops();
    let colors: Vec<_> = stops
        .iter()
        .map(|(_, color, alpha)| {
            let color = resolved(&faded_color(*color, *alpha, theme));
            // SAFETY: the color is valid, and its CGColor is retained.
            unsafe { color.CGColor() }
        })
        .collect();
    let colors: Vec<&AnyObject> = colors.iter().map(|color| (**color).as_ref()).collect();
    let places: Vec<_> = stops.iter().map(|(at, ..)| NSNumber::new_f64(*at)).collect();
    CATransaction::begin();
    // A layer animates every change by itself unless it is told not to.
    CATransaction::setDisableActions(time.is_none() || UIAccessibilityIsReduceMotionEnabled());
    CATransaction::setAnimationDuration(time.unwrap_or_default() / 1000.0);
    // SAFETY: the array holds what the property expects: `CGColor`s.
    unsafe { layer.setColors(Some(&NSArray::from_slice(&colors))) };
    layer.setLocations(Some(&NSArray::from_retained_slice(&places)));
    let (from, to) = gradient.ends().unwrap_or(((0.5, 0.5), (1.0, 1.0)));
    layer.setStartPoint(CGPoint::new(from.0, from.1));
    layer.setEndPoint(CGPoint::new(to.0, to.1));
    // SAFETY: constants exported by Core Animation.
    layer.setType(unsafe { if gradient.ends().is_some() { kCAGradientLayerAxial } else { kCAGradientLayerRadial } });
    CATransaction::commit();
    fit_gradient(view);
}

/// Keeps the gradient of a container as large as the container. Call it
/// whenever the container is laid out; a scroll view is when it scrolls too.
fn fit_gradient(view: &UIView) {
    let Some(gradient) = gradient_of(view) else {
        return;
    };
    let around = view.layer();
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    gradient.setFrame(view.bounds());
    gradient.setCornerRadius(around.cornerRadius());
    gradient.setMaskedCorners(around.maskedCorners());
    CATransaction::commit();
}

/// Draws lines on single sides, which a layer cannot do.
fn single_borders(view: &UIView, borders: Edges, color: &Prop<Color>, mtm: MainThreadMarker) {
    let Edges { top, bottom, start, end } = borders;
    // The sides of a scroll view move with its content; its frame does not.
    let frame = view.downcast_ref::<UIScrollView>().map(|scroll| scroll.frameLayoutGuide());
    let (above, below, before, after) = match &frame {
        Some(frame) => (frame.topAnchor(), frame.bottomAnchor(), frame.leadingAnchor(), frame.trailingAnchor()),
        None => (view.topAnchor(), view.bottomAnchor(), view.leadingAnchor(), view.trailingAnchor()),
    };
    for (index, width) in [top, bottom, start, end].into_iter().enumerate().filter(|(_, width)| *width > 0.0) {
        let line = UIView::new(mtm);
        line.setTag(EDGE);
        line.setUserInteractionEnabled(false);
        line.setTranslatesAutoresizingMaskIntoConstraints(false);
        view.addSubview(&line);
        let lies = index < 2;
        let size = if lies { line.heightAnchor() } else { line.widthAnchor() };
        size.constraintEqualToConstant(width).setActive(true);
        if index != 1 {
            line.topAnchor().constraintEqualToAnchor(&above).setActive(true);
        }
        if index != 0 {
            line.bottomAnchor().constraintEqualToAnchor(&below).setActive(true);
        }
        if index != 3 {
            line.leadingAnchor().constraintEqualToAnchor(&before).setActive(true);
        }
        if index != 2 {
            line.trailingAnchor().constraintEqualToAnchor(&after).setActive(true);
        }
        bind_color(color, move |color| line.setBackgroundColor(Some(color)));
    }
}

// ---------------------------------------------------------------------------
// Pictures
// ---------------------------------------------------------------------------

thread_local! {
    /// Loads pictures, and keeps them on the device as their servers allow.
    static PICTURES: Retained<NSURLSession> = {
        const IN_MEMORY: usize = 32 << 20;
        const ON_DISK: usize = 512 << 20;
        let settings = NSURLSessionConfiguration::defaultSessionConfiguration();
        let folder = NSURL::fileURLWithPath(&text(&format!("{}/Library/Caches/uxide-pictures", NSHomeDirectory())));
        let cache = NSURLCache::initWithMemoryCapacity_diskCapacity_directoryURL(
            NSURLCache::alloc(),
            IN_MEMORY,
            ON_DISK,
            Some(&folder),
        );
        settings.setURLCache(Some(&cache));
        // Several pictures are decoded at once.
        let queue = NSOperationQueue::new();
        queue.setMaxConcurrentOperationCount(4);
        // SAFETY: there is no delegate, and handlers may run on any thread.
        unsafe { NSURLSession::sessionWithConfiguration_delegate_delegateQueue(&settings, None, Some(&queue)) }
    };
    /// Pictures that are ready to be shown, by address and size.
    static READY: Retained<NSCache<NSString, UIImage>> = {
        // SAFETY: the cache is used on the main thread alone, with the types above.
        unsafe {
            let ready = NSCache::new();
            ready.setTotalCostLimit(128 << 20);
            ready
        }
    };
    /// The files of those that move.
    static MOVING: Retained<NSCache<NSString, NSData>> = {
        // SAFETY: as above.
        unsafe {
            let moving = NSCache::new();
            moving.setTotalCostLimit(32 << 20);
            moving
        }
    };
}

/// What an `Image` shows now, and what it waits for.
struct Picture {
    view: Retained<UIImageView>,
    /// The size it was given, 0 where the layout decides.
    size: CGSize,
    headers: Vec<(String, String)>,
    /// How long a loaded picture takes to appear, in milliseconds.
    fade: Option<f64>,
    on_load: Option<Rc<dyn Fn()>>,
    on_error: Option<Rc<dyn Fn()>>,
    wanted: RefCell<String>,
    loading: RefCell<Option<Retained<NSURLSessionDataTask>>>,
    /// Counts what was shown, so that a picture that moves knows when to stop.
    turn: Cell<u32>,
}

/// A picture that has arrived.
struct Loaded {
    picture: Retained<UIImage>,
    /// The whole file if it has several frames.
    moving: Option<Retained<NSData>>,
}

// Reads the frames of GIF, APNG and WebP. The block runs on the main thread for
// each frame when it is time, until it sets `stop`.
#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    fn CGImageSourceCreateWithData(data: &NSData, options: *const c_void) -> Option<NonNull<CFType>>;
    fn CGImageSourceGetCount(source: &CFType) -> usize;
    fn CGAnimateImageDataWithBlock(
        data: &NSData,
        options: *const c_void,
        block: &Block<dyn Fn(usize, NonNull<CGImage>, NonNull<Bool>)>,
    ) -> i32;
}

/// How many frames a picture has.
fn frames(data: &NSData) -> usize {
    // SAFETY: NSData is also a CFData; options may be null. The function gives
    // away what it creates.
    unsafe {
        let source = CGImageSourceCreateWithData(data, std::ptr::null()).map(|source| CFRetained::from_raw(source));
        source.map_or(0, |source| CGImageSourceGetCount(&source))
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Picture {
    /// Makes room for pictures that are still wanted.
    fn stop(&self) {
        if let Some(task) = self.loading.take() {
            task.cancel();
        }
    }

    fn show(self: &Rc<Self>, source: String) {
        self.stop();
        self.turn.set(self.turn.get() + 1);
        self.wanted.replace(source.clone());
        if !source.contains("://") {
            let picture = (!source.is_empty()).then(|| UIImage::imageNamed(&text(&source))).flatten();
            self.view.setImage(picture.as_deref());
            return changed(&self.view);
        }
        let target = self.pixels();
        let key = text(&format!("{}x{} {source}", target.width, target.height));
        // SAFETY: the cache is used on the main thread alone.
        let known = READY.with(|ready| unsafe { ready.objectForKey(&key) });
        if let Some(picture) = known {
            self.view.setImage(Some(&picture));
            // SAFETY: as above.
            if let Some(data) = MOVING.with(|moving| unsafe { moving.objectForKey(&key) }) {
                self.animate(&data);
            }
            changed(&self.view);
            if let Some(handler) = self.on_load.clone() {
                // As if it was loaded: later, and not while the element is built.
                crate::after(0, move || handler());
            }
            return;
        }
        self.view.setImage(None);
        // Does not keep the element: without it nobody waits for the picture.
        let own = Rc::downgrade(self);
        let task = load_picture(
            &source.clone(),
            &self.headers,
            target,
            NSURLRequestCachePolicy::UseProtocolCachePolicy,
            move |loaded| {
                if let Some(Loaded { picture, moving }) = &loaded {
                    // SAFETY: a loaded picture does not change; the cache is
                    // used on the main thread alone.
                    READY.with(|ready| unsafe {
                        let CGSize { width, height } = picture.size();
                        ready.setObject_forKey_cost(picture, &key, (width * height * 4.0) as usize);
                    });
                    if let Some(data) = moving {
                        // SAFETY: as above.
                        MOVING.with(|moving| unsafe { moving.setObject_forKey_cost(data, &key, data.length()) });
                    }
                }
                // Another picture may be wanted by now.
                if let Some(own) = own.upgrade()
                    && *own.wanted.borrow() == source
                {
                    own.loaded(loaded.as_ref().map(|loaded| &*loaded.picture));
                    if let Some(data) = loaded.and_then(|loaded| loaded.moving) {
                        own.animate(&data);
                    }
                }
            },
        );
        self.loading.replace(task);
    }

    /// Shows one frame after another, until something else is shown.
    fn animate(self: &Rc<Self>, data: &NSData) {
        if UIAccessibilityIsReduceMotionEnabled() {
            return;
        }
        let (own, turn) = (Rc::downgrade(self), self.turn.get());
        let show = RcBlock::new(move |_index: usize, frame: NonNull<CGImage>, stop: NonNull<Bool>| {
            // SAFETY: both are valid for the duration of the call.
            let (frame, stop) = unsafe { (frame.as_ref(), &mut *stop.as_ptr()) };
            match own.upgrade().filter(|own| own.turn.get() == turn) {
                Some(own) => own.view.setImage(Some(&UIImage::imageWithCGImage(frame))),
                None => *stop = Bool::YES,
            }
        });
        // SAFETY: NSData is also a CFData, options may be null, and the block has
        // the right signature; it is copied. After an error the first frame stays.
        unsafe { CGAnimateImageDataWithBlock(data, std::ptr::null(), &show) };
    }

    fn loaded(&self, picture: Option<&UIImage>) {
        match (self.fade, picture) {
            (Some(time), Some(new)) if !UIAccessibilityIsReduceMotionEnabled() => {
                // Fades in over the placeholder, which stays.
                let (view, new) = (self.view.clone(), new.retain());
                let change = RcBlock::new(move || view.setImage(Some(&new)));
                UIView::transitionWithView_duration_options_animations_completion(
                    &self.view,
                    time / 1000.0,
                    UIViewAnimationOptions::TransitionCrossDissolve | UIViewAnimationOptions::AllowUserInteraction,
                    Some(&change),
                    None,
                );
            }
            _ => self.view.setImage(picture),
        }
        if self.size.width == 0.0 || self.size.height == 0.0 {
            changed(&self.view);
        }
        if let Some(handler) = if picture.is_some() { &self.on_load } else { &self.on_error } {
            handler();
        }
    }

    /// The size on screen in pixels; that of the screen while it is unknown.
    fn pixels(&self) -> CGSize {
        // SAFETY: this is the main thread, where the traits belong.
        let scale = unsafe { self.view.traitCollection().displayScale() }.max(1.0);
        let (now, window) = (self.view.bounds().size, untrack(crate::window_size));
        let pick = |given: f64, now: f64, window: f64| {
            (if given > 0.0 {
                given
            } else if now > 0.0 {
                now
            } else {
                window
            } * scale)
                .ceil()
        };
        CGSize::new(pick(self.size.width, now.width, window.width), pick(self.size.height, now.height, window.height))
    }
}

/// Loads a picture and decodes it for a size, away from the main thread.
/// Without a connection the one from the last time will do.
fn load_picture(
    source: &str,
    headers: &[(String, String)],
    target: CGSize,
    policy: NSURLRequestCachePolicy,
    done: impl Fn(Option<Loaded>) + 'static,
) -> Option<Retained<NSURLSessionDataTask>> {
    let Some(address) = NSURL::URLWithString(&text(source)) else {
        done(None);
        return None;
    };
    let request = NSMutableURLRequest::requestWithURL(&address);
    request.setCachePolicy(policy);
    for (name, value) in headers {
        request.setValue_forHTTPHeaderField(Some(&text(value)), &text(name));
    }
    let (source, headers) = (source.to_string(), headers.to_vec());
    let done = Cell::new(Some(done));
    let handler = RcBlock::new(move |data: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
        // SAFETY: the pointers are valid or null for the duration of the call.
        let (data, response, error) = unsafe { (data.as_ref(), response.as_ref(), error.as_ref()) };
        let failed = error.is_some();
        let is_cancelled = error.is_some_and(|error| error.code() == NSURLErrorCancelled);
        let status = response
            .and_then(|response| response.downcast_ref::<NSHTTPURLResponse>())
            .map_or(200, |response| response.statusCode());
        let data = data.filter(|_| !failed && status < 400);
        let moving = data.filter(|data| frames(data) > 1).map(|data| data.retain());
        let picture = data.and_then(UIImage::imageWithData).map(|picture| {
            if moving.is_some() {
                // As large as the frames that follow it.
                return picture;
            }
            // SAFETY: nobody else has this picture yet.
            let CGSize { width, height } = unsafe { picture.size() };
            // As large as needed to cover the target.
            let part = (target.width / width).max(target.height / height).min(1.0);
            let smaller = CGSize::new((width * part).ceil(), (height * part).ceil());
            picture.imageByPreparingThumbnailOfSize(smaller).unwrap_or(picture)
        });
        let retry = failed && !is_cancelled && policy != NSURLRequestCachePolicy::ReturnCacheDataDontLoad;
        let loaded = picture.map(|picture| Loaded { picture, moving });
        let answer = Cell::new(Some((done.take(), loaded)));
        let (source, headers) = (source.clone(), headers.clone());
        let deliver = RcBlock::new(move || {
            let Some((Some(done), loaded)) = answer.take() else {
                return;
            };
            if is_cancelled {
                // Nobody waits for it.
            } else if retry {
                load_picture(&source, &headers, target, NSURLRequestCachePolicy::ReturnCacheDataDontLoad, done);
            } else {
                guard(|| done(loaded));
            }
        });
        // SAFETY: `deliver` is a valid block; the queue copies it.
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&deliver) };
    });
    // SAFETY: `handler` is a valid block with the signature the session expects.
    let task = PICTURES.with(|session| unsafe { session.dataTaskWithRequest_completionHandler(&request, &handler) });
    task.resume();
    Some(task)
}

/// Shows `content` in a label, with a line height if one is set.
fn set_label_text(label: &UILabel, content: &str, line_height: Option<f64>) {
    let Some(line_height) = line_height else {
        return label.setText(Some(&text(content)));
    };
    let paragraph = NSMutableParagraphStyle::new();
    paragraph.setMinimumLineHeight(line_height);
    paragraph.setMaximumLineHeight(line_height);
    paragraph.setAlignment(label.textAlignment());
    // SAFETY: the key is UIKit's constant and a paragraph style is its value type.
    let styled = unsafe {
        let attributes =
            NSDictionary::<NSString, AnyObject>::from_slices(&[NSParagraphStyleAttributeName], &[&**paragraph]);
        NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &text(content), Some(&attributes))
    };
    label.setAttributedText(Some(&styled));
}

/// A `UITextView` keeps a distance from its edges, unlike a label.
fn no_space_around(view: &UITextView) {
    view.setTextContainerInset(objc2_ui_kit::UIEdgeInsets { top: 0.0, left: 0.0, bottom: 0.0, right: 0.0 });
    view.textContainer().setLineFragmentPadding(0.0);
}

/// How the address of a part in a [`LinkText`] begins. Its number follows.
const LINK: &str = "uxide-part:";

/// What a [`LinkText`] knows.
struct Links {
    spans: Prop<Vec<Span>>,
    /// Without it only the links take touches: all others belong to what is around the text.
    is_selectable: bool,
    /// When a link was tapped last, in seconds.
    last: Cell<f64>,
    /// The link that was clicked.
    #[cfg(target_abi = "macabi")]
    under_pointer: Cell<usize>,
}

define_class!(
    /// A text with parts that can be tapped. The system tells about them, so a screen reader finds them
    /// too, and the keyboard of an iPad.
    // SAFETY: UITextView may be subclassed; `pointInside:withEvent:` is made to be overridden. No `Drop` impl.
    #[unsafe(super(UITextView, UIScrollView, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideLinkText"]
    #[ivars = Links]
    struct LinkText;

    impl LinkText {
        #[unsafe(method(pointInside:withEvent:))]
        fn is_inside(&self, point: CGPoint, event: Option<&UIEvent>) -> bool {
            if self.ivars().is_selectable {
                // SAFETY: calls the method this one overrides, with its own arguments.
                return unsafe { msg_send![super(self), pointInside: point, withEvent: event] };
            }
            self.link_at(point).is_some()
        }

        /// On a Mac the text takes a click for selecting, and follows a link only in the window in front.
        /// A button that nobody sees takes the clicks on links there.
        #[cfg(target_abi = "macabi")]
        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit(&self, point: CGPoint, event: Option<&UIEvent>) -> Option<Retained<UIView>> {
            let link = self.link_at(point);
            let button = link.and_then(|number| {
                self.ivars().under_pointer.set(number);
                self.subviews().iter().find(|inner| inner.downcast_ref::<UIButton>().is_some())
            });
            // SAFETY: calls the method this one overrides, with its own arguments.
            button.or_else(|| unsafe { msg_send![super(self), hitTest: point, withEvent: event] })
        }
    }

    unsafe impl NSObjectProtocol for LinkText {}

    unsafe impl UIScrollViewDelegate for LinkText {}

    unsafe impl UITextViewDelegate for LinkText {
        /// Returns whether the system opens the address itself: never, it is only ours.
        #[unsafe(method(textView:shouldInteractWithURL:inRange:interaction:))]
        fn opens(&self, _: &UITextView, address: &NSURL, _: NSRange, how: NSInteger) -> bool {
            let number = address.absoluteString().and_then(|address| address.to_string().strip_prefix(LINK)?.parse().ok());
            // 0 is a tap. A long press would show a preview of the address.
            if how == 0
                && let Some(number) = number
            {
                self.tapped(number);
            }
            false
        }
    }
);

impl LinkText {
    fn new(spans: Prop<Vec<Span>>, is_selectable: bool, mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Links {
            spans,
            is_selectable,
            last: Cell::new(0.0),
            #[cfg(target_abi = "macabi")]
            under_pointer: Cell::new(0),
        });
        // SAFETY: the designated initializer of UITextView; without a container it makes its own.
        let this: Retained<Self> = unsafe {
            msg_send![super(this), initWithFrame: CGRect::default(), textContainer: None::<&NSTextContainer>]
        };
        // SAFETY: a view may be its own delegate; it holds that weakly.
        unsafe { this.setDelegate(Some(ProtocolObject::from_ref(&*this))) };
        // The parts have their own colors.
        // SAFETY: an empty dictionary has no value of a wrong type.
        unsafe { this.setLinkTextAttributes(Some(&NSDictionary::new())) };
        #[cfg(target_abi = "macabi")]
        {
            let (button, target) = (UIButton::new(mtm), this.clone());
            button.setIsAccessibilityElement(false, mtm);
            this.addSubview(&button);
            button.setFrame(this.bounds());
            button.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
            let target = objc2::rc::Weak::from_retained(&target);
            on_event(&button, UIControlEvents::TouchUpInside, mtm, move || {
                if let Some(text) = target.load() {
                    text.tapped(text.ivars().under_pointer.get());
                }
            });
        }
        if !is_selectable {
            // Nothing else is there to drag, and a list can begin to scroll here.
            if let Some(drag) = this.textDragInteraction() {
                drag.setEnabled(false);
            }
        }
        this
    }

    /// Runs what belongs to a part, once for each tap: on a Mac two can tell about the same one.
    fn tapped(&self, number: usize) {
        let now = NSProcessInfo::processInfo().systemUptime();
        if now - self.ivars().last.replace(now) < 0.1 {
            return;
        }
        if let Some(on_click) = self.ivars().spans.current().into_iter().nth(number).and_then(|span| span.on_click) {
            guard(|| on_click());
        }
    }

    /// The number of the link there. A few points beside it are enough, since letters are small.
    fn link_at(&self, point: CGPoint) -> Option<usize> {
        const SLOP: f64 = 6.0;
        let start = self.beginningOfDocument();
        let mut from = 0;
        for (number, span) in self.ivars().spans.current().into_iter().enumerate() {
            let length = span.text.encode_utf16().count() as NSInteger;
            let end = from + length;
            if span.on_click.is_some()
                && let Some(from) = self.positionFromPosition_offset(&start, from)
                && let Some(end) = self.positionFromPosition_offset(&start, end)
                && let Some(range) = self.textRangeFromPosition_toPosition(&from, &end)
            {
                let touches = self.selectionRectsForRange(&range).iter().any(|part| {
                    let CGRect { origin, size } = part.rect();
                    size.width > 0.0
                        && (origin.x - SLOP..origin.x + size.width + SLOP).contains(&point.x)
                        && (origin.y - SLOP..origin.y + size.height + SLOP).contains(&point.y)
                });
                if touches {
                    return Some(number);
                }
            }
            from = end;
        }
        None
    }
}

/// Whether a part of the text can be tapped, now or later: parts that change may become links.
fn may_have_links(text: &crate::Text) -> bool {
    match &text.spans {
        Some(Prop::Static(spans)) => spans.iter().any(|span| span.on_click.is_some()),
        Some(Prop::Dynamic(_)) => true,
        None => false,
    }
}

/// A text to select and copy from or with links in it, which a label cannot do.
fn selectable_text(element: &crate::Text, mtm: MainThreadMarker) -> Retained<UIView> {
    let view: Retained<UITextView> = match &element.spans {
        Some(spans) if may_have_links(element) => {
            Retained::into_super(LinkText::new(spans.clone(), element.selectable, mtm))
        }
        _ => UITextView::new(mtm),
    };
    view.setEditable(false);
    view.setScrollEnabled(false);
    view.setBackgroundColor(Some(&UIColor::clearColor()));
    no_space_around(&view);
    let container = view.textContainer();
    container.setMaximumNumberOfLines(element.max_lines as usize);
    if element.max_lines > 0 {
        container.setLineBreakMode(objc2_ui_kit::NSLineBreakMode::ByTruncatingTail);
    }
    let target = view.clone();
    let crate::Text { font_size, weight, line_height, align, max_scale, .. } = *element;
    let (content, own_font, own_color) = (element.content.clone(), element.font.clone(), element.color.clone());
    let spans = element.spans.clone();
    effect(move || {
        let theme = theme();
        let scale = max_scale.map_or(text_scale(), |max| text_scale().min(max));
        let size = font_size.unwrap_or(TEXT_SIZE) * scale / text_scale();
        let paragraph = NSMutableParagraphStyle::new();
        if let Some(height) = line_height {
            paragraph.setMinimumLineHeight(height * scale);
            paragraph.setMaximumLineHeight(height * scale);
        }
        paragraph.setAlignment(match align {
            Align::Start | Align::Stretch => NSTextAlignment::Natural,
            Align::Center => NSTextAlignment::Center,
            Align::End if right_to_left() => NSTextAlignment::Left,
            Align::End => NSTextAlignment::Right,
        });
        if let Some(spans) = &spans {
            let look = TextLook {
                size,
                weight,
                family: own_font.as_deref().or(theme.font_family()),
                color: own_color.as_ref().map_or(Color::Text, Prop::current),
                paragraph: Some(paragraph),
                scale: scale / text_scale(),
            };
            target.setAttributedText(Some(&styled_parts(&spans.current(), &look, &theme)));
            return changed(&target);
        }
        let font = font(size, weight, own_font.as_deref().or(theme.font_family()));
        let color = ui_color(own_color.as_ref().map_or(Color::Text, Prop::current), &theme);
        // SAFETY: the keys are UIKit's constants, each with a value of its type.
        let styled = unsafe {
            let attributes = NSDictionary::<NSString, AnyObject>::from_slices(
                &[NSParagraphStyleAttributeName, NSFontAttributeName, NSForegroundColorAttributeName],
                &[&**paragraph, &*font, &*color],
            );
            let content = text(&content.current());
            NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &content, Some(&attributes))
        };
        target.setAttributedText(Some(&styled));
        changed(&target);
    });
    Retained::into_super(Retained::into_super(view))
}

/// Creates the native view for one element and, recursively, its children.
fn build(node: &Node, mtm: MainThreadMarker) -> Rc<Item> {
    let _inside = crate::inspect::enter(node);
    let view = build_element(node, mtm);
    let mut wish = Wish {
        keeps_height: matches!(node, Node::Text(_) | Node::Switch(_) | Node::Spinner(_)),
        keeps_width: matches!(node, Node::Switch(_)),
        ..Wish::default()
    };
    if let Some(frame) = node.frame() {
        apply_frame(&view, frame);
        let now = |size: &Option<Prop<f64>>| size.as_ref().map(Prop::current);
        wish = Wish {
            width: now(&frame.width),
            height: now(&frame.height),
            min_width: now(&frame.min_width),
            max_width: now(&frame.max_width),
            grow: frame.grow,
            ..wish
        };
    }
    if let Node::Icon(icon) = node {
        wish.width = wish.width.or(Some(icon.size));
        wish.height = wish.height.or(Some(icon.size));
    }
    let item = Rc::new(Item {
        view,
        wish: Cell::new(wish),
        is_native: matches!(node, Node::Native(_) | Node::Canvas(_)),
        sizes: RefCell::default(),
    });
    if let Some(frame) = node.frame() {
        follow_sizes(&item, frame);
    }
    item
}

/// Lets the container around an element know when a size follows a signal.
fn follow_sizes(item: &Rc<Item>, frame: &Frame) {
    type Set = fn(&mut Wish, f64);
    let sizes: [(&Option<Prop<f64>>, Set); 4] = [
        (&frame.width, |wish, size| wish.width = Some(size)),
        (&frame.height, |wish, size| wish.height = Some(size)),
        (&frame.min_width, |wish, size| wish.min_width = Some(size)),
        (&frame.max_width, |wish, size| wish.max_width = Some(size)),
    ];
    for (size, set) in sizes {
        if let Some(size) = size.as_ref().filter(|size| size.is_dynamic()) {
            let item = item.clone();
            size.bind(move |size| {
                let mut wish = item.wish.get();
                set(&mut wish, size);
                if item.wish.replace(wish) != wish {
                    item.sizes.borrow_mut().clear();
                    changed(&item.view);
                }
            });
        }
    }
}

/// The view of a container with these children.
fn filled(arrangement: Arrangement, children: &[Node], mtm: MainThreadMarker) -> Retained<BoxView> {
    let container = BoxView::new(arrangement, mtm);
    for child in children {
        container.insert(build(child, mtm), None);
    }
    container
}

macro_rules! flow {
    ($element:expr, $horizontal:expr, $wrap:expr) => {
        Flow {
            horizontal: $horizontal,
            wrap: $wrap,
            gap: $element.gap,
            padding: $element.padding.edges(),
            align: $element.align,
            justify: $element.justify,
        }
    };
}

fn build_element(node: &Node, mtm: MainThreadMarker) -> Retained<UIView> {
    match node {
        Node::View(view) => {
            let flow = Arrangement::Flow(flow!(view, false, false));
            let native = Retained::into_super(filled(flow, &view.children, mtm));
            decorate!(&native, view, mtm);
            native
        }
        Node::Row(row) => {
            let flow = Arrangement::Flow(flow!(row, true, row.wrap));
            let native = Retained::into_super(filled(flow, &row.children, mtm));
            decorate!(&native, row, mtm);
            native
        }
        Node::Layers(layers) => {
            let arrangement = Arrangement::Layers(layers.padding.edges());
            let native = Retained::into_super(filled(arrangement, &layers.children, mtm));
            decorate!(&native, layers, mtm);
            native
        }
        Node::ScrollView(view) => {
            let content = filled(Arrangement::Flow(flow!(view, false, false)), &view.children, mtm);
            let scroll = Scroller::new(content, &view.scrolling, mtm);
            scroll.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::OnDrag);
            on_refresh(&scroll, &view.refresh, mtm);
            let native = Retained::into_super(Retained::into_super(scroll));
            decorate!(&native, view, mtm);
            native
        }
        Node::Fragment(children) => Retained::into_super(filled(Arrangement::Region, children, mtm)),
        Node::Dynamic(dynamic) => {
            let region = BoxView::new(Arrangement::Region, mtm);
            let (target, dynamic) = (region.clone(), dynamic.clone());
            // Owns the effects of the current children, so they stop with them.
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                let places = Places::before(&target);
                let old = target.ivars().items.borrow().clone();
                for item in old {
                    take_away(&item.view);
                }
                children_scope.replace(None);
                let ((), scope) = Scope::run(|| {
                    for node in &nodes {
                        target.insert(build(node, mtm), None);
                    }
                });
                children_scope.replace(Some((scope, state)));
                changed(&target);
                if let Some(places) = places {
                    places.glide();
                }
            });
            Retained::into_super(region)
        }
        Node::Keyed(element) => late::keyed(element),
        Node::Text(element) if element.selectable || may_have_links(element) => selectable_text(element, mtm),
        Node::Text(element) => {
            let label = UILabel::new(mtm);
            label.setNumberOfLines(element.max_lines as NSInteger);
            label.setTextAlignment(match element.align {
                Align::Start | Align::Stretch => NSTextAlignment::Natural,
                Align::Center => NSTextAlignment::Center,
                Align::End if right_to_left() => NSTextAlignment::Left,
                Align::End => NSTextAlignment::Right,
            });
            // The font follows the theme, so it is set in an effect.
            let max_scale = element.max_scale;
            let (target, size, weight, own_font) =
                (label.clone(), element.font_size.unwrap_or(TEXT_SIZE), element.weight, element.font.clone());
            effect(move || {
                let theme = theme();
                let family = own_font.as_deref().or(theme.font_family());
                // SAFETY: the font is valid and non-null.
                // Take back what the text must not grow any further.
                let size = max_scale.map_or(size, |max| size * (max / text_scale()).min(1.0));
                unsafe { target.setFont(Some(&font(size, weight, family))) };
                changed(&target);
            });
            if let Some(spans) = element.spans.clone() {
                let (target, color, own_font) = (label.clone(), element.color.clone(), element.font.clone());
                let line_height = element.line_height;
                effect(move || {
                    let theme = theme();
                    let scale = max_scale.map_or(1.0, |max| (max / text_scale()).min(1.0));
                    let paragraph = line_height.map(|height| {
                        let paragraph = NSMutableParagraphStyle::new();
                        paragraph.setMinimumLineHeight(height * scale * text_scale());
                        paragraph.setMaximumLineHeight(height * scale * text_scale());
                        paragraph.setAlignment(target.textAlignment());
                        paragraph
                    });
                    let look = TextLook {
                        size: size * scale,
                        weight,
                        family: own_font.as_deref().or(theme.font_family()),
                        color: color.as_ref().map_or(Color::Text, Prop::current),
                        paragraph,
                        scale,
                    };
                    target.setAttributedText(Some(&styled_parts(&spans.current(), &look, &theme)));
                    changed(&target);
                });
                return Retained::into_super(label);
            }
            let target = label.clone();
            let color = element.color.clone().unwrap_or(Prop::Static(Color::Text));
            // SAFETY: the color is a valid, non-null UIColor.
            bind_color(&color, move |color| unsafe { target.setTextColor(Some(color)) });
            let (target, line_height) = (label.clone(), element.line_height);
            let content = element.content.clone();
            effect(move || {
                let scale = max_scale.map_or(text_scale(), |max| text_scale().min(max));
                set_label_text(&target, &content.current(), line_height.map(|height| height * scale));
                changed(&target);
            });
            Retained::into_super(label)
        }
        Node::Button(element) => late::button(element),
        Node::TextInput(element) => late::text_input(element),
        Node::Switch(element) => late::switch_(element),
        Node::Spinner(element) => late::spinner(element),
        Node::Icon(element) => late::icon(element),
        Node::Canvas(element) => late::canvas(element),
        Node::Image(element) => late::image(element),
        Node::List(element) => late::list(element),
        Node::Native(element) => late::native(element),
        Node::Tabs(_) => missing("`Tabs` must be the root element of the app", mtm),
        Node::Tab(_) => missing("`Tab` belongs directly inside `Tabs`", mtm),
        Node::Stack(stack) => ControllerView::holding(late::stack(stack), mtm),
    }
}

/// Creates an element written in Swift, by the name given in `@objc(Name)`,
/// and connects its `value` and `onValue` to a signal.
fn swift_view(name: &str, native: &Native, mtm: MainThreadMarker) -> Retained<UIView> {
    let class = std::ffi::CString::new(name).ok().and_then(|name| objc2::runtime::AnyClass::get(&name));
    let Some(class) = class else {
        // One that is built on a library of others is only in an app that used it when
        // it was built.
        if name.starts_with("Uxide") {
            let name = &native.name;
            return missing(
                &format!("the app did not use `{name}` when it was built: stop `uxide run` and start it again"),
                mtm,
            );
        }
        return missing(&format!("iOS has no class `{name}`: put it in ios/ and mark it @objc({name})"), mtm);
    };
    // SAFETY: `new` creates an object of any class.
    let object: Retained<AnyObject> = unsafe { msg_send![class, new] };
    let Ok(view) = object.downcast::<UIView>() else {
        return missing(&format!("`{name}` must be a UIView subclass"), mtm);
    };
    if let Some(data) = &native.data
        && view.respondsToSelector(sel!(setData:))
    {
        let target = view.clone();
        data.bind(move |data| {
            // SAFETY: the class declares `data` as a String, so its setter takes one.
            unsafe {
                let _: () = msg_send![&*target, setData: &*text(&data)];
            }
            changed(&target);
        });
    }
    if let Some(report) = native.on_event.clone()
        && view.respondsToSelector(sel!(setOnEvent:))
    {
        let report = RcBlock::new(move |event: NonNull<NSString>| {
            // SAFETY: Swift passes a String, valid for the duration of the call.
            let event = unsafe { event.as_ref() }.to_string();
            guard(|| report(&event));
        });
        // SAFETY: the class declares `onEvent` as a closure taking a String.
        unsafe {
            let _: () = msg_send![&*view, setOnEvent: &*report];
        }
    }
    let Some(value) = native.value else {
        return view;
    };
    if view.respondsToSelector(sel!(setValue:)) {
        let target = view.clone();
        effect(move || {
            let current = value.get();
            // SAFETY: the class declares `value` as a Double, so its setter takes one.
            unsafe {
                let _: () = msg_send![&*target, setValue: current];
            }
            changed(&target);
        });
    }
    if view.respondsToSelector(sel!(setOnValue:)) {
        let report = RcBlock::new(move |picked: f64| {
            guard(|| {
                if value.get_untracked() != picked {
                    value.set(picked);
                }
            });
        });
        // SAFETY: the class declares `onValue` as a closure taking a Double.
        unsafe {
            let _: () = msg_send![&*view, setOnValue: &*report];
        }
    }
    view
}

/// Sends `[object selector:value]` for a whole-number property.
///
/// UIKit's text fields answer the text-input setters by forwarding them, so
/// they are not in the class's method list and the bindings' checked calls
/// (and key-value coding) refuse them. A plain message send reaches them.
///
/// # Safety
///
/// The object must respond to `selector`, taking one `NSInteger`.
unsafe fn send_integer(object: &NSObject, selector: Sel, value: isize) {
    type Send = unsafe extern "C-unwind" fn(*const NSObject, Sel, isize);
    // SAFETY: `objc_msgSend` is called with the signature of the method.
    unsafe {
        let send: Send = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn());
        send(object, selector, value);
    }
}

/// Sends `[object selector:value]` for an object property.
///
/// # Safety
///
/// The object must respond to `selector`, taking one object of `value`'s type.
unsafe fn send_object(object: &NSObject, selector: Sel, value: &AnyObject) {
    type Send = unsafe extern "C-unwind" fn(*const NSObject, Sel, *const AnyObject);
    // SAFETY: `objc_msgSend` is called with the signature of the method.
    unsafe {
        let send: Send = std::mem::transmute(objc2::ffi::objc_msgSend as unsafe extern "C-unwind" fn());
        send(object, selector, value);
    }
}

/// Applies a text field's keyboard, autofill and capitalization settings.
fn input_traits(field: &NSObject, input: &crate::TextInput) {
    let keyboard = match input.keyboard {
        Keyboard::Text => UIKeyboardType::Default,
        Keyboard::Number => UIKeyboardType::NumberPad,
        Keyboard::Decimal => UIKeyboardType::DecimalPad,
        Keyboard::Email => UIKeyboardType::EmailAddress,
        Keyboard::Phone => UIKeyboardType::PhonePad,
        Keyboard::Url => UIKeyboardType::URL,
    };
    // SAFETY: these are constants exported by UIKit.
    let content = input.content.map(|content| unsafe {
        match content {
            ContentType::Name => UITextContentTypeName,
            ContentType::Email => UITextContentTypeEmailAddress,
            ContentType::Password => UITextContentTypePassword,
            ContentType::NewPassword => UITextContentTypeNewPassword,
            ContentType::OneTimeCode => UITextContentTypeOneTimeCode,
        }
    });
    let return_key = input.return_key.map(|key| match key {
        ReturnKey::Done => UIReturnKeyType::Done,
        ReturnKey::Go => UIReturnKeyType::Go,
        ReturnKey::Next => UIReturnKeyType::Next,
        ReturnKey::Search => UIReturnKeyType::Search,
        ReturnKey::Send => UIReturnKeyType::Send,
    });
    // Emails, passwords and codes are never capitalized or "corrected".
    let literal = input.plain
        || matches!(input.keyboard, Keyboard::Email | Keyboard::Url)
        || matches!(
            input.content,
            Some(ContentType::Email | ContentType::Password | ContentType::NewPassword | ContentType::OneTimeCode)
        );
    // SAFETY: UITextField and UITextView implement UITextInputTraits, whose
    // setters take these types.
    unsafe {
        send_integer(field, sel!(setKeyboardType:), keyboard.0);
        if let Some(key) = return_key {
            send_integer(field, sel!(setReturnKeyType:), key.0);
        }
        if let Some(content) = content {
            send_object(field, sel!(setTextContentType:), content);
        }
        if literal {
            send_integer(field, sel!(setAutocapitalizationType:), UITextAutocapitalizationType::None.0);
            send_integer(field, sel!(setAutocorrectionType:), UITextAutocorrectionType::No.0);
        }
    }
}

#[cfg(not(target_abi = "macabi"))]
define_class!(
    /// Closes the keyboard after a tap that nothing else wants.
    // SAFETY: NSObject has no subclassing requirements; no `Drop` impl.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideOutside"]
    struct Outside;

    unsafe impl NSObjectProtocol for Outside {}

    impl Outside {
        #[unsafe(method(tapped:))]
        fn tapped(&self, gesture: &UIGestureRecognizer) {
            if let Some(window) = gesture.view() {
                window.endEditing(true);
            }
        }
    }

    unsafe impl UIGestureRecognizerDelegate for Outside {
        /// Not where a button, a row or another field is: who sends a message goes on typing.
        #[unsafe(method(gestureRecognizer:shouldReceiveTouch:))]
        fn is_outside(&self, _gesture: &UIGestureRecognizer, touch: &UITouch) -> bool {
            let mut next = touch.view();
            let mut is_wanted = false;
            while let Some(view) = next.filter(|_| !is_wanted) {
                // What is around a screen belongs to UIKit, which looks for taps of its own there.
                if view.downcast_ref::<ScreenView>().is_some() || view.downcast_ref::<UIWindow>().is_some() {
                    break;
                }
                let is_row = || view.downcast_ref::<UITableView>().is_some_and(|table| table.allowsSelection());
                let taps = || {
                    let all = view.gestureRecognizers();
                    all.is_some_and(|all| all.iter().any(|one| one.downcast_ref::<UITapGestureRecognizer>().is_some()))
                };
                // Whatever takes text has `insertText:`, also a field in a web page.
                is_wanted = view.downcast_ref::<UIControl>().is_some()
                    || view.respondsToSelector(sel!(insertText:))
                    || is_row()
                    || taps();
                next = view.superview();
            }
            !is_wanted
        }

        #[unsafe(method(gestureRecognizer:shouldRecognizeSimultaneouslyWithGestureRecognizer:))]
        fn together(&self, _gesture: &UIGestureRecognizer, _other: &UIGestureRecognizer) -> bool {
            true
        }
    }
);

/// From now on a tap beside the fields of this window closes the keyboard, which iOS leaves to each app.
#[cfg(not(target_abi = "macabi"))]
fn leave_by_tap(field: &UIView) {
    thread_local! {
        static OUTSIDE: OnceCell<Retained<Outside>> = const { OnceCell::new() };
        /// Sheets are in the window of the app, and covers in one of their own.
        static WINDOWS: RefCell<Vec<Weak<UIWindow>>> = const { RefCell::new(Vec::new()) };
    }
    let mtm = main_thread();
    let Some(window) = field.window() else { return };
    let is_known = WINDOWS.with_borrow_mut(|windows| {
        windows.retain(|known| known.load().is_some());
        let is_known = windows.iter().any(|known| known.load().is_some_and(|known| known == window));
        if !is_known {
            windows.push(Weak::from_retained(&window));
        }
        is_known
    });
    if is_known {
        return;
    }
    OUTSIDE.with(|outside| {
        let outside = outside.get_or_init(|| {
            // SAFETY: `init` is NSObject's initializer.
            unsafe { msg_send![super(Outside::alloc(mtm).set_ivars(())), init] }
        });
        let tap = UITapGestureRecognizer::new(mtm);
        // It only watches: everything gets its touches as before.
        tap.setCancelsTouchesInView(false);
        tap.setDelaysTouchesEnded(false);
        tap.setDelegate(Some(ProtocolObject::from_ref(&**outside)));
        // SAFETY: `tapped:` takes the recognizer.
        unsafe { tap.addTarget_action(outside, sel!(tapped:)) };
        window.addGestureRecognizer(&tap);
    });
}

/// Connects the focus of a field to its handlers and its handle.
fn follow_focus(field: &UIResponder, focus: Option<Focus>) {
    if let Some(focus) = focus {
        let field = field.retain();
        focus.bind(move |take| {
            // After the event that asks: a field that is being left would
            // close the keyboard again.
            let field = field.clone();
            crate::after(0, move || {
                if take {
                    field.becomeFirstResponder()
                } else {
                    field.resignFirstResponder()
                };
            });
        });
    }
}

/// Gives `field` the keyboard once it is on screen.
fn focus_soon(field: &UIResponder, autofocus: bool, mtm: MainThreadMarker) {
    if autofocus {
        let field = field.retain();
        Ios { mtm }.timeout(
            350,
            Box::new(move || {
                field.becomeFirstResponder();
            }),
        );
    }
}

/// A visible note in place of an element that cannot be shown here.
fn missing(message: &str, mtm: MainThreadMarker) -> Retained<UIView> {
    let label = UILabel::new(mtm);
    label.setNumberOfLines(0);
    label.setText(Some(&text(message)));
    // SAFETY: the color is a valid, non-null UIColor.
    unsafe { label.setTextColor(Some(&UIColor::systemRedColor())) };
    Retained::into_super(label)
}
