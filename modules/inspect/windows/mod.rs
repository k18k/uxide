//! Pointing at an element with the mouse.

use crate::module::Reply;
use crate::platform::{guard, platform};
use crate::view::Color;
use crate::windows::bindings::{
    Border, CornerRadius, FrameworkElement, Grid, HorizontalAlignment, Panel, Point, Rect, Thickness, UIElement,
    VerticalAlignment,
};
use crate::windows::{Here, all_elements, base, did, host_window, look, soon};

/// Where an element is in the window, if it is there.
fn place(view: &UIElement, root: &UIElement) -> Option<Rect> {
    let own: FrameworkElement = base(view);
    if !did(own.IsLoaded()) {
        return None;
    }
    let size = (did(own.ActualWidth()) as f32, did(own.ActualHeight()) as f32);
    let all = Rect { x: 0.0, y: 0.0, width: size.0, height: size.1 };
    let place = view.TransformToVisual(root).and_then(|way| way.TransformBounds(all)).ok()?;
    (place.width > 0.0 && place.height > 0.0).then_some(place)
}

fn lay_over(root: &UIElement, view: &UIElement) {
    did(did(base::<Panel>(root).Children()).Append(view));
}

fn take_away(root: &UIElement, view: &UIElement) {
    let all = did(base::<Panel>(root).Children());
    let mut position = 0;
    if did(all.IndexOf(view, &mut position)) {
        did(all.RemoveAt(position));
    }
}

pub(super) fn pick(reply: Reply<Vec<u64>>) {
    let Some(root) = host_window() else { return reply(Vec::new()) };
    let glass = did(Grid::new());
    // Something that cannot be seen but takes the click: without a brush it would go through.
    did(base::<Panel>(&glass).SetBackground(&look::nothing()));
    let own = Here::new((root.clone(), reply));
    did(base::<UIElement>(&glass).PointerPressed(move |glass, press| {
        guard(|| {
            let (root, reply) = &*own;
            let (Some(glass), Some(press)) = (glass.as_ref(), press.as_ref()) else { return };
            did(press.SetHandled(true));
            let at: Point = did(did(press.GetCurrentPoint(root)).Position());
            let mut found: Vec<(f32, u64)> = all_elements()
                .into_iter()
                .filter_map(|(id, view)| {
                    let own = place(&view, root)?;
                    let is_in =
                        (own.x..own.x + own.width).contains(&at.x) && (own.y..own.y + own.height).contains(&at.y);
                    is_in.then_some((own.width * own.height, id))
                })
                .collect();
            // Of two that are the same size the later one is inside.
            found.sort_by(|(one, a), (two, b)| one.total_cmp(two).then(b.cmp(a)));
            let (root, glass, reply) = (root.clone(), base(glass), reply.clone());
            // WinUI still uses the glass here.
            soon(move || {
                take_away(&root, &glass);
                if let Some((_, id)) = found.first() {
                    mark(*id, std::rc::Rc::new(|()| {}));
                }
                reply(found.into_iter().map(|(_, id)| id).collect());
            });
        });
    }))
    .into_token();
    lay_over(&root, &base(&glass));
}

pub(super) fn mark(id: u64, reply: Reply<()>) {
    let view = all_elements().into_iter().find(|(own, _)| *own == id).map(|(_, view)| view);
    if let (Some(root), Some(view)) = (host_window(), view)
        && let Some(place) = place(&view, &root)
    {
        let frame = did(Border::new());
        did(frame.SetBorderBrush(&crate::reactive::untrack(|| look::brush(Color::Accent))));
        did(frame.SetBorderThickness(Thickness { left: 2.0, top: 2.0, right: 2.0, bottom: 2.0 }));
        did(frame.SetCornerRadius(CornerRadius { top_left: 4.0, top_right: 4.0, bottom_right: 4.0, bottom_left: 4.0 }));
        let own: FrameworkElement = base(&frame);
        did(own.SetHorizontalAlignment(HorizontalAlignment::Left));
        did(own.SetVerticalAlignment(VerticalAlignment::Top));
        did(own.SetWidth(place.width.into()));
        did(own.SetHeight(place.height.into()));
        did(own.SetMargin(Thickness { left: place.x.into(), top: place.y.into(), right: 0.0, bottom: 0.0 }));
        let frame: UIElement = base(&frame);
        did(frame.SetIsHitTestVisible(false));
        lay_over(&root, &frame);
        platform().timeout(1400, Box::new(move || take_away(&root, &frame)));
    }
    reply(());
}
