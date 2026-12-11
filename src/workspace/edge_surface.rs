use ely_core::theme::ActiveTheme;
use gpui::{App, IntoElement, Styled, px};

use crate::config::corner_radius;

pub(super) const SLIDE_DURATION: std::time::Duration = std::time::Duration::from_millis(110);

pub(super) fn slide_progress(start: std::time::Instant, now: std::time::Instant) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() / SLIDE_DURATION.as_secs_f32()).min(1.)
}

pub(super) fn slide_easing(progress: f32) -> f32 {
    progress * progress * (3. - 2. * progress)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum PanelEdge {
    Left,
    #[default]
    Right,
    Bottom,
}

pub(super) fn full_height_edge_surface(side: PanelEdge, cx: &App) -> impl IntoElement + use<> {
    paint_edge(Some(side), cx, true)
}

pub(super) fn edge_surface(side: PanelEdge, cx: &App) -> impl IntoElement + use<> {
    paint_edge(Some(side), cx, false)
}

pub(super) fn top_edge_surface(cx: &App) -> impl IntoElement + use<> {
    paint_edge(None, cx, false)
}

fn paint_edge(side: Option<PanelEdge>, cx: &App, full_height: bool) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let color = theme.colors.bg;
    let radius = corner_radius(cx);
    gpui::canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let (width, height) = if matches!(side, Some(PanelEdge::Left | PanelEdge::Right)) {
                (bounds.size.width, bounds.size.height)
            } else {
                (bounds.size.height, bounds.size.width)
            };
            let radius = radius.to_pixels(window.rem_size());
            let radius = radius.min(height / 4.).min(width / 3.);
            let shoulder = radius;
            let join = radius * 2.;
            let at = |x, y| {
                bounds.origin
                    + match side {
                        Some(PanelEdge::Left) => gpui::point(x, y),
                        Some(PanelEdge::Right) => gpui::point(width - x, y),
                        Some(PanelEdge::Bottom) => gpui::point(y, width - x),
                        None => gpui::point(y, x),
                    }
            };
            let mut path = gpui::PathBuilder::fill();
            path.move_to(at(px(0.), px(0.)));
            if full_height {
                path.line_to(at(width, px(0.)));
                path.curve_to(at(width - radius, radius), at(width - radius, px(0.)));
                path.line_to(at(width - radius, height - radius));
                path.curve_to(at(width, height), at(width - radius, height));
                path.line_to(at(px(0.), height));
            } else {
                path.curve_to(at(join, shoulder), at(px(0.), shoulder));
                path.line_to(at(width - radius, shoulder));
                path.curve_to(at(width, shoulder + radius), at(width, shoulder));
                path.line_to(at(width, height - shoulder - radius));
                path.curve_to(
                    at(width - radius, height - shoulder),
                    at(width, height - shoulder),
                );
                path.line_to(at(join, height - shoulder));
                path.curve_to(at(px(0.), height), at(px(0.), height - shoulder));
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .inset_0()
}
