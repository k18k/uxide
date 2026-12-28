//! Menus that open on a widget. They hold the closures of the app and nothing in between.

use std::rc::Rc;

use gtk4::prelude::*;
use gtk4::{gdk, glib};

use crate::platform::guard;

/// One line of a menu.
#[derive(Clone)]
pub(crate) struct Entry {
    pub title: String,
    pub destructive: bool,
    pub disabled: bool,
    pub checked: bool,
    pub run: Rc<dyn Fn()>,
}

impl Default for Entry {
    fn default() -> Self {
        Entry { title: String::new(), destructive: false, disabled: false, checked: false, run: Rc::new(|| {}) }
    }
}

type Entries = Rc<dyn Fn() -> Vec<Entry>>;

/// Lets a menu open on a widget, with a click or with the right button. The returned function takes
/// it away.
pub(crate) fn attach(widget: &gtk4::Widget, on_tap: bool, entries: Entries) -> Box<dyn FnOnce()> {
    let mut controllers: Vec<gtk4::EventController> = Vec::new();
    if let Some(view) = widget.downcast_ref::<super::boxes::BoxView>() {
        view.feel();
    }
    let button = widget.downcast_ref::<gtk4::Button>().filter(|_| on_tap);
    let clicked = button.map(|button| {
        let entries = entries.clone();
        (button.clone(), button.connect_clicked(move |button| open(button.upcast_ref(), None, &entries)))
    });
    if clicked.is_none() {
        let click = gtk4::GestureClick::new();
        click.set_button(if on_tap { gdk::BUTTON_PRIMARY } else { gdk::BUTTON_SECONDARY });
        let own = entries.clone();
        click.connect_released(move |click, _, x, y| {
            click.set_state(gtk4::EventSequenceState::Claimed);
            if let Some(widget) = click.widget() {
                open(&widget, (!on_tap).then_some((x, y)), &own);
            }
        });
        controllers.push(click.upcast());
        let keys = gtk4::EventControllerKey::new();
        let own = entries.clone();
        keys.connect_key_pressed(move |keys, key, _, held| {
            let opens = match key {
                gdk::Key::Return | gdk::Key::space => on_tap,
                gdk::Key::Menu => !on_tap,
                gdk::Key::F10 => !on_tap && held.contains(gdk::ModifierType::SHIFT_MASK),
                _ => false,
            };
            match keys.widget().filter(|_| opens) {
                Some(widget) => {
                    open(&widget, None, &own);
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        controllers.push(keys.upcast());
        if on_tap {
            widget.set_focusable(true);
            widget.set_cursor_from_name(Some("pointer"));
        } else {
            let press = gtk4::GestureLongPress::builder().touch_only(true).build();
            press.connect_pressed(move |press, x, y| {
                press.set_state(gtk4::EventSequenceState::Claimed);
                if let Some(widget) = press.widget() {
                    open(&widget, Some((x, y)), &entries);
                }
            });
            controllers.push(press.upcast());
        }
    }
    controllers.iter().for_each(|controller| widget.add_controller(controller.clone()));
    let widget = widget.downgrade();
    Box::new(move || {
        if let Some((button, handler)) = clicked {
            button.disconnect(handler);
        }
        if let Some(widget) = widget.upgrade() {
            controllers.iter().for_each(|controller| widget.remove_controller(controller));
        }
    })
}

/// Opens it below a widget, or at a place in it.
fn open(widget: &gtk4::Widget, at: Option<(f64, f64)>, entries: &Entries) {
    let mut all = Vec::new();
    guard(|| all = entries());
    if all.is_empty() {
        return;
    }
    let list = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    let popover = gtk4::Popover::builder().child(&list).has_arrow(false).position(gtk4::PositionType::Bottom).build();
    popover.add_css_class("menu");
    let has_checks = all.iter().any(|entry| entry.checked);
    for entry in all {
        let line = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
        if has_checks {
            let mark = gtk4::Label::new(Some(if entry.checked { "✓" } else { "" }));
            mark.set_width_chars(2);
            line.append(&mark);
        }
        line.append(&gtk4::Label::new(Some(&entry.title)));
        let button = gtk4::Button::builder().child(&line).sensitive(!entry.disabled).build();
        button.add_css_class("flat");
        if entry.destructive {
            button.add_css_class("error");
        }
        button.update_property(&[gtk4::accessible::Property::Label(&entry.title)]);
        let (menu, run) = (popover.downgrade(), entry.run);
        button.connect_clicked(move |_| {
            if let Some(menu) = menu.upgrade() {
                menu.popdown();
            }
            guard(|| run());
        });
        list.append(&button);
    }
    popover.set_parent(widget);
    if let Some((x, y)) = at {
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    } else {
        popover.set_halign(gtk4::Align::Start);
    }
    popover.connect_closed(|popover| {
        let popover = popover.clone();
        super::soon(move || popover.unparent());
    });
    popover.popup();
}
