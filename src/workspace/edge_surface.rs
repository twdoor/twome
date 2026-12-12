use std::time::{Duration, Instant};

use ely_core::theme::ActiveTheme;
use gpui::{
    AnyElement, App, Bounds, BoxShadow, ContentMask, Div, Element, ElementId, GlobalElementId,
    HitboxBehavior, InspectorElementId, IntoElement, LayoutId, MouseDownEvent, Pixels, Point, Rems,
    Styled, Window, anchored, div, fill, linear_color_stop, linear_gradient, point, prelude::*, px,
    size,
};

use crate::config::corner_radius;

const DURATION: Duration = Duration::from_millis(110);

pub(super) fn progress(start: Instant, now: Instant) -> f32 {
    (now.saturating_duration_since(start).as_secs_f32() / DURATION.as_secs_f32()).min(1.)
}

pub(super) fn ease(progress: f32) -> f32 {
    progress * progress * (3. - 2. * progress)
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum PanelOrigin {
    Left,
    #[default]
    Right,
    Bottom,
    Top,
    Center,
}

impl PanelOrigin {
    // Animate the outline, leaving the measured text and the control positions alone.
    fn reveal(self, bounds: Bounds<Pixels>, amount: f32) -> Bounds<Pixels> {
        let w = bounds.size.width;
        let h = bounds.size.height;
        let remaining = 1. - amount;
        let dx = w * remaining;
        let dy = h * remaining;
        let offset = match self {
            Self::Left => point(px(0.), dy / 2.),
            Self::Right => point(dx, dy / 2.),
            Self::Top => point(dx / 2., px(0.)),
            Self::Bottom => point(dx / 2., dy),
            Self::Center => point(dx / 2., dy / 2.),
        };
        Bounds::new(bounds.origin + offset, size(w - dx, h - dy))
    }
}

pub(super) fn page_radius(cx: &App) -> Rems {
    corner_radius(cx) * 2.
}

pub(super) fn side_panel(cx: &App) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .min_h_0()
        .py(page_radius(cx))
        .occlude()
}

/// A cutout owns its background and reveals its contents without resizing the child.
/// An existing hover or toolbar transition can also drive it in reverse.
pub(super) struct Cutout {
    origin: PanelOrigin,
    id: Option<ElementId>,
    amount: f32,
    closing: bool,
    shared_gutter: bool,
    content: AnyElement,
}

impl Cutout {
    pub fn new(id: impl Into<ElementId>, origin: PanelOrigin, content: impl IntoElement) -> Self {
        Self {
            id: Some(id.into()),
            ..Self::tracked(origin, 1., false, content)
        }
    }

    pub fn in_pane(mut self, slot: usize, split: bool) -> Self {
        self.shared_gutter = split
            && matches!(
                (slot, self.origin),
                (0, PanelOrigin::Right) | (1, PanelOrigin::Left)
            );
        self
    }

    pub fn floating(id: impl Into<ElementId>, content: impl IntoElement) -> Self {
        Self::new(id, PanelOrigin::Center, content)
    }

    pub fn popup(
        id: &'static str,
        position: Point<Pixels>,
        content: impl IntoElement,
        dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_any_mouse_down(dismiss),
            )
            .child(
                anchored()
                    .position(position)
                    .snap_to_window_with_margin(px(8.))
                    .child(Self::floating(id, content)),
            )
            .into_any_element()
    }

    pub fn tracked(
        origin: PanelOrigin,
        amount: f32,
        closing: bool,
        content: impl IntoElement,
    ) -> Self {
        Self {
            origin,
            id: None,
            amount,
            closing,
            shared_gutter: false,
            content: content.into_any_element(),
        }
    }
}

