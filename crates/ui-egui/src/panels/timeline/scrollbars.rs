use super::{Drag, FilmcraftApp, Rect, Sense, Stroke, Tokens, pos2, vec2};
use crate::widgets::ZoomThumbPart;

/// The narrowest the zoom scroll bar's thumb gets: room for its two handles and a part between
/// them to grab.
const MIN_THUMB_W: f32 = 34.0;

/// Where the zoom scroll bar's thumb is: (left edge, width, seconds of scroll per point of thumb
/// travel), on a bar spanning `extent` seconds (the professional Timeline's
/// `layout::timeline_extent`; the Simple one's sequence and a little after). The thumb is as wide
/// as the share of the Timeline in view (never narrower than
/// [`MIN_THUMB_W`]) and its travel covers the whole scroll range, so it reaches both ends of the
/// bar and moves with the pointer when dragged.
fn zoom_thumb(bar: Rect, extent: f64, scroll: f64, pps: f64) -> (f32, f32, f64) {
    let vis = bar.width() as f64 / pps.max(1e-9);
    let total = extent.max(vis);
    let w = ((vis / total) as f32 * bar.width()).clamp(MIN_THUMB_W.min(bar.width()), bar.width());
    let travel = (bar.width() - w).max(0.0);
    let range = (total - vis).max(0.0);
    let at = if range > 0.0 { (scroll / range).clamp(0.0, 1.0) as f32 * travel } else { 0.0 };
    (bar.min.x + at, w, if travel > 0.5 { range / travel as f64 } else { 0.0 })
}

/// Draw the zoom scroll bar over `extent` seconds (see [`zoom_thumb`]): the thumb reflects the
/// visible range, a press beside it centres the thumb under the pointer, its ends zoom (no farther
/// out than the whole extent in view), and the thumb and track are registered for automation.
pub(super) fn zoom_scrollbar(app: &mut FilmcraftApp, ui: &mut egui::Ui, bar: Rect, extent: f64, t: &Tokens) {
    let p = ui.painter();
    p.rect_filled(bar, bar.height() / 2.0, t.separator);
    let v = &mut app.ui.timeline;
    let vis = bar.width() as f64 / v.pps;
    let total = extent.max(vis);
    let (left, w, per_point) = zoom_thumb(bar, extent, v.scroll, v.pps);
    let thumb = Rect::from_min_max(pos2(left, bar.min.y), pos2(left + w, bar.max.y));
    let hover = ui.rect_contains_pointer(thumb);
    p.rect_filled(thumb, thumb.height() / 2.0, if hover { t.scroll_thumb_hover } else { t.scroll_thumb });
    for x in [thumb.min.x + thumb.height() / 2.0, thumb.max.x - thumb.height() / 2.0] {
        p.circle_filled(pos2(x, thumb.center().y), 4.5, t.panel_bg);
        p.circle_stroke(pos2(x, thumb.center().y), 4.5, Stroke::new(1.5, t.icon_active));
    }
    app.auto.add("timeline.zoomBar", thumb, "zoom scroll bar");
    app.auto.add("timeline.zoomBar.track", bar, "zoom scroll bar track");
    let resp = ui.interact(bar, egui::Id::unique("tl-zoombar"), Sense::click_and_drag());
    let range = (total - vis).max(0.0);
    // a press beside the thumb brings the thumb's middle under the pointer (and a drag goes on
    // from there)
    let jump = |v: &mut crate::state::TimelineView, x: f32| {
        if per_point > 0.0 {
            v.target_scroll = ((x - bar.min.x - w / 2.0) as f64 * per_point).clamp(0.0, range);
            v.scroll = v.target_scroll;
        }
    };
    if resp.clicked()
        && let Some(pos) = resp.interact_pointer_pos().filter(|pos| !thumb.contains(*pos))
    {
        jump(&mut app.ui.timeline, pos.x);
    }
    // (a drag is known to be one only after the pointer has moved: what was grabbed is what was
    // under the pointer when the button went down)
    if resp.drag_started_by(egui::PointerButton::Primary)
        && let Some(pos) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos())
    {
        let part = ZoomThumbPart::at(thumb, pos);
        if part == ZoomThumbPart::Beside {
            jump(&mut app.ui.timeline, pos.x);
        }
        let mode = match part {
            ZoomThumbPart::Left => 1,
            ZoomThumbPart::Right => 2,
            ZoomThumbPart::Beside | ZoomThumbPart::Middle => 0,
        };
        app.tl.drag = Some(Drag::ZoomBar { grab: pos.x, start: app.ui.timeline.target_scroll, start_pps: app.ui.timeline.target_pps, mode });
    }
    if matches!(app.tl.drag, Some(Drag::ZoomBar { .. }))
        && crate::framework::escape_pressed(ui.ctx())
        && let Some(Drag::ZoomBar { start, start_pps, .. }) = app.tl.drag.take()
    {
        let v = &mut app.ui.timeline;
        v.target_scroll = start;
        v.scroll = start;
        v.target_pps = start_pps;
        v.pps = start_pps;
    }
    if let Some(Drag::ZoomBar { grab, start, mode, .. }) = app.tl.drag.clone()
        && resp.dragged()
    {
        let v = &mut app.ui.timeline;
        match mode {
            // the thumb's middle: scroll, the thumb staying under the pointer
            0 => {
                if let Some(pos) = resp.interact_pointer_pos() {
                    v.target_scroll = (start + (pos.x - grab) as f64 * per_point).clamp(0.0, range);
                    v.scroll = v.target_scroll;
                }
            }
            // a handle: zoom, the other end of the view staying where it is
            _ => {
                let dx = resp.drag_delta().x as f64 / bar.width().max(1.0) as f64 * total;
                let floor = (f64::from(bar.width()) / extent.max(1e-9)).clamp(1e-6, 24_000.0);
                if mode == 1 {
                    let end = v.scroll + vis;
                    let ns = (v.scroll + dx).clamp(0.0, (end - 0.05).max(0.0));
                    v.pps = (bar.width() as f64 / (end - ns).max(0.05)).clamp(floor, 24_000.0);
                    v.scroll = ns;
                    v.target_scroll = ns;
                } else {
                    let ne = (v.scroll + vis + dx).max(v.scroll + 0.05);
                    v.pps = (bar.width() as f64 / (ne - v.scroll)).clamp(floor, 24_000.0);
                }
                v.target_pps = v.pps;
            }
        }
    }
    if resp.drag_stopped() {
        app.tl.drag = None;
    }
    crate::widgets::zoom_thumb_cursor(ui, &resp, thumb, matches!(app.tl.drag, Some(Drag::ZoomBar { mode: 1 | 2, .. })));
}

