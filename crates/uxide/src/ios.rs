//! iOS backend: creates one UIKit view per element, once.
//!
//! | Element      | UIKit                                        |
//! |--------------|----------------------------------------------|
//! | `View`       | vertical `UIStackView`                       |
//! | `Row`        | horizontal `UIStackView`                     |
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
use std::ffi::c_void;
use std::ptr::{NonNull, null_mut};
use std::rc::Rc;

use block2::{Block, RcBlock};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send, sel,
};
use objc2_core_foundation::{CGAffineTransform, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBlendMode, CGLineCap, CGLineJoin};
use objc2_foundation::{
    NSArray, NSAttributedString, NSCache, NSData, NSDate, NSDateFormatter, NSDictionary, NSError, NSHTTPURLResponse,
    NSHomeDirectory, NSIndexPath, NSInteger, NSLocale, NSMutableURLRequest, NSNotification, NSNotificationCenter,
    NSNumber, NSOperationQueue, NSProcessInfo, NSString, NSTimer, NSURL, NSURLCache, NSURLErrorCancelled,
    NSURLRequestCachePolicy, NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSURLSessionDataTask,
    NSUserDefaults, NSValue,
};
use objc2_quartz_core::{
    CABasicAnimation, CACornerMask, CAMediaTiming, CAMediaTimingFunction, kCAMediaTimingFunctionEaseInEaseOut,
};
use objc2_ui_kit::{
    NSAttributedStringNSStringDrawing, NSDirectionalEdgeInsets, NSFontAttributeName, NSForegroundColorAttributeName,
    NSIndexPathUIKitAdditions, NSLayoutConstraint, NSMutableParagraphStyle, NSObjectUIAccessibility,
    NSObjectUIAccessibilityContainer, NSParagraphStyleAttributeName, NSTextAlignment, NSValueUIGeometryExtensions,
    UIAccessibilityContainerType, UIAccessibilityIsReduceMotionEnabled, UIAccessibilityTraitSelected, UIAction,
    UIActivityIndicatorView, UIActivityViewController, UIAlertAction, UIAlertActionStyle, UIAlertController,
    UIAlertControllerStyle, UIApplication, UIBezierPath, UIButton, UIButtonType, UIColor, UIContextualAction,
    UIContextualActionStyle, UIControl, UIControlEvents, UIControlState, UIEvent, UIFont, UIFontDescriptor,
    UIFontDescriptorFamilyAttribute, UIFontDescriptorTraitsAttribute, UIFontMetrics, UIFontWeightBold,
    UIFontWeightMedium, UIFontWeightRegular, UIFontWeightSemibold, UIFontWeightTrait, UIGestureRecognizer,
    UIGestureRecognizerDelegate, UIGestureRecognizerState, UIGraphicsImageRenderer, UIGraphicsImageRendererContext,
    UIImage, UIImageRenderingMode, UIImageView, UIImpactFeedbackGenerator, UIImpactFeedbackStyle, UIKeyboardType,
    UILabel, UILayoutConstraintAxis, UILayoutFittingCompressedSize, UILongPressGestureRecognizer,
    UINavigationController, UIPanGestureRecognizer, UIPasteboard, UIRefreshControl, UIResponder, UIScreen,
    UIScrollView, UIScrollViewDelegate, UIScrollViewKeyboardDismissMode, UISheetPresentationControllerDetent,
    UIStackView, UIStackViewAlignment, UIStackViewDistribution, UISwipeActionsConfiguration, UISwitch,
    UITabBarController, UITabBarControllerDelegate, UITabBarControllerMode, UITabBarItem, UITableView, UITableViewCell,
    UITableViewCellStyle, UITableViewDataSource, UITableViewDelegate, UITextAutocapitalizationType,
    UITextAutocorrectionType, UITextBorderStyle, UITextContentTypeEmailAddress, UITextContentTypeName,
    UITextContentTypeNewPassword, UITextContentTypeOneTimeCode, UITextContentTypePassword, UITextField,
    UITextInputTraits, UITextView, UITextViewDelegate, UITraitCollection, UITraitEnvironment, UIUserInterfaceStyle,
    UIView, UIViewAnimationOptions, UIViewAutoresizing, UIViewContentMode, UIViewController,
};

use crate::canvas::{Mark, Point, Shape, Size};
use crate::icon::{Segment, parse_path};
use crate::module::{Cancel, NativeCall};
use crate::platform::{BuildScreen, Confirmed, Dialog, HttpDone, Platform, Request, Response, guard, set_platform};
use crate::reactive::{Scope, Signal, effect, hot, on_cleanup, permanent_signal, signal, untrack};
use crate::theme::{Mode, Rgb, Theme, theme, theme_mode};
use crate::view::{
    Align, Appear, Color, ContentType, Drag, Edges, Frame, Justify, Keyboard, KeyedRows, List, Native, Node, Prop,
    Refresh, SwipeAction, Weight,
};
use crate::window::{set_app_active, set_text_scale, set_window_size, text_scale};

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

/// Priority of "fill the screen": weaker than the wish of texts and buttons
/// to stay their natural size (250), so only views without a natural height
/// (scroll views, lists) grow to take the space that is left.
const FILL_SCREEN: f32 = 200.0;
/// The content-hugging priority of a view that takes leftover space.
const TAKES_SPACE: f32 = 1.0;
/// The content-hugging priority of a view that keeps its natural size beside
/// one that takes the leftover space. Nearly required: UIKit first guesses the
/// widths of texts that may wrap, and holds on to the guess with more than 750.
const KEEPS_SIZE: f32 = 999.0;
/// How much a text that keeps its size resists being cut off. More than others
/// insist on being narrow: a column is as wide as its longest text.
const KEEPS_TEXT: f32 = 999.5;
/// How much the invisible view at the end of a row or column insists on
/// having no size: less than everything beside it that has one.
const SPACER_GIVES: f32 = 2.0;
/// The same in a row that should be as wide as its content: more than text
/// elsewhere insists on its own width, less than the text in this row.
const SPACER_STAYS_SMALL: f32 = 600.0;
/// Wider than any screen: a label told it may be this wide reports the width
/// of its text on one line.
const UNBOUNDED_WIDTH: f64 = 100_000.0;
/// Marks the stack that holds the body of an `if`, `for` or `match`.
const REGION: NSInteger = 0x4B56;
/// Marks a line on one side of a container.
const EDGE: NSInteger = 0x4B57;
/// How much a row that breaks into lines insists on the width of a single
/// line: less than anything around it.
const NATURAL_WIDTH: f32 = 150.0;
/// How see-through a tappable container is while a finger is on it.
const PRESSED_ALPHA: f64 = 0.55;
/// The size of text that does not say otherwise.
const TEXT_SIZE: f64 = 17.0;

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

fn text(value: &str) -> Retained<NSString> {
    NSString::from_str(value)
}

// ---------------------------------------------------------------------------
// Theme: colors, appearance, fonts
// ---------------------------------------------------------------------------

fn fixed_color((red, green, blue): Rgb) -> Retained<UIColor> {
    UIColor::colorWithRed_green_blue_alpha(
        f64::from(red) / 255.0,
        f64::from(green) / 255.0,
        f64::from(blue) / 255.0,
        1.0,
    )
}

/// The UIKit color for a role: the theme's pair if it sets one (switching
/// with the appearance by itself), otherwise the system's own color.
fn ui_color(color: Color, theme: &Theme) -> Retained<UIColor> {
    if let Some((light, dark)) = theme.colors_of(color) {
        let (light, dark) = (fixed_color(light), fixed_color(dark));
        let provider = RcBlock::new(move |traits: NonNull<UITraitCollection>| -> NonNull<UIColor> {
            // SAFETY: UIKit passes a valid trait collection for the call.
            let dark_now = unsafe { traits.as_ref().userInterfaceStyle() } == UIUserInterfaceStyle::Dark;
            // The block owns both colors, so the returned one stays valid.
            NonNull::from(if dark_now { &*dark } else { &*light })
        });
        // SAFETY: the block returns a color it keeps alive.
        return unsafe { UIColor::colorWithDynamicProvider(&provider) };
    }
    match color {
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
        Color::Rgb(red, green, blue) => fixed_color((red, green, blue)),
    }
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
    #[ivars = RefCell<Option<Scope>>]
    struct ScreenView;
);

