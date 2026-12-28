//! Pointing at an element with the mouse.

use std::time::Duration;

use uxide::linux::gtk4;

use gtk4::prelude::*;
use gtk4::{gdk, glib};

use crate::module::Reply;

/// What lies over the whole app.
fn overlay() -> Option<gtk4::Overlay> {
    crate::linux::app_window()?.child().and_downcast()
}

pub(super) fn pick(reply: Reply<Vec<u64>>) {
    let Some(overlay) = overlay() else { return reply(Vec::new()) };
    let glass = gtk4::Box::builder().hexpand(true).vexpand(true).css_classes(["uxide-glass"]).build();
    glass.set_cursor(gdk::Cursor::from_name("crosshair", None).as_ref());
    let click = gtk4::GestureClick::new();
    let own = glass.clone();
    let place = overlay.clone();
    click.connect_pressed(move |click, _, x, y| {
        click.set_state(gtk4::EventSequenceState::Claimed);
        place.remove_overlay(&own);
        let mut found: Vec<(f32, u64)> = crate::linux::all_elements()
            .into_iter()
            .filter(|(_, widget)| widget.is_mapped())
            .filter_map(|(id, widget)| {
                let bounds = widget.compute_bounds(&place)?;
                let point = gtk4::graphene::Point::new(x as f32, y as f32);
                bounds.contains_point(&point).then_some((bounds.width() * bounds.height(), id))
            })
            .collect();
        // Of two that are the same size the later one is inside.
        found.sort_by(|(one, a), (two, b)| one.total_cmp(two).then(b.cmp(a)));
        if let Some((_, id)) = found.first() {
            mark(*id, std::rc::Rc::new(|()| {}));
        }
        reply(found.into_iter().map(|(_, id)| id).collect());
    });
    glass.add_controller(click);
    overlay.add_overlay(&glass);
}

pub(super) fn mark(id: u64, reply: Reply<()>) {
    let widget = crate::linux::all_elements().into_iter().find(|(own, _)| *own == id).map(|(_, widget)| widget);
    if let (Some(overlay), Some(widget)) = (overlay(), widget)
        && let Some(bounds) = widget.compute_bounds(&overlay)
    {
        let frame = gtk4::Box::builder()
            .halign(gtk4::Align::Start)
            .valign(gtk4::Align::Start)
            .margin_start(bounds.x().max(0.0) as i32)
            .margin_top(bounds.y().max(0.0) as i32)
            .width_request(bounds.width() as i32)
            .height_request(bounds.height() as i32)
            .can_target(false)
            .css_classes(["uxide-mark"])
            .build();
        overlay.add_overlay(&frame);
        glib::timeout_add_local_once(Duration::from_millis(1400), move || overlay.remove_overlay(&frame));
    }
    reply(());
}