/// An up-and-down scroll bar over `bar` for a view that scrolls `max` points: drag the thumb, or
/// press beside it to jump there. `invert`: `value` counts up from the bottom. Nothing is drawn
/// when everything fits.
pub(super) fn vertical_scrollbar(ui: &mut egui::Ui, bar: Rect, value: &mut f32, max: f32, invert: bool, t: &Tokens, id: &str) -> Option<egui::Response> {
    if max <= 0.5 || bar.height() < 20.0 {
        return None;
    }
    let frac_vis = bar.height() / (bar.height() + max);
    let h = (bar.height() * frac_vis).max(18.0);
    let span = (bar.height() - h).max(1.0);
    let resp = ui.interact(bar, egui::Id::unique(("tl-vs", id)), Sense::click_and_drag());
    // a press beside the thumb centres it there; a drag then carries on from that place
    let pos_of = |v: f32| if invert { 1.0 - v / max } else { v / max };
    let thumb_at = |v: f32| Rect::from_min_size(pos2(bar.min.x, bar.min.y + span * pos_of(v)), vec2(bar.width(), h));
    if (resp.drag_started() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
        && !thumb_at(*value).contains(p)
    {
        let frac = ((p.y - bar.min.y - h / 2.0) / span).clamp(0.0, 1.0);
        *value = if invert { (1.0 - frac) * max } else { frac * max };
    } else if resp.dragged() {
        let d = resp.drag_delta().y / span * max;
        *value = (*value + if invert { -d } else { d }).clamp(0.0, max);
    }
    let p = ui.painter();
    let track = bar.shrink2(vec2(2.0, 0.0));
    let thumb = thumb_at(*value).shrink2(vec2(2.0, 0.0));
    p.rect_filled(track, track.width() / 2.0, t.separator);
    let lit = resp.hovered() || resp.dragged();
    p.rect_filled(thumb, thumb.width() / 2.0, if lit { t.scroll_thumb_hover } else { t.vertical_scroll_thumb });
    Some(resp)
}
