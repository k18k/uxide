//! What a screen reader, and every other program that works an app for somebody, hears of a
//! container: WinUI tells nothing of a panel. One with `on_click` is a button with the words that
//! are in it, and one with a `label` is a group with that name.

use std::cell::{Cell, OnceCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

use windows_collections::{IIterable, IVectorView};
use windows_core::{Compose, HSTRING, IInspectable, IUnknownImpl, Interface, Result, implement_decl};

use super::bindings::*;
use super::boxes::BoxState;
use super::here::Here;
use super::{base, touch};

/// The functions of a class of WinUI under one of Uxide, for what Uxide does not change.
#[derive(Clone, Default)]
pub(super) struct Class(Rc<OnceCell<*mut c_void>>);

impl Class {
    /// Some of the functions, such as `IUIElementOverrides`: the same ones as `extend` has got.
    pub fn get<I: Interface>(&self) -> Result<I> {
        let raw = self.0.get().copied().unwrap_or(std::ptr::null_mut());
        // SAFETY: `extend` has put an `I` there, and it lives as long as the object that asks.
        unsafe { I::from_raw_borrowed(&raw) }.cloned().ok_or_else(windows_core::Error::empty)
    }
}

/// An object of Uxide on its way to become a class of WinUI.
pub(super) struct Extends<'a, T>(T, &'a Cell<*mut Option<IInspectable>>);

impl<T: Compose> Compose for Extends<'_, T> {
    unsafe fn compose<'a>(this: Self) -> (IInspectable, &'a mut Option<IInspectable>) {
        // SAFETY: the caller promises what `T` asks for.
        let (outer, slot) = unsafe { T::compose(this.0) };
        this.1.set(slot);
        (outer, slot)
    }
}

/// Extends a class of WinUI by `own`, with the constructor `make`, and puts the functions `I` that
/// the class itself has into `class`.
pub(super) fn extend<I: Interface, T: Compose, C>(
    class: &Class,
    own: T,
    make: impl FnOnce(Extends<T>) -> Result<C>,
) -> Result<C> {
    let slot = Cell::new(std::ptr::null_mut());
    let made = make(Extends(own, &slot))?;
    // SAFETY: the slot is a part of `made`, which is alive, and nobody writes to it after `make`.
    let inner = unsafe { slot.get().as_ref() }.and_then(Option::as_ref).ok_or_else(windows_core::Error::empty)?;
    // Not counted: it is a part of `made`, which would otherwise keep itself alive for ever.
    let _ = class.0.set(inner.cast::<I>()?.as_raw());
    Ok(made)
}

/// The functions of an element that Uxide leaves to its class.
macro_rules! element_as_usual {
    () => {
        fn OnDisconnectVisualChildren(&self) -> windows_core::Result<()> {
            self.class.get::<$crate::windows::bindings::IUIElementOverrides>()?.OnDisconnectVisualChildren()
        }

        fn FindSubElementsForTouchTargeting(
            &self,
            point: &$crate::windows::bindings::Point,
            bounds: &$crate::windows::bindings::Rect,
        ) -> windows_core::Result<
            windows_collections::IIterable<windows_collections::IIterable<$crate::windows::bindings::Point>>,
        > {
            self.class
                .get::<$crate::windows::bindings::IUIElementOverrides>()?
                .FindSubElementsForTouchTargeting(*point, *bounds)
        }

        fn GetChildrenInTabFocusOrder(
            &self,
        ) -> windows_core::Result<windows_collections::IIterable<$crate::windows::bindings::DependencyObject>> {
            self.class.get::<$crate::windows::bindings::IUIElementOverrides>()?.GetChildrenInTabFocusOrder()
        }

        fn OnKeyboardAcceleratorInvoked(
            &self,
            args: windows_core::Ref<$crate::windows::bindings::KeyboardAcceleratorInvokedEventArgs>,
        ) -> windows_core::Result<()> {
            self.class
                .get::<$crate::windows::bindings::IUIElementOverrides>()?
                .OnKeyboardAcceleratorInvoked(args.as_ref())
        }

        fn OnProcessKeyboardAccelerators(
            &self,
            args: windows_core::Ref<$crate::windows::bindings::ProcessKeyboardAcceleratorEventArgs>,
        ) -> windows_core::Result<()> {
            self.class
                .get::<$crate::windows::bindings::IUIElementOverrides>()?
                .OnProcessKeyboardAccelerators(args.as_ref())
        }

        fn OnBringIntoViewRequested(
            &self,
            args: windows_core::Ref<$crate::windows::bindings::BringIntoViewRequestedEventArgs>,
        ) -> windows_core::Result<()> {
            self.class.get::<$crate::windows::bindings::IUIElementOverrides>()?.OnBringIntoViewRequested(args.as_ref())
        }

        fn PopulatePropertyInfoOverride(
            &self,
            name: &windows_core::HSTRING,
            info: windows_core::Ref<$crate::windows::bindings::AnimationPropertyInfo>,
        ) -> windows_core::Result<()> {
            self.class
                .get::<$crate::windows::bindings::IUIElementOverrides>()?
                .PopulatePropertyInfoOverride(&name.to_string_lossy(), info.as_ref())
        }
    };
}
pub(super) use element_as_usual;

