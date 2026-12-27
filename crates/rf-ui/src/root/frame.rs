//! Linux compositors can leave the frame and resizing to the application.

use gpui::{
    Bounds, ContentMask, Corners, CursorStyle, Div, Edges, Hsla, InteractiveElement, MouseButton,
    ParentElement, Pixels, ResizeEdge, Styled, Tiling, Window, canvas, div, point, px,
};
use crate::tokens::{BORDER, frame::{INSET, RESIZE, shadow}};

fn margins(tiled: Tiling, width: Pixels) -> Edges<Pixels> {
    let side = |fixed| if fixed { px(0.) } else { width };
    Edges { top: side(tiled.top), bottom: side(tiled.bottom), left: side(tiled.left), right: side(tiled.right) }
}

// A line for each free side and a point for each free corner. Expand them
// equally in both directions so the cursor and the click use the same band.
fn handles(bounds: Bounds<Pixels>, tiled: Tiling) -> [Option<(ResizeEdge, Bounds<Pixels>)>; 8] {
    use ResizeEdge::*;
    let tl = bounds.origin;
    let tr = point(bounds.right(), bounds.top());
    let bl = point(bounds.left(), bounds.bottom());
    let br = point(bounds.right(), bounds.bottom());
    let band = |edge, start, end| (edge, Bounds::from_corners(start, end).dilate(RESIZE));
    [
        (!tiled.top).then(|| band(Top, tl, tr)),
        (!tiled.bottom).then(|| band(Bottom, bl, br)),
        (!tiled.left).then(|| band(Left, tl, bl)),
        (!tiled.right).then(|| band(Right, tr, br)),
        (!tiled.top && !tiled.left).then(|| band(TopLeft, tl, tl)),
        (!tiled.top && !tiled.right).then(|| band(TopRight, tr, tr)),
        (!tiled.bottom && !tiled.left).then(|| band(BottomLeft, bl, bl)),
        (!tiled.bottom && !tiled.right).then(|| band(BottomRight, br, br)),
    ]
}