impl IntoElement for Cutout {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Cutout {
    type RequestLayoutState = ();
    type PrepaintState = Bounds<Pixels>;

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.content.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Bounds<Pixels> {
        if let Some(id) = id
            && !cx.reduce_motion()
        {
            let now = cx.background_executor().now();
            let start = window.with_element_state(id, |start: Option<Instant>, _| {
                let start = start.unwrap_or(now);
                (start, start)
            });
            self.amount = ease(progress(start, now));
        }
        let visible = self.origin.reveal(bounds, self.amount);
        self.content.prepaint(window, cx);
        if self.closing {
            window.insert_hitbox(bounds, HitboxBehavior::BlockMouse);
        }
        visible
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        visible: &mut Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        // Tracked panels schedule frames on the view that owns the transition.
        if self.amount < 1. && self.id.is_some() {
            window.request_animation_frame();
        }
        let radius = page_radius(cx).to_pixels(window.rem_size());
        let mask = if self.amount < 1. {
            let inset = (radius * (1. - self.amount))
                .min(visible.size.width / 2.)
                .min(visible.size.height / 2.);
            Some(ContentMask {
                bounds: visible.dilate(-inset),
            })
        } else {
            None
        };
        if visible.size.width > px(0.) && visible.size.height > px(0.) {
            paint_cutout(
                self.origin,
                *visible,
                radius,
                self.shared_gutter,
                window,
                cx,
            );
        }
        window.with_content_mask(mask, |window| self.content.paint(window, cx));
    }
}

// A page casts the same shadow onto the desk and into the holes in the sheet.
pub(super) fn paper_shadows(cx: &App) -> [BoxShadow; 2] {
    let strength = if cx.theme().is_dark() { 1. } else { 0.46 };
    [
        BoxShadow::new(px(0.), px(2.), gpui::black().opacity(0.40 * strength)).blur_radius(px(5.5)),
        BoxShadow::new(px(0.), px(0.75), gpui::black().opacity(0.24 * strength))
            .blur_radius(px(2.)),
    ]
}

fn shade(bounds: Bounds<Pixels>, radius: Pixels, window: &mut Window, cx: &App) {
    window.paint_inset_shadows(
        bounds,
        radius.into(),
        &paper_shadows(cx).map(BoxShadow::inset),
    );
}

fn paint_cutout(
    origin: PanelOrigin,
    bounds: Bounds<Pixels>,
    radius: Pixels,
    shared_gutter: bool,
    window: &mut Window,
    cx: &App,
) {
    let color = cx.theme().colors.bg;
    if origin == PanelOrigin::Center {
        let radius = (radius * 1.35)
            .min(bounds.size.height / 2.)
            .min(bounds.size.width / 2.);
        window.paint_quad(fill(bounds, color).corner_radii(radius));
        shade(bounds, radius, window, cx);
        return;
    }
    let (width, height) = if matches!(origin, PanelOrigin::Left | PanelOrigin::Right) {
        (bounds.size.width, bounds.size.height)
    } else {
        (bounds.size.height, bounds.size.width)
    };
    let r = radius.min(height / 4.).min(width / 3.);
    let at = |x, y| {
        bounds.origin
            + match origin {
                PanelOrigin::Left => point(x, y),
                PanelOrigin::Right => point(width - x, y),
                PanelOrigin::Bottom => point(y, width - x),
                PanelOrigin::Top => point(y, x),
                PanelOrigin::Center => unreachable!(),
            }
    };
    let rect = |x1, y1, x2, y2| {
        let a = at(x1, y1);
        let b = at(x2, y2);
        Bounds::from_corners(
            point(a.x.min(b.x), a.y.min(b.y)),
            point(a.x.max(b.x), a.y.max(b.y)),
        )
    };

    // Work in local coordinates: x runs into the page, y along its edge.
    // Meet on a straight stretch, away from either set of rounded corners.
    let seam = (r * 2.).max(px(8.)).min(width - r);
    let overscan = r * 2. + px(18.);
    let gutter = px(10.);
    let opening = rect(-gutter, px(0.), seam, height);
    window.with_content_mask(Some(ContentMask { bounds: opening }), |window| {
        // Replace the straight outer shadow here with the two exposed paper
        // corners. Their shadows turn with them into the opening.
        if shared_gutter {
            // The neighboring sheet still casts a shadow in this gap. Clear
            // our half of the gutter before painting the two new corners.
            let angle = if origin == PanelOrigin::Right {
                270.
            } else {
                90.
            };
            let background = linear_gradient(
                angle,
                linear_color_stop(color.alpha(0.), 0.),
                linear_color_stop(color, px(8.) / (gutter + seam)),
            );
            window.paint_quad(fill(opening, background));
        } else {
            window.paint_quad(fill(opening, color));
        }
        let shadows = paper_shadows(cx);
        for paper in [
            rect(px(0.), -overscan, seam + overscan, r),
            rect(px(0.), height - r, seam + overscan, height + overscan),
        ] {
            window.paint_drop_shadows(paper, r.into(), &shadows);
            window.paint_quad(fill(paper, cx.theme().colors.sunken).corner_radii(r));
        }
    });
    let inside = rect(seam, r, width, height - r);
    window.with_content_mask(Some(ContentMask { bounds: inside }), |window| {
        let hole = rect(-overscan, r, width, height - r);
        window.paint_quad(fill(hole, color).corner_radii(r));
        shade(hole, r, window, cx);
    });
}