impl ScreenView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(RefCell::new(None));
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
    }
}

/// Builds a screen: a controller whose view shows `nodes` as a column inside
/// the safe area and above the keyboard.
fn screen(title: &str, nodes: &[Node], mtm: MainThreadMarker) -> (Retained<UIViewController>, Retained<ScreenView>) {
    let host = ScreenView::new(mtm);
    let background = host.clone();
    bind_color(&Prop::Static(Color::Background), move |color| background.setBackgroundColor(Some(color)));

    let content = match nodes {
        [single] => build(single, mtm),
        many => boxed(stack(many, Edges::default(), Flow::column(0.0), mtm)),
    };
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    host.addSubview(&content);

    let safe_area = host.safeAreaLayoutGuide();
    // Follows the keyboard: its top is the screen's bottom when none is shown.
    let keyboard = host.keyboardLayoutGuide();
    content.topAnchor().constraintEqualToAnchor(&safe_area.topAnchor()).setActive(true);
    content.leadingAnchor().constraintEqualToAnchor(&safe_area.leadingAnchor()).setActive(true);
    content.trailingAnchor().constraintEqualToAnchor(&safe_area.trailingAnchor()).setActive(true);
    // Content never passes the bottom, and stretches down to it only if it
    // has a part that can grow (see `FILL_SCREEN`); otherwise it sits at the top.
    content.bottomAnchor().constraintLessThanOrEqualToAnchor(&keyboard.topAnchor()).setActive(true);
    let fill = content.bottomAnchor().constraintEqualToAnchor(&keyboard.topAnchor());
    fill.setPriority(FILL_SCREEN);
    fill.setActive(true);

    let controller = UIViewController::new(mtm);
    controller.setView(Some(&host));
    if !title.is_empty() {
        controller.setTitle(Some(&text(title)));
    }
    (controller, host)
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

/// Draws one shape into the view that is being drawn now. The colors settle
/// for its appearance, and UIKit draws it again when that changes.
fn draw(shape: &Shape) {
    let theme = untrack(theme);
    match &shape.mark {
        Mark::Outline { segments, fill, stroke, dash } => {
            let path = bezier(segments, 1.0);
            if let Some(color) = fill {
                ui_color(*color, &theme).setFill();
                path.fillWithBlendMode_alpha(CGBlendMode::Normal, shape.opacity);
            }
            if let Some((width, color)) = stroke {
                ui_color(*color, &theme).setStroke();
                path.setLineWidth(*width);
                path.setLineJoinStyle(CGLineJoin::Round);
                if *dash > 0.0 {
                    let pattern: [CGFloat; 2] = [*dash, *dash];
                    // SAFETY: the pattern has the two numbers it says; UIKit copies them.
                    unsafe { path.setLineDash_count_phase(pattern.as_ptr(), 2, 0.0) };
                } else {
                    path.setLineCapStyle(CGLineCap::Round);
                }
                path.strokeWithBlendMode_alpha(CGBlendMode::Normal, shape.opacity);
            }
        }
        Mark::Label { text: content, at, size, weight, color, align } => {
            let font = font(*size, *weight, theme.font_family());
            let color = ui_color(*color, &theme).colorWithAlphaComponent(shape.opacity);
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

/// Turns the app's root element into the controller that shows it.
fn controller(node: &Node, mtm: MainThreadMarker) -> Retained<UIViewController> {
    match node {
        Node::Tabs(tabs) => {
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
        Node::Stack(stack) => {
            let (first, _) = screen(&stack.title, &stack.children, mtm);
            let navigation =
                UINavigationController::initWithRootViewController(UINavigationController::alloc(mtm), &first);
            if stack.hide_header {
                navigation.setNavigationBarHidden_animated(true, false);
                keep_swipe_back(&navigation, mtm);
            }
            Retained::into_super(navigation)
        }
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

/// Runs the root component once and returns the controller that shows it.
pub fn mount(root: impl FnOnce() -> Node, mtm: MainThreadMarker) -> Retained<UIViewController> {
    crate::tasks::set_call_home(|| {
        let go_on = RcBlock::new(crate::tasks::run_ready);
        // SAFETY: the block captures nothing, so any thread may run it.
        unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&go_on) };
    });
    set_platform(Rc::new(Ios { mtm }));
    // The first guess; `SizeView` corrects it when the app has only a part of
    // the screen.
    #[allow(deprecated)]
    let screen_size = UIScreen::mainScreen(mtm).bounds().size;
    set_window_size(screen_size.width, screen_size.height);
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
        let outcome = hot::end();
        println!("uxide: hot reload kept {} signals, reset {}", outcome.kept, outcome.dropped);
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
    observe("UIApplicationDidBecomeActiveNotification", |_| set_app_active(true));
    observe("UIApplicationWillResignActiveNotification", |_| set_app_active(false));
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

impl Ios {
    /// Gives a dialog of the system the app's appearance, which it does not
    /// take from the screen below it.
    fn dress(&self, controller: &UIViewController) {
        controller.setOverrideUserInterfaceStyle(interface_style(untrack(theme_mode)));
    }

    /// The navigation stack the user is looking at.
    fn navigation(&self) -> Option<Retained<UINavigationController>> {
        let mut root = ROOT.with_borrow(Clone::clone)?;
        // A root that chooses between layouts holds the one on screen.
        while !root.isKindOfClass(UITabBarController::class()) && !root.isKindOfClass(UINavigationController::class()) {
            root = root.childViewControllers().firstObject()?;
        }
        let visible = match root.downcast::<UITabBarController>() {
            // SAFETY: called on the main thread; the controller is alive.
            Ok(tabs) => unsafe { tabs.selectedViewController() }?,
            Err(root) => root,
        };
        visible.downcast::<UINavigationController>().ok()
    }

    /// The controller on top: the root, or whatever is presented over it.
    fn top(&self) -> Option<Retained<UIViewController>> {
        let mut top = ROOT.with_borrow(Clone::clone)?;
        while let Some(presented) = top.presentedViewController() {
            top = presented;
        }
        Some(top)
    }

    /// Builds a screen that owns its signals and effects.
    fn owned_screen(&self, title: &str, build: BuildScreen, as_sheet: bool) -> Retained<UIViewController> {
        let mtm = self.mtm;
        let ((controller, host), scope) = Scope::run(|| {
            let (controller, host) = screen(title, &[build()], mtm);
            follow_theme(&controller);
            if as_sheet {
                follow_theme_around(&controller);
            }
            (controller, host)
        });
        *host.ivars().borrow_mut() = Some(scope);
        controller
    }

    fn needs_stack(&self, what: &str) {
        self.show_error(&format!(
            "`{what}` needs a `Stack`: wrap the screen (or the tab's content) in `Stack {{ ... }}`."
        ));
    }
}

impl Platform for Ios {
    fn push(&self, title: String, build: BuildScreen) {
        let Some(navigation) = self.navigation() else {
            return self.needs_stack("push");
        };
        navigation.pushViewController_animated(&self.owned_screen(&title, build, false), true);
    }

    fn pop(&self) {
        if let Some(navigation) = self.navigation() {
            navigation.popViewControllerAnimated(true);
        }
    }

    fn pop_to_root(&self) {
        if let Some(navigation) = self.navigation() {
            navigation.popToRootViewControllerAnimated(true);
        }
    }

    fn replace(&self, title: String, build: BuildScreen) {
        let Some(navigation) = self.navigation() else {
            return self.needs_stack("replace");
        };
        let screens = NSArray::from_retained_slice(&[self.owned_screen(&title, build, false)]);
        navigation.setViewControllers_animated(&screens, false);
    }

    fn sheet(&self, build: BuildScreen) {
        let Some(top) = self.top() else {
            return;
        };
        let content = self.owned_screen("", build, true);
        if let Some(sheet) = content.sheetPresentationController() {
            // Half the screen first; dragging up gives the content the rest.
            let sizes: [Retained<UISheetPresentationControllerDetent>; 2] = [
                UISheetPresentationControllerDetent::mediumDetent(self.mtm),
                UISheetPresentationControllerDetent::largeDetent(self.mtm),
            ];
            sheet.setDetents(&NSArray::from_retained_slice(&sizes));
            sheet.setPrefersGrabberVisible(true);
        }
        top.presentViewController_animated_completion(&content, true, None);
    }

    fn dismiss_sheet(&self) {
        let root = ROOT.with_borrow(Clone::clone);
        if let (Some(top), Some(root)) = (self.top(), root)
            && top != root
        {
            top.dismissViewControllerAnimated_completion(true, None);
        }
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
        top.presentViewController_animated_completion(&share, true, None);
    }

    fn http(&self, request: Request, done: HttpDone) {
        let Some(address) = NSURL::URLWithString(&text(&request.url)) else {
            done(Err(format!("Not a valid address: {}", request.url)));
            return;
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
                        let status = response
                            .as_ref()
                            .and_then(|response| response.downcast_ref::<NSHTTPURLResponse>())
                            .map_or(200, |response| response.statusCode() as u16);
                        Ok(Response { status, body: data.map(NSData::to_vec).unwrap_or_default() })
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

    fn clipboard_set(&self, value: &str) {
        // SAFETY: the string is a valid, non-null NSString.
        unsafe { UIPasteboard::generalPasteboard().setString(Some(&text(value))) };
    }

    fn forget_pictures(&self) {
        // SAFETY: the cache is used on the main thread alone.
        READY.with(|ready| unsafe { ready.removeAllObjects() });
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
        if confirmed.is_some() {
            add(dialog.cancel.as_deref().unwrap_or("Cancel"), UIAlertActionStyle::Cancel, None);
        }
        let style = if dialog.destructive { UIAlertActionStyle::Destructive } else { UIAlertActionStyle::Default };
        add(dialog.action.as_deref().unwrap_or("OK"), style, confirmed);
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
    struct Scroller;

    impl Scroller {
        #[unsafe(method(touchesShouldCancelInContentView:))]
        fn touches_should_cancel(&self, view: &UIView) -> bool {
            // SAFETY: calls the method this one overrides.
            let usually: bool = unsafe { msg_send![super(self), touchesShouldCancelInContentView: view] };
            usually || view.downcast_ref::<UIButton>().is_some()
        }
    }
);

impl Scroller {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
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
    }
);

/// Whether a movement is a drag: in something that scrolls only a sideways one.
fn may_drag(gesture: &UIGestureRecognizer) -> bool {
    let Some(pan) = gesture.downcast_ref::<UIPanGestureRecognizer>() else {
        return true;
    };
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

/// Adds the system's wheel for pulling down to something that scrolls.
fn on_refresh(scroll: &UIScrollView, refresh: &Refresh, mtm: MainThreadMarker) {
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
    #[ivars = Signal<String>]
    struct TextViewDelegate;

    unsafe impl NSObjectProtocol for TextViewDelegate {}

    unsafe impl UIScrollViewDelegate for TextViewDelegate {}

    unsafe impl UITextViewDelegate for TextViewDelegate {
        #[unsafe(method(textViewDidChange:))]
        fn changed(&self, field: &UITextView) {
            let value = *self.ivars();
            let typed = field.text().to_string();
            guard(|| value.set(typed));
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
}

define_class!(
    /// A table cell that hosts one reusable row. It owns the row's index
    /// signal and effects; showing another item means setting the signal.
    // SAFETY: UITableViewCell may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UITableViewCell, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideRowCell"]
    #[ivars = RefCell<Option<(Signal<usize>, Scope)>>]
    struct RowCell;
);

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
                && let Some((index, _)) = &*reused.ivars().borrow()
            {
                let index = *index;
                guard(|| index.set(position));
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
        guard(|| {
            let row = self.ivars().row.clone();
            let (index, scope) = Scope::run(|| {
                let index = signal(position);
                if let Some(row) = row {
                    let content = build(&row(index), mtm);
                    content.setTranslatesAutoresizingMaskIntoConstraints(false);
                    let holder = cell.contentView();
                    holder.addSubview(&content);
                    let margins = holder.layoutMarginsGuide();
                    content.topAnchor().constraintEqualToAnchor(&margins.topAnchor()).setActive(true);
                    content.bottomAnchor().constraintEqualToAnchor(&margins.bottomAnchor()).setActive(true);
                    content.leadingAnchor().constraintEqualToAnchor(&margins.leadingAnchor()).setActive(true);
                    content.trailingAnchor().constraintEqualToAnchor(&margins.trailingAnchor()).setActive(true);
                }
                index
            });
            *cell.ivars().borrow_mut() = Some((index, scope));
        });
        Retained::into_super(cell)
    }
}

fn list(list: &List, mtm: MainThreadMarker) -> Retained<UIView> {
    let table = UITableView::new(mtm);
    let state = ListState {
        count: Cell::new(0),
        row: list.row.clone(),
        on_select: list.on_select.clone(),
        on_swipe: list.on_swipe.clone(),
    };
    on_refresh(&table, &list.refresh, mtm);
    table.setAllowsSelection(state.on_select.is_some());
    table.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::OnDrag);

    let source = ListSource::alloc(mtm).set_ivars(state);
    // SAFETY: `init` is NSObject's initializer.
    let source: Retained<ListSource> = unsafe { msg_send![super(source), init] };
    table.setDataSource(Some(ProtocolObject::from_ref(&*source)));
    // SAFETY: `source` implements UITableViewDelegate and outlives the table (see below).
    unsafe { table.setDelegate(Some(ProtocolObject::from_ref(&*source))) };

    let (target, feed) = (table.clone(), source.clone());
    list.count.bind(move |count| {
        feed.ivars().count.set(count);
        target.reloadData();
    });
    // The table does not retain its data source: keep it as long as the screen.
    on_cleanup(move || drop(source));

    Retained::into_super(Retained::into_super(table))
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[derive(Default)]
struct BoxState {
    /// The children that take a share of the leftover space, and the shares.
    growers: RefCell<Vec<(Retained<UIView>, f64)>>,
    /// Keep the sizes of the growing views in proportion.
    proportions: RefCell<Vec<Retained<NSLayoutConstraint>>>,
    /// Invisible views that take the leftover space when nothing grows, each
    /// with the rule that they would rather have no size.
    spacers: RefCell<Vec<(Retained<UIView>, Retained<NSLayoutConstraint>)>>,
    /// For a row that breaks into lines.
    wrap: RefCell<Option<Wrap>>,
    /// Whether the views are placed by such a row, this one or one around it,
    /// and not arranged by this stack.
    in_wrap: Cell<bool>,
    /// How long children glide to a new place, in milliseconds.
    glide: Cell<Option<f64>>,
}

/// A row that breaks into lines. UIStackView cannot do that, so the row holds
/// its children by the constraints here.
struct Wrap {
    flow: Flow,
    padding: Edges,
    height: Retained<NSLayoutConstraint>,
    /// The width on one line, for a place that does not decide the width.
    natural: Retained<NSLayoutConstraint>,
    places: Vec<WrapPlace>,
}

struct WrapPlace {
    view: Retained<UIView>,
    left: Retained<NSLayoutConstraint>,
    top: Retained<NSLayoutConstraint>,
}

define_class!(
    /// The column or row behind every container.
    // SAFETY: UIStackView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIStackView, UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideBox"]
    #[ivars = BoxState]
    struct BoxStack;

    impl BoxStack {
        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            // SAFETY: calls the method this one overrides.
            let () = unsafe { msg_send![super(self), layoutSubviews] };
            self.break_into_lines();
        }

        /// A box has no use for touches: they go to what is behind it, such
        /// as the catcher of a tappable container around it.
        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, point: CGPoint, event: Option<&UIEvent>) -> Option<Retained<UIView>> {
            // SAFETY: calls the method this one overrides.
            let hit: Option<Retained<UIView>> = unsafe { msg_send![super(self), hitTest: point, withEvent: event] };
            hit.filter(|hit| **hit != ***self)
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Option<Retained<NSArray>> {
            elements_of(self)
        }
    }
);

impl BoxStack {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(BoxState::default());
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
    }

    fn horizontal(&self) -> bool {
        self.axis() == UILayoutConstraintAxis::Horizontal
    }

    /// Adds an invisible view that takes the space that is left. Taps there
    /// go to what is behind the box.
    fn add_spacer(&self) -> Retained<UIView> {
        let spacer = UIView::new(self.mtm());
        spacer.setUserInteractionEnabled(false);
        let size = if self.horizontal() { spacer.widthAnchor() } else { spacer.heightAnchor() };
        let small = size.constraintEqualToConstant(0.0);
        small.setPriority(SPACER_GIVES);
        small.setActive(true);
        self.addArrangedSubview(&spacer);
        self.ivars().spacers.borrow_mut().push((spacer.clone(), small));
        spacer
    }

    fn grows(&self, child: &UIView) -> bool {
        self.ivars().growers.borrow().iter().any(|(view, _)| **view == *child)
    }

    /// Calls `visit` for the children, and for those of an `if` or `for`
    /// instead of it, with their share.
    fn each_child(&self, visit: &mut dyn FnMut(&UIView, f64)) {
        for child in self.arrangedSubviews().iter() {
            match child.downcast_ref::<BoxStack>() {
                Some(region) if child.tag() == REGION => region.each_child(visit),
                _ if self.ivars().spacers.borrow().iter().any(|(spacer, _)| **spacer == *child) => {}
                _ => {
                    let share = self
                        .ivars()
                        .growers
                        .borrow()
                        .iter()
                        .find(|(view, _)| **view == *child)
                        .map(|(_, share)| *share);
                    visit(&child, share.unwrap_or(0.0));
                }
            }
        }
    }

    /// Calls `visit` for every view on screen in the box, also for those in
    /// an `if` or `for`.
    fn each_view(&self, visit: &mut dyn FnMut(&UIView)) {
        for view in self.contents() {
            match view.downcast_ref::<BoxStack>() {
                Some(region) if view.tag() == REGION => region.each_view(visit),
                _ => visit(&view),
            }
        }
    }

    /// Lets an `if` or `for` stretch when something in it grows. Returns
    /// whether something in this box does.
    fn settle_regions(&self, axis: UILayoutConstraintAxis) -> bool {
        let mut grows = !self.ivars().growers.borrow().is_empty();
        for child in self.arrangedSubviews().iter() {
            if child.tag() == REGION
                && let Some(region) = child.downcast_ref::<BoxStack>()
            {
                let stretches = region.settle_regions(axis);
                let priority = if stretches { TAKES_SPACE } else { KEEPS_SIZE };
                region.setContentHuggingPriority_forAxis(priority, axis);
                grows |= stretches;
            }
        }
        grows
    }

    fn wraps(&self) -> bool {
        self.ivars().in_wrap.get()
    }

    /// Puts a view into the box, at the end or at a position.
    fn insert(&self, view: &UIView, position: Option<usize>) {
        match (self.wraps(), position) {
            (false, None) => self.addArrangedSubview(view),
            (false, Some(position)) => self.insertArrangedSubview_atIndex(view, position),
            (true, position) => {
                view.setTranslatesAutoresizingMaskIntoConstraints(false);
                match position {
                    Some(position) => self.insertSubview_atIndex(view, position as NSInteger),
                    None => self.addSubview(view),
                }
            }
        }
    }

    /// The views of the children, in order.
    fn contents(&self) -> Vec<Retained<UIView>> {
        if !self.wraps() {
            return self.arrangedSubviews().to_vec();
        }
        let is_child = |view: &Retained<UIView>| view.downcast_ref::<TapCatcher>().is_none() && view.tag() != EDGE;
        self.subviews().to_vec().into_iter().filter(is_child).collect()
    }

    /// Makes the body of an `if` or `for` a part of the row `around` it that
    /// breaks into lines.
    fn join_wrap(&self, around: &UIView) {
        if self.ivars().in_wrap.replace(true) {
            return;
        }
        for view in self.arrangedSubviews().iter() {
            // It stays a subview.
            self.removeArrangedSubview(&view);
        }
        self.setTranslatesAutoresizingMaskIntoConstraints(false);
        self.topAnchor().constraintEqualToAnchor(&around.topAnchor()).setActive(true);
        self.bottomAnchor().constraintEqualToAnchor(&around.bottomAnchor()).setActive(true);
        self.leadingAnchor().constraintEqualToAnchor(&around.leadingAnchor()).setActive(true);
        self.trailingAnchor().constraintEqualToAnchor(&around.trailingAnchor()).setActive(true);
    }

    /// Collects what is shown in a row that breaks into lines, also from
    /// within an `if` or `for`.
    fn collect_items(&self, items: &mut Vec<Retained<UIView>>) {
        for view in self.contents() {
            if view.isHidden() {
                continue;
            }
            match view.downcast_ref::<BoxStack>() {
                Some(region) if view.tag() == REGION => {
                    region.join_wrap(self);
                    region.collect_items(items);
                }
                _ => items.push(view),
            }
        }
    }

    /// Places the children of a row that breaks into lines. Changing a
    /// constraint makes UIKit lay out again, so nothing is set that is right.
    fn break_into_lines(&self) {
        // Taken out: measuring may come back here.
        let Some(mut wrap) = self.ivars().wrap.take() else {
            return;
        };
        let mut items = Vec::new();
        self.collect_items(&mut items);
        let mut old = std::mem::take(&mut wrap.places);
        for view in items {
            let known = old.iter().position(|place| place.view == view).map(|index| old.swap_remove(index));
            wrap.places.push(known.unwrap_or_else(|| {
                keep_natural_width(&view);
                let left = view.leadingAnchor().constraintEqualToAnchor(&self.leadingAnchor());
                let top = view.topAnchor().constraintEqualToAnchor(&self.topAnchor());
                let inside = view.trailingAnchor().constraintLessThanOrEqualToAnchor(&self.trailingAnchor());
                inside.setPriority(KEEPS_SIZE);
                for constraint in [&left, &top, &inside] {
                    constraint.setActive(true);
                }
                WrapPlace { view, left, top }
            }));
        }
        let Edges { top, bottom, start, end } = wrap.padding;
        // Before the first layout the window is the best guess.
        let known = self.bounds().size.width;
        let width = if known > 0.0 { known } else { untrack(crate::window_size).width };
        let space = (width - start - end).max(0.0);
        let gap = wrap.flow.gap;
        let sizes: Vec<CGSize> = wrap
            .places
            .iter()
            .map(|place| {
                // SAFETY: a constant exported by UIKit.
                let mut size = place.view.systemLayoutSizeFittingSize(unsafe { UILayoutFittingCompressedSize });
                size.width = size.width.min(space);
                size
            })
            .collect();

        let set = |constraint: &NSLayoutConstraint, value: f64| {
            if (constraint.constant() - value).abs() > 0.1 {
                constraint.setConstant(value);
            }
        };
        let mut y = top;
        let mut from = 0;
        while from < sizes.len() {
            let (mut to, mut used) = (from + 1, sizes[from].width);
            while to < sizes.len() && used + gap + sizes[to].width <= space + 0.5 {
                used += gap + sizes[to].width;
                to += 1;
            }
            let height = sizes[from..to].iter().fold(0.0, |height: f64, size| height.max(size.height));
            let left_over = (space - used).max(0.0);
            let (mut x, between) = match wrap.flow.justify {
                Justify::Start => (0.0, 0.0),
                Justify::Center => (left_over / 2.0, 0.0),
                Justify::End => (left_over, 0.0),
                Justify::SpaceBetween => (0.0, left_over / (to - from - 1).max(1) as f64),
            };
            for (place, size) in wrap.places[from..to].iter().zip(&sizes[from..to]) {
                let down = match wrap.flow.align {
                    Align::Start | Align::Stretch => 0.0,
                    Align::Center => (height - size.height) / 2.0,
                    Align::End => height - size.height,
                };
                set(&place.left, start + x);
                set(&place.top, y + down);
                x += size.width + gap + between;
            }
            y += height;
            from = to;
            if from < sizes.len() {
                y += gap;
            }
        }
        set(&wrap.height, y + bottom);
        let gaps = gap * sizes.len().saturating_sub(1) as f64;
        set(&wrap.natural, start + end + gaps + sizes.iter().map(|size| size.width).sum::<f64>());
        self.ivars().wrap.replace(Some(wrap));
    }

    /// Splits the leftover space between the children that grow, or gives it
    /// to the spacers when none does. Called again when an `if` or a `for`
    /// in this box changes.
    fn share_space(&self) {
        if self.wraps() {
            self.setNeedsLayout();
            return self.break_into_lines();
        }
        let (mut growers, mut others) = (Vec::new(), Vec::new());
        self.each_child(&mut |child, share| {
            if share > 0.0 { growers.push((child.retain(), share)) } else { others.push(child.retain()) }
        });
        for old in self.ivars().proportions.take() {
            old.setActive(false);
        }
        for (spacer, _) in &*self.ivars().spacers.borrow() {
            spacer.setHidden(!growers.is_empty());
        }
        for child in &others {
            // In a row, a container (a chip, a badge) is as wide as what is
            // in it, and so is text beside a growing sibling.
            let boxed = child.downcast_ref::<UIStackView>().is_some();
            if self.horizontal() && (boxed || !growers.is_empty()) {
                keep_natural_width(child);
            }
        }
        self.settle_regions(self.axis());
        for (view, _) in &growers {
            view.setContentHuggingPriority_forAxis(TAKES_SPACE, self.axis());
            view.setContentCompressionResistancePriority_forAxis(TAKES_SPACE, self.axis());
        }
        let Some(((first, first_share), rest)) = growers.split_first() else {
            return;
        };
        let proportions = rest.iter().map(|(view, share)| {
            let ratio = share / first_share;
            let constraint = if self.horizontal() {
                view.widthAnchor().constraintEqualToAnchor_multiplier(&first.widthAnchor(), ratio)
            } else {
                view.heightAnchor().constraintEqualToAnchor_multiplier(&first.heightAnchor(), ratio)
            };
            constraint.setActive(true);
            constraint
        });
        self.ivars().proportions.replace(proportions.collect());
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
        let container = around.downcast_ref::<BoxStack>()?;
        let time = container.ivars().glide.get().filter(|_| !UIAccessibilityIsReduceMotionEnabled())?;
        let mut children = Vec::new();
        container.each_view(&mut |view| children.push((view.retain(), center_in_window(view))));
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
    if let Some(region) = view.downcast_ref::<BoxStack>()
        && view.tag() == REGION
    {
        // A row of a `for`: what is in it goes by itself.
        let mut children = Vec::new();
        region.each_view(&mut |child| children.push(child.retain()));
        children.iter().for_each(|child| take_away(child));
        return view.removeFromSuperview();
    }
    let leaving = LEAVING.with_borrow_mut(|leaving| {
        leaving.retain(|(known, ..)| known.load().is_some());
        let index = leaving.iter().position(|(known, ..)| known.load().is_some_and(|known| *known == *view))?;
        Some(leaving.swap_remove(index))
    });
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

/// Tells the box around an `if` or a `for` that its children are others now.
fn share_space_around(region: &UIView) {
    if let Some(around) = box_around(region)
        && let Some(parent) = around.downcast_ref::<BoxStack>()
    {
        parent.share_space();
    }
}

/// How a container arranges its children.
#[derive(Clone, Copy)]
struct Flow {
    axis: UILayoutConstraintAxis,
    gap: f64,
    align: Align,
    justify: Justify,
}

impl Flow {
    fn column(gap: f64) -> Flow {
        Flow { axis: UILayoutConstraintAxis::Vertical, gap, align: Align::Stretch, justify: Justify::Start }
    }

    fn horizontal(self) -> bool {
        self.axis == UILayoutConstraintAxis::Horizontal
    }

    /// An empty stack with this arrangement.
    fn stack(self, mtm: MainThreadMarker) -> Retained<BoxStack> {
        let stack = BoxStack::new(mtm);
        stack.setAxis(self.axis);
        stack.setSpacing(self.gap);
        stack.setAlignment(match self.align {
            Align::Stretch => UIStackViewAlignment::Fill,
            Align::Start => UIStackViewAlignment::Leading,
            Align::Center => UIStackViewAlignment::Center,
            Align::End => UIStackViewAlignment::Trailing,
        });
        if self.justify == Justify::SpaceBetween {
            stack.setDistribution(UIStackViewDistribution::EqualSpacing);
        }
        stack
    }
}

/// Makes `view` as wide as its content, for a place in a row.
///
/// UIKit has no natural width for a label that may wrap until it is told how
/// wide the label may get; without one, the label takes an arbitrary share
/// of the row. The cost: such a label does not wrap, it is cut off if the
/// row is too narrow for it.
fn keep_natural_width(view: &UIView) {
    view.setContentHuggingPriority_forAxis(KEEPS_SIZE, UILayoutConstraintAxis::Horizontal);
    if let Some(label) = view.downcast_ref::<UILabel>() {
        label.setPreferredMaxLayoutWidth(UNBOUNDED_WIDTH);
        label.setContentCompressionResistancePriority_forAxis(KEEPS_TEXT, UILayoutConstraintAxis::Horizontal);
    } else if let Some(inner) = view.downcast_ref::<BoxStack>() {
        if inner.horizontal() {
            for (_, small) in &*inner.ivars().spacers.borrow() {
                small.setPriority(SPACER_STAYS_SMALL);
            }
        }
        for child in inner.arrangedSubviews().iter() {
            keep_natural_width(&child);
        }
    } else if let Some(layers) = view.downcast_ref::<LayersView>() {
        for layer in layers.subviews().iter() {
            keep_natural_width(&layer);
        }
    }
}

/// If `view` is the body of an `if`, `for` or `match`, makes it continue the
/// arrangement of `parent`: the same direction, spacing and alignment, for
/// it and for the regions nested in it.
fn continue_arrangement(view: &UIView, parent: &UIStackView) {
    if view.tag() != REGION {
        return;
    }
    let Some(region) = view.downcast_ref::<BoxStack>() else {
        return;
    };
    if parent.downcast_ref::<BoxStack>().is_some_and(BoxStack::wraps) {
        // The row takes it in when it breaks into lines.
        return;
    }
    region.setAxis(parent.axis());
    region.setSpacing(parent.spacing());
    region.setAlignment(parent.alignment());
    for inner in region.arrangedSubviews().iter() {
        continue_arrangement(&inner, region);
        // What a loop puts in a row is as wide as its content.
        if region.horizontal() && inner.tag() != REGION && !region.grows(&inner) {
            keep_natural_width(&inner);
        }
    }
    if region.axis() == UILayoutConstraintAxis::Horizontal && region.arrangedSubviews().count() > 0 {
        // The row's leftover space goes after the loop's items, not into them.
        region.setContentHuggingPriority_forAxis(KEEPS_SIZE, UILayoutConstraintAxis::Horizontal);
    }
}

/// A box as the plain view it is.
fn boxed(stack: Retained<BoxStack>) -> Retained<UIView> {
    Retained::into_super(Retained::into_super(stack))
}

/// Builds a row whose children go on in another line when they do not fit.
fn wrapping_row(children: &[Node], padding: Edges, flow: Flow, mtm: MainThreadMarker) -> Retained<BoxStack> {
    let row = flow.stack(mtm);
    row.ivars().in_wrap.set(true);
    let height = row.heightAnchor().constraintEqualToConstant(0.0);
    height.setPriority(KEEPS_SIZE);
    let natural = row.widthAnchor().constraintEqualToConstant(0.0);
    natural.setPriority(NATURAL_WIDTH);
    height.setActive(true);
    natural.setActive(true);
    row.ivars().wrap.replace(Some(Wrap { flow, padding, height, natural, places: Vec::new() }));
    for child in children {
        row.insert(&build(child, mtm), None);
    }
    row.break_into_lines();
    row
}

/// Builds a container's stack: children in order, with the leftover space
/// going to the children that `grow`, or to where `justify` puts it.
fn stack(children: &[Node], padding: Edges, flow: Flow, mtm: MainThreadMarker) -> Retained<BoxStack> {
    let stack = flow.stack(mtm);
    if padding != Edges::default() {
        let Edges { top, bottom, start, end } = padding;
        stack.setLayoutMarginsRelativeArrangement(true);
        stack.setDirectionalLayoutMargins(NSDirectionalEdgeInsets { top, leading: start, bottom, trailing: end });
    }

    // A row's width is always decided from outside, so something has to take
    // the leftover: without a growing child, an invisible spacer does. A
    // column keeps its natural height unless told to push its children away
    // from the top.
    let (before, after) = match flow.justify {
        Justify::Start => (false, flow.horizontal()),
        Justify::Center => (true, true),
        Justify::End => (true, false),
        Justify::SpaceBetween => (false, false),
    };
    let leading = before.then(|| stack.add_spacer());
    if let Some(leading) = &leading {
        // The gap is between children; a spacer is not one of them.
        stack.setCustomSpacing_afterView(0.0, leading);
    }
    let mut last = None;
    for child in children {
        let view = build(child, mtm);
        // The body of an `if` or `for` continues this container's arrangement.
        continue_arrangement(&view, &stack);
        stack.addArrangedSubview(&view);
        let grow = child.frame().map_or(0.0, |frame| frame.grow);
        if grow > 0.0 {
            stack.ivars().growers.borrow_mut().push((view.clone(), grow));
        }
        last = Some(view);
    }
    if after {
        if let Some(last) = &last {
            stack.setCustomSpacing_afterView(0.0, last);
        }
        let trailing = stack.add_spacer();
        if let Some(leading) = &leading {
            // Equal spacers on both sides center the children.
            let equal = if flow.horizontal() {
                leading.widthAnchor().constraintEqualToAnchor(&trailing.widthAnchor())
            } else {
                leading.heightAnchor().constraintEqualToAnchor(&trailing.heightAnchor())
            };
            equal.setActive(true);
        }
    }
    stack.share_space();
    stack
}

/// Applies what every visible element has: fixed size and opacity.
fn apply_frame(view: &UIView, frame: &Frame) {
    if let Some(width) = frame.width {
        view.widthAnchor().constraintEqualToConstant(width).setActive(true);
    }
    if let Some(height) = frame.height {
        view.heightAnchor().constraintEqualToConstant(height).setActive(true);
    }
    let mtm = view.mtm();
    if let Some(label) = &frame.label {
        name_for_readers(view, label, mtm);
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
    let parts: [(&Option<Prop<f64>>, Set); 5] = [
        (&frame.opacity, |look, value| look.opacity.set(value)),
        (&frame.offset_x, |look, value| look.x.set(value)),
        (&frame.offset_y, |look, value| look.y.set(value)),
        (&frame.scale, |look, value| look.scale.set(value)),
        (&frame.rotate, |look, value| look.turn.set(value)),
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
    let is_container = [BoxStack::class(), LayersView::class()].contains(&view.class())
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

/// The parts of an element's look that can change while it is shown.
struct Look {
    opacity: Cell<f64>,
    x: Cell<f64>,
    y: Cell<f64>,
    scale: Cell<f64>,
    turn: Cell<f64>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            opacity: Cell::new(1.0),
            x: Cell::new(0.0),
            y: Cell::new(0.0),
            scale: Cell::new(1.0),
            turn: Cell::new(0.0),
        }
    }
}

impl Look {
    fn apply(&self, view: &UIView) {
        let (sin, cos) = self.turn.get().to_radians().sin_cos();
        let scale = self.scale.get();
        view.setAlpha(self.opacity.get());
        view.setTransform(CGAffineTransform {
            a: scale * cos,
            b: scale * sin,
            c: -scale * sin,
            d: scale * cos,
            tx: self.x.get(),
            ty: self.y.get(),
        });
    }
}

define_class!(
    /// Views on top of each other. A touch goes to the highest layer that has
    /// something to touch there; the empty parts of a layer let it through.
    // SAFETY: UIView may be subclassed like this; no `Drop` impl.
    #[unsafe(super(UIView, UIResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UxideLayersView"]
    #[ivars = ()]
    struct LayersView;

    impl LayersView {
        #[unsafe(method_id(hitTest:withEvent:))]
        fn hit_test(&self, point: CGPoint, event: Option<&UIEvent>) -> Option<Retained<UIView>> {
            self.touched(point, event)
        }

        #[unsafe(method_id(accessibilityElements))]
        fn accessibility_elements(&self) -> Option<Retained<NSArray>> {
            elements_of(self)
        }
    }
);

impl LayersView {
    fn touched(&self, point: CGPoint, event: Option<&UIEvent>) -> Option<Retained<UIView>> {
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

    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        // SAFETY: `init` is UIView's designated no-argument initializer.
        unsafe { msg_send![super(this), init] }
    }
}

/// Whether an element may want all the height there is, now or later.
fn may_fill(node: &Node) -> bool {
    match node {
        Node::ScrollView(_) | Node::List(_) | Node::Native(_) | Node::Dynamic(_) | Node::Keyed(_) => true,
        Node::View(view) => view.frame.grow > 0.0 || view.children.iter().any(may_fill),
        Node::Row(row) => row.frame.grow > 0.0 || row.children.iter().any(may_fill),
        Node::Layers(layers) => layers.frame.grow > 0.0 || layers.children.iter().any(may_fill),
        Node::Fragment(children) => children.iter().any(may_fill),
        other => other.frame().is_some_and(|frame| frame.grow > 0.0),
    }
}

/// Whether a view is one of those that show or arrange something and do
/// nothing with touches.
fn only_shows(view: &UIView) -> bool {
    let class = view.class();
    [UIView::class(), BoxStack::class(), UILabel::class(), UIImageView::class(), LayersView::class()].contains(&class)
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
                animate: $element.frame.animate,
                animate_layout: $element.animate_layout,
            },
            $mtm,
        )
    };
}

/// The fields of a container element that say how it looks.
struct Looks<'a> {
    background: &'a Option<Prop<Color>>,
    /// The upper and the lower ones.
    corners: (f64, f64),
    borders: Edges,
    border_color: &'a Option<Prop<Color>>,
    shadow: f64,
    on_click: &'a Option<Rc<dyn Fn()>>,
    on_long_press: &'a Option<Rc<dyn Fn()>>,
    on_drag: &'a Option<Rc<dyn Fn(Drag)>>,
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
        animate,
        animate_layout,
    } = looks;
    if let Some(stack) = view.downcast_ref::<BoxStack>() {
        stack.ivars().glide.set(animate_layout);
    }
    if let Some(background) = background {
        let target = view.retain();
        let shown = Cell::new(false);
        bind_color(background, move |color| {
            let (target, color) = (target.clone(), color.retain());
            let time = animate.filter(|_| shown.replace(true));
            animated(time, mtm, move || target.setBackgroundColor(Some(&color)));
        });
    }
    let (above, below) = corners;
    if above > 0.0 || below > 0.0 {
        let layer = view.layer();
        // A layer has one radius, for the corners it is told.
        layer.setCornerRadius(above.max(below));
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
    if let Some(held) = held {
        on_long_press(view, held.clone(), mtm);
    }
    if let Some(dragged) = dragged {
        on_drag(view, dragged.clone(), mtm);
    }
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
        self.wanted.replace(source.clone());
        if !source.contains("://") {
            let picture = (!source.is_empty()).then(|| UIImage::imageNamed(&text(&source))).flatten();
            return self.view.setImage(picture.as_deref());
        }
        let target = self.pixels();
        let key = text(&format!("{}x{} {source}", target.width, target.height));
        // SAFETY: the cache is used on the main thread alone.
        let known = READY.with(|ready| unsafe { ready.objectForKey(&key) });
        if let Some(picture) = known {
            self.view.setImage(Some(&picture));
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
            move |picture| {
                if let Some(picture) = &picture {
                    // SAFETY: a loaded picture does not change; the cache is
                    // used on the main thread alone.
                    READY.with(|ready| unsafe {
                        let CGSize { width, height } = picture.size();
                        ready.setObject_forKey_cost(picture, &key, (width * height * 4.0) as usize);
                    });
                }
                // Another picture may be wanted by now.
                if let Some(own) = own.upgrade()
                    && *own.wanted.borrow() == source
                {
                    own.loaded(picture.as_deref());
                }
            },
        );
        self.loading.replace(task);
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
    done: impl Fn(Option<Retained<UIImage>>) + 'static,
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
        let picture = data.filter(|_| !failed && status < 400).and_then(UIImage::imageWithData).map(|picture| {
            // SAFETY: nobody else has this picture yet.
            let CGSize { width, height } = unsafe { picture.size() };
            // As large as needed to cover the target.
            let part = (target.width / width).max(target.height / height).min(1.0);
            let smaller = CGSize::new((width * part).ceil(), (height * part).ceil());
            picture.imageByPreparingThumbnailOfSize(smaller).unwrap_or(picture)
        });
        let retry = failed && !is_cancelled && policy != NSURLRequestCachePolicy::ReturnCacheDataDontLoad;
        let answer = Cell::new(Some((done.take(), picture)));
        let (source, headers) = (source.clone(), headers.clone());
        let deliver = RcBlock::new(move || {
            let Some((Some(done), picture)) = answer.take() else {
                return;
            };
            if is_cancelled {
                // Nobody waits for it.
            } else if retry {
                load_picture(&source, &headers, target, NSURLRequestCachePolicy::ReturnCacheDataDontLoad, done);
            } else {
                guard(|| done(picture));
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

/// Creates the native view for one element and, recursively, its children.
fn build(node: &Node, mtm: MainThreadMarker) -> Retained<UIView> {
    let view = build_element(node, mtm);
    if let Some(frame) = node.frame() {
        apply_frame(&view, frame);
    }
    view
}

fn build_element(node: &Node, mtm: MainThreadMarker) -> Retained<UIView> {
    match node {
        Node::View(view) => {
            let flow = Flow {
                axis: UILayoutConstraintAxis::Vertical,
                gap: view.gap,
                align: view.align,
                justify: view.justify,
            };
            let column = stack(&view.children, view.padding.edges(), flow, mtm);
            if view.frame.height.is_some() && view.justify == Justify::Start && !view.children.iter().any(may_fill) {
                // The height is given, so the content stays at the top instead
                // of stretching.
                column.add_spacer();
            }
            let native = boxed(column);
            decorate!(&native, view, mtm);
            native
        }
        Node::Row(row) => {
            let flow =
                Flow { axis: UILayoutConstraintAxis::Horizontal, gap: row.gap, align: row.align, justify: row.justify };
            let padding = row.padding.edges();
            let native = boxed(if row.wrap {
                wrapping_row(&row.children, padding, flow, mtm)
            } else {
                stack(&row.children, padding, flow, mtm)
            });
            decorate!(&native, row, mtm);
            native
        }
        Node::Fragment(children) => boxed(stack(children, Edges::default(), Flow::column(0.0), mtm)),
        Node::Dynamic(dynamic) => {
            // A column of its own; hidden while empty, so it takes no space
            // and no gap in its parent.
            let region = Flow::column(0.0).stack(mtm);
            region.setTag(REGION);
            let (target, dynamic) = (region.clone(), dynamic.clone());
            // Owns the effects of the current children, so they stop with them.
            let children_scope = RefCell::new(None);
            effect(move || {
                let Some((nodes, state)) = dynamic.render() else {
                    return;
                };
                let places = Places::before(&target);
                for old in target.contents() {
                    take_away(&old);
                }
                children_scope.replace(None);
                target.ivars().growers.borrow_mut().clear();
                let ((), scope) = Scope::run(|| {
                    for node in &nodes {
                        let view = build(node, mtm);
                        continue_arrangement(&view, &target);
                        let grow = node.frame().map_or(0.0, |frame| frame.grow);
                        if grow > 0.0 {
                            target.ivars().growers.borrow_mut().push((view.clone(), grow));
                        } else if target.horizontal() && view.tag() != REGION {
                            keep_natural_width(&view);
                        }
                        target.insert(&view, None);
                    }
                });
                children_scope.replace(Some((scope, state)));
                target.setHidden(nodes.is_empty());
                share_space_around(&target);
                if let Some(places) = places {
                    places.glide();
                }
            });
            boxed(region)
        }
        Node::ScrollView(view) => {
            let scroll = Scroller::new(mtm);
            scroll.setKeyboardDismissMode(UIScrollViewKeyboardDismissMode::OnDrag);
            on_refresh(&scroll, &view.refresh, mtm);
            let flow = Flow {
                axis: UILayoutConstraintAxis::Vertical,
                gap: view.gap,
                align: view.align,
                justify: view.justify,
            };
            let content = stack(&view.children, view.padding.edges(), flow, mtm);
            content.setTranslatesAutoresizingMaskIntoConstraints(false);
            scroll.addSubview(&content);

            // The content defines the scrollable area and is as wide as the
            // scroll view, so it only scrolls vertically.
            let scrollable = scroll.contentLayoutGuide();
            let frame = scroll.frameLayoutGuide();
            content.topAnchor().constraintEqualToAnchor(&scrollable.topAnchor()).setActive(true);
            content.bottomAnchor().constraintEqualToAnchor(&scrollable.bottomAnchor()).setActive(true);
            content.leadingAnchor().constraintEqualToAnchor(&scrollable.leadingAnchor()).setActive(true);
            content.trailingAnchor().constraintEqualToAnchor(&scrollable.trailingAnchor()).setActive(true);
            content.widthAnchor().constraintEqualToAnchor(&frame.widthAnchor()).setActive(true);

            let native = Retained::into_super(Retained::into_super(scroll));
            decorate!(&native, view, mtm);
            native
        }
        Node::Layers(element) => {
            let layers = LayersView::new(mtm);
            for child in &element.children {
                let view = build(child, mtm);
                if let (Node::View(layer), Some(stack)) = (child, view.downcast_ref::<BoxStack>())
                    && layer.justify == Justify::Start
                    && !layer.children.iter().any(may_fill)
                {
                    // The layer is as tall as the others, its children are not.
                    stack.add_spacer();
                }
                view.setTranslatesAutoresizingMaskIntoConstraints(false);
                layers.addSubview(&view);
                let Edges { top, bottom, start, end } = element.padding.edges();
                view.topAnchor().constraintEqualToAnchor_constant(&layers.topAnchor(), top).setActive(true);
                view.bottomAnchor().constraintEqualToAnchor_constant(&layers.bottomAnchor(), -bottom).setActive(true);
                view.leadingAnchor().constraintEqualToAnchor_constant(&layers.leadingAnchor(), start).setActive(true);
                view.trailingAnchor().constraintEqualToAnchor_constant(&layers.trailingAnchor(), -end).setActive(true);
            }
            let native = Retained::into_super(layers);
            decorate!(&native, element, mtm);
            native
        }
        Node::Keyed(keyed) => {
            let region = Flow::column(0.0).stack(mtm);
            region.setTag(REGION);
            let (target, keyed) = (region.clone(), keyed.clone());
            let mut shown = KeyedRows::default();
            effect(move || {
                let places = Places::before(&target);
                keyed.update(
                    &mut shown,
                    |node| build(node, mtm),
                    |row: &Retained<UIView>| take_away(row),
                    |row, position| {
                        if !target.wraps() {
                            target.removeArrangedSubview(row);
                        }
                        continue_arrangement(row, &target);
                        target.insert(row, Some(position));
                    },
                );
                target.setHidden(shown.is_empty());
                share_space_around(&target);
                if let Some(places) = places {
                    places.glide();
                }
            });
            boxed(region)
        }
        Node::Text(element) => {
            let label = UILabel::new(mtm);
            label.setNumberOfLines(element.max_lines as NSInteger);
            label.setTextAlignment(match element.align {
                Align::Start | Align::Stretch => NSTextAlignment::Natural,
                Align::Center => NSTextAlignment::Center,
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
            });
            let target = label.clone();
            let color = element.color.clone().unwrap_or(Prop::Static(Color::Text));
            // SAFETY: the color is a valid, non-null UIColor.
            bind_color(&color, move |color| unsafe { target.setTextColor(Some(color)) });
            let (target, line_height) = (label.clone(), element.line_height);
            let content = element.content.clone();
            effect(move || {
                let scale = max_scale.map_or(text_scale(), |max| text_scale().min(max));
                set_label_text(&target, &content.current(), line_height.map(|height| height * scale));
            });
            Retained::into_super(label)
        }
        Node::Button(button) => {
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
                });
            }
            let target = native.clone();
            button.label.bind(move |label| {
                target.setTitle_forState(Some(&text(&label)), UIControlState::Normal);
            });
            let target = native.clone();
            button.disabled.bind(move |disabled| target.setEnabled(!disabled));
            if let Some(on_click) = button.on_click.clone() {
                on_event(&native, UIControlEvents::TouchUpInside, mtm, move || on_click());
            }
            Retained::into_super(Retained::into_super(native))
        }
        Node::TextInput(input) if input.multiline => {
            let field = UITextView::new(mtm);
            // Grows with its text instead of scrolling inside itself.
            field.setScrollEnabled(false);
            let (target, size) = (field.clone(), input.font_size.unwrap_or(TEXT_SIZE));
            effect(move || target.setFont(Some(&font(size, Weight::Regular, theme().font_family()))));
            let layer = field.layer();
            layer.setCornerRadius(8.0);
            layer.setBorderWidth(1.0);
            // SAFETY: the color is valid; a layer keeps its own copy of the CGColor.
            bind_color(&Prop::Static(Color::Separator), move |color| {
                layer.setBorderColor(Some(&*unsafe { resolved(color).CGColor() }))
            });
            input_traits(&field, input);
            if let Some(value) = input.value {
                let target = field.clone();
                effect(move || {
                    let wanted = value.get();
                    if target.text().to_string() != wanted {
                        target.setText(Some(&text(&wanted)));
                    }
                });
                let delegate = TextViewDelegate::alloc(mtm).set_ivars(value);
                // SAFETY: `init` is NSObject's initializer.
                let delegate: Retained<TextViewDelegate> = unsafe { msg_send![super(delegate), init] };
                // SAFETY: the delegate implements the protocol and is kept below.
                unsafe { field.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
                // The field does not retain its delegate: keep it as long as the screen.
                on_cleanup(move || drop(delegate));

                // A UITextView has no placeholder of its own.
                let hint = UILabel::new(mtm);
                hint.setText(Some(&text(&input.placeholder)));
                // SAFETY: the color is a valid, non-null UIColor.
                unsafe { hint.setTextColor(Some(&UIColor::placeholderTextColor())) };
                hint.setIsAccessibilityElement(false, mtm);
                let (target, size) = (hint.clone(), input.font_size.unwrap_or(TEXT_SIZE));
                // SAFETY: the font is a valid, non-null UIFont.
                effect(move || unsafe { target.setFont(Some(&font(size, Weight::Regular, theme().font_family()))) });
                hint.setTranslatesAutoresizingMaskIntoConstraints(false);
                field.addSubview(&hint);
                // Where the text begins: UITextView's own insets.
                hint.topAnchor().constraintEqualToAnchor_constant(&field.topAnchor(), 8.0).setActive(true);
                hint.leadingAnchor().constraintEqualToAnchor_constant(&field.leadingAnchor(), 5.0).setActive(true);
                effect(move || hint.setHidden(value.with(|value| !value.is_empty())));
            }
            focus_soon(&field, input.autofocus, mtm);
            Retained::into_super(Retained::into_super(field))
        }
        Node::TextInput(input) => {
            let field = UITextField::new(mtm);
            field.setBorderStyle(UITextBorderStyle::RoundedRect);
            field.setPlaceholder(Some(&text(&input.placeholder)));
            field.setSecureTextEntry(input.secure);
            let (target, size) = (field.clone(), input.font_size.unwrap_or(TEXT_SIZE));
            effect(move || target.setFont(Some(&font(size, Weight::Regular, theme().font_family()))));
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
            on_event(&field, UIControlEvents::EditingDidEndOnExit, mtm, move || {
                if let Some(on_submit) = &on_submit {
                    on_submit();
                }
            });
            focus_soon(&field, input.autofocus, mtm);
            Retained::into_super(Retained::into_super(field))
        }
        Node::Switch(switch) => {
            let native = UISwitch::new(mtm);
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
        Node::Spinner(_) => {
            let spinner = UIActivityIndicatorView::new(mtm);
            spinner.startAnimating();
            Retained::into_super(spinner)
        }
        Node::Icon(icon) => {
            let native = UIImageView::new(mtm);
            native.setImage(Some(&icon_image(&icon.path, icon.size, icon.stroke)));
            native.setContentMode(UIViewContentMode::Center);
            native.widthAnchor().constraintEqualToConstant(icon.size).setActive(true);
            native.heightAnchor().constraintEqualToConstant(icon.size).setActive(true);
            let target = native.clone();
            let color = icon.color.clone().unwrap_or(Prop::Static(Color::Text));
            // SAFETY: the color is a valid, non-null UIColor.
            bind_color(&color, move |color| unsafe { target.setTintColor(Some(color)) });
            Retained::into_super(native)
        }
        Node::Canvas(canvas) => {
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
        Node::Image(image) => {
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
                native.layer().setCornerRadius(image.corner_radius);
            }
            let picture = Rc::new(Picture {
                view: native.clone(),
                size: CGSize::new(image.frame.width.unwrap_or(0.0), image.frame.height.unwrap_or(0.0)),
                headers: image.headers.clone(),
                fade: image.frame.appear.map(|_| image.frame.animate.unwrap_or(APPEAR_TIME)),
                on_load: image.on_load.clone(),
                on_error: image.on_error.clone(),
                wanted: RefCell::new(String::new()),
                loading: RefCell::new(None),
            });
            // An address that never changes does not keep it.
            let kept = picture.clone();
            on_cleanup(move || drop(kept));
            image.source.bind(move |source| picture.show(source));
            Retained::into_super(native)
        }
        Node::List(element) => list(element, mtm),
        Node::Native(native) => match (&native.ios, &native.swift) {
            (Some(build), _) => build(mtm),
            (None, Some(class)) => swift_view(class, native, mtm),
            (None, None) => missing(&format!("`{}` has no iOS implementation", native.name), mtm),
        },
        Node::Tabs(_) => missing("`Tabs` must be the root element of the app", mtm),
        Node::Tab(_) => missing("`Tab` belongs directly inside `Tabs`", mtm),
        Node::Stack(_) => missing("On iOS a `Stack` must be the root element or the only child of a `Tab`", mtm),
    }
}

/// Creates an element written in Swift, by the name given in `@objc(Name)`,
/// and connects its `value` and `onValue` to a signal.
fn swift_view(name: &str, native: &Native, mtm: MainThreadMarker) -> Retained<UIView> {
    let class = std::ffi::CString::new(name).ok().and_then(|name| objc2::runtime::AnyClass::get(&name));
    let Some(class) = class else {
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
        });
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
        if let Some(content) = content {
            send_object(field, sel!(setTextContentType:), content);
        }
        if literal {
            send_integer(field, sel!(setAutocapitalizationType:), UITextAutocapitalizationType::None.0);
            send_integer(field, sel!(setAutocorrectionType:), UITextAutocorrectionType::No.0);
        }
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