fn cursor(edge: ResizeEdge) -> CursorStyle {
    use ResizeEdge::*;
    match edge {
        Left | Right => CursorStyle::ResizeLeftRight,
        Top | Bottom => CursorStyle::ResizeUpDown,
        TopLeft | BottomRight => CursorStyle::ResizeUpLeftDownRight,
        TopRight | BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

// Clip the shadow to the four strips outside the window. A shadow behind
// the whole surface would darken translucent content.
fn strips(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> [Bounds<Pixels>; 4] {
    let rect = |x, y, right, bottom| Bounds::from_corners(point(x, y), point(right, bottom));
    [
        rect(outer.left(), outer.top(), outer.right(), inner.top()),
        rect(outer.left(), inner.bottom(), outer.right(), outer.bottom()),
        rect(outer.left(), inner.top(), inner.left(), inner.bottom()),
        rect(inner.right(), inner.top(), outer.right(), inner.bottom()),
    ]
}

const WORKSPACE_OUTLINE: Pixels = px(3.);
const WORKSPACE_RADIUS: Pixels = px(20.);

fn workspace_corners(tiled: Tiling) -> Corners<Pixels> {
    let radius = |fixed| if fixed { px(0.) } else { WORKSPACE_RADIUS };
    Corners {
        top_left: radius(tiled.top || tiled.left),
        top_right: radius(tiled.top || tiled.right),
        bottom_right: radius(tiled.bottom || tiled.right),
        bottom_left: radius(tiled.bottom || tiled.left),
    }
}

pub(super) fn workspace_edges(tiled: Tiling) -> Edges<Pixels> {
    margins(tiled, INSET + WORKSPACE_OUTLINE)
}

pub(super) fn client(surface: Div, tiled: Tiling, border: Hsla, workspace: bool, window: &mut Window) -> Div {
    // The compositor needs the normal inset even while maximized to restore
    // the right outer size. Only the visible margins disappear when tiled.
    if window.client_inset() != Some(INSET) { window.set_client_inset(INSET); }
    let corners = if workspace { workspace_corners(tiled) } else { Corners::default() };
    #[cfg(target_os = "linux")]
    if workspace {
        // Clear the clip before the early return on maximize.
        window.set_client_corner_radii(corners);
    }
    let gap = margins(tiled, INSET);
    let line = margins(tiled, if workspace { WORKSPACE_OUTLINE } else { BORDER });
    let border = if workspace {
        gpui::rgb(if window.is_window_active() { 0x8A6BD3 } else { 0x9095A9 }).into()
    } else { border };
    let surface = surface.absolute().top(gap.top).bottom(gap.bottom).left(gap.left).right(gap.right)
        .border_t(line.top).border_b(line.bottom).border_l(line.left).border_r(line.right)
        .border_color(if workspace { gpui::transparent_black() } else { border }).overflow_hidden();
    let root = div().size_full().child(surface);
    if tiled == Tiling::tiled() { return root; }

    let resize = window.is_resizable();
    let frame = Bounds::from_corners(point(gap.left, gap.top),
        point(window.viewport_size().width - gap.right, window.viewport_size().height - gap.bottom));
    let decoration = canvas(move |_, window, _| {
        resize.then(|| handles(frame, tiled).map(|zone| zone.map(|(edge, rect)| {
            (cursor(edge), window.insert_hitbox(rect, Default::default()))
        })))
    }, move |outer, hits, window, _| {
        let mut layers = shadow(window.is_window_active());
        if !tiled.is_tiled() {
            if workspace && window.is_window_active() {
                let mut violet: Hsla = gpui::rgb(0x632C94).into();
                violet.a = 0.22;
                layers[0] = gpui::BoxShadow::new(px(0.), px(3.), violet).blur_radius(px(13.)).spread_radius(px(-1.));
            }
            for bounds in strips(outer, frame) {
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    window.paint_drop_shadows(frame, corners, &layers);
                });
            }
        }
        // The tab strip, hovered close button and status bar are rectangular.
        // Paint the stroke last so their fills cannot cover its inner curve.
        if workspace {
            window.paint_quad(gpui::outline(frame, border, Default::default())
                .corner_radii(corners).border_widths(line));
            if corners != Corners::default() {
                window.paint_client_corners(frame, corners, if tiled.is_tiled() { &[] } else { &layers });
            }
        }
        if let Some(hits) = hits {
            for (style, hit) in hits.into_iter().flatten() {
                window.set_cursor_style(style, &hit);
            }
        }
    }).absolute().inset_0();
    let root = root.child(decoration);
    if !resize { return root; }
    root.on_mouse_down(MouseButton::Left, move |event, window, cx| {
        // Corners take precedence over both of their sides.
        if let Some((edge, _)) = handles(frame, tiled).into_iter().rev().flatten().find(|(_, r)| r.contains(&event.position)) {
            cx.stop_active_drag(window);
            cx.stop_propagation();
            window.start_window_resize(edge);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    #[test]
    fn tiled_sides_lose_their_gap_border_and_corner_handles() {
        let tiled = Tiling { left: true, ..Default::default() };
        for width in [INSET, BORDER] {
            assert_eq!(margins(tiled, width), Edges { left: px(0.), ..Edges::all(width) });
        }
        let rect = Bounds::new(point(px(0.), INSET), size(px(300.), px(200.)));
        let hit = |x, y| handles(rect, tiled).into_iter().rev().flatten()
            .find(|(_, r)| r.contains(&point(px(x), px(y)))).map(|(edge, _)| edge);
        assert_eq!(hit(0., 40.), None);
        assert_eq!(hit(0., 20.), Some(ResizeEdge::Top));
        assert_eq!(hit(302., 18.), Some(ResizeEdge::TopRight));
        assert_eq!(hit(298., 100.), Some(ResizeEdge::Right));
        assert_eq!(hit(300., 10.), None);
        assert!(handles(rect, Tiling::tiled()).into_iter().all(|zone| zone.is_none()));
    }

    #[test]
    fn only_corners_between_two_free_edges_are_round() {
        for mask in 0..16 {
            let tiled = Tiling {
                left: mask & 1 != 0, top: mask & 2 != 0,
                right: mask & 4 != 0, bottom: mask & 8 != 0,
            };
            let corners = workspace_corners(tiled);
            for (sides, radius) in [(3, corners.top_left), (6, corners.top_right),
                                    (12, corners.bottom_right), (9, corners.bottom_left)] {
                assert_eq!(radius, if mask & sides == 0 { px(20.) } else { px(0.) });
            }
        }
    }

    #[test]
    fn shadow_covers_only_the_margin_once() {
        let outer = Bounds::new(point(px(0.), px(0.)), size(px(300.), px(200.)));
        let inner = outer.inset(INSET);
        let area = |b: Bounds<Pixels>| f32::from(b.size.width) * f32::from(b.size.height);
        let bands = strips(outer, inner);
        for (i, band) in bands.iter().enumerate() {
            assert!(!band.intersects(&inner));
            assert!(bands[..i].iter().all(|other| !band.intersects(other)));
        }
        assert_eq!(bands.into_iter().map(area).sum::<f32>(), area(outer) - area(inner));
    }
}