/// Whether a screen reader hears of a container at all.
pub(super) fn peer_of(view: &Weak<BoxState>, panel: &UIElement) -> Option<Result<AutomationPeer>> {
    let is_button = touch::is_button(panel);
    if !is_button && AutomationProperties::GetName(&base::<DependencyObject>(panel)).is_ok_and(|name| name.is_empty()) {
        return None;
    }
    let class = Class::default();
    let peer = BoxPeer { state: Here::new(view.clone()), class: Here::new(class.clone()), is_button };
    let owner = base::<FrameworkElement>(panel);
    let made = extend::<IAutomationPeerOverrides, _, _>(&class, peer, |peer| {
        FrameworkElementAutomationPeer::CreateInstanceWithOwner_compose(&owner, peer)
    });
    Some(made.map(|peer| base(&peer)))
}

/// The words in a view, from the start to the end.
fn words(view: &DependencyObject, all: &mut Vec<String>) {
    if let Ok(text) = view.cast::<TextBlock>() {
        all.extend(text.Text().ok().filter(|text| !text.is_empty()));
    }
    for at in 0..VisualTreeHelper::GetChildrenCount(view).unwrap_or(0) {
        if let Ok(child) = VisualTreeHelper::GetChild(view, at) {
            words(&child, all);
        }
    }
}

struct BoxPeer {
    state: Here<Weak<BoxState>>,
    class: Here<Class>,
    is_button: bool,
}

implement_decl! {
    #[compose]
    impl BoxPeer as BoxPeer_Impl: [IAutomationPeerOverrides, IInvokeProvider, IToggleProvider]
}

impl BoxPeer {
    fn view(&self) -> Option<UIElement> {
        self.state.upgrade()?.view()
    }

    fn selected(&self) -> Option<bool> {
        self.state.upgrade()?.selected.get()
    }
}

/// What the class of WinUI says.
macro_rules! as_usual {
    ($($name:ident -> $answer:ty,)*) => {
        $(fn $name(&self) -> Result<$answer> {
            Ok(self.class.get::<IAutomationPeerOverrides>()?.$name()?.into())
        })*
    };
}

impl IAutomationPeerOverrides_Impl for BoxPeer_Impl {
    fn GetPatternCore(&self, pattern: PatternInterface) -> Result<IInspectable> {
        match pattern {
            PatternInterface::Invoke if self.is_button => Ok(self.to_interface::<IInvokeProvider>().cast()?),
            PatternInterface::Toggle if self.selected().is_some() => {
                Ok(self.to_interface::<IToggleProvider>().cast()?)
            }
            _ => self.class.get::<IAutomationPeerOverrides>()?.GetPatternCore(pattern),
        }
    }

    fn GetAutomationControlTypeCore(&self) -> Result<AutomationControlType> {
        Ok(if self.is_button { AutomationControlType::Button } else { AutomationControlType::Group })
    }

    fn GetNameCore(&self) -> Result<HSTRING> {
        let name = self.class.get::<IAutomationPeerOverrides>()?.GetNameCore()?;
        if !name.is_empty() || !self.is_button {
            return Ok(name.into());
        }
        let mut all = Vec::new();
        if let Some(view) = self.view() {
            words(&base(&view), &mut all);
        }
        Ok(all.join(", ").into())
    }

    fn IsEnabledCore(&self) -> Result<bool> {
        Ok(!self.is_button || self.view().is_some_and(|view| view.IsTabStop().unwrap_or(false)))
    }

    fn NavigateCore(&self, direction: AutomationNavigationDirection) -> Result<IInspectable> {
        self.class.get::<IAutomationPeerOverrides>()?.NavigateCore(direction)
    }

    fn GetPeerFromPointCore(&self, point: &Point) -> Result<AutomationPeer> {
        self.class.get::<IAutomationPeerOverrides>()?.GetPeerFromPointCore(*point)
    }

    fn GetElementFromPointCore(&self, point: &Point) -> Result<IInspectable> {
        self.class.get::<IAutomationPeerOverrides>()?.GetElementFromPointCore(*point)
    }

    as_usual! {
        GetAcceleratorKeyCore -> HSTRING,
        GetAccessKeyCore -> HSTRING,
        GetAutomationIdCore -> HSTRING,
        GetBoundingRectangleCore -> Rect,
        GetChildrenCore -> IVector<AutomationPeer>,
        GetClassNameCore -> HSTRING,
        GetClickablePointCore -> Point,
        GetHelpTextCore -> HSTRING,
        GetItemStatusCore -> HSTRING,
        GetItemTypeCore -> HSTRING,
        GetLabeledByCore -> AutomationPeer,
        GetLocalizedControlTypeCore -> HSTRING,
        GetOrientationCore -> AutomationOrientation,
        HasKeyboardFocusCore -> bool,
        IsContentElementCore -> bool,
        IsControlElementCore -> bool,
        IsKeyboardFocusableCore -> bool,
        IsOffscreenCore -> bool,
        IsPasswordCore -> bool,
        IsRequiredForFormCore -> bool,
        SetFocusCore -> (),
        GetFocusedElementCore -> IInspectable,
        GetLiveSettingCore -> AutomationLiveSetting,
        ShowContextMenuCore -> (),
        GetControlledPeersCore -> IVectorView<AutomationPeer>,
        GetAnnotationsCore -> IVector<AutomationPeerAnnotation>,
        GetPositionInSetCore -> i32,
        GetSizeOfSetCore -> i32,
        GetLevelCore -> i32,
        GetLandmarkTypeCore -> AutomationLandmarkType,
        GetLocalizedLandmarkTypeCore -> HSTRING,
        IsPeripheralCore -> bool,
        IsDataValidForFormCore -> bool,
        GetFullDescriptionCore -> HSTRING,
        GetDescribedByCore -> IIterable<AutomationPeer>,
        GetFlowsToCore -> IIterable<AutomationPeer>,
        GetFlowsFromCore -> IIterable<AutomationPeer>,
        GetCultureCore -> i32,
        GetHeadingLevelCore -> AutomationHeadingLevel,
        IsDialogCore -> bool,
    }
}

impl IInvokeProvider_Impl for BoxPeer_Impl {
    fn Invoke(&self) -> Result<()> {
        if let Some(view) = self.view() {
            touch::click(&view);
        }
        Ok(())
    }
}

impl IToggleProvider_Impl for BoxPeer_Impl {
    fn ToggleState(&self) -> Result<ToggleState> {
        Ok(if self.selected() == Some(true) { ToggleState::On } else { ToggleState::Off })
    }

    fn Toggle(&self) -> Result<()> {
        IInvokeProvider_Impl::Invoke(self)
    }
}
