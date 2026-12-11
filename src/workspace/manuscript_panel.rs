use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use ely_core::{layout::ScrollArea, primitives::IconName, theme::ActiveTheme};
use gpui::{
    App, Bounds, Context, Div, ParentElement, Pixels, ScrollHandle, SharedString, Stateful, Styled,
    canvas, div, prelude::*, px,
};

use crate::config::corner_radius;

use super::{
    Form, Workspace,
    context_menu::Action,
    documents::DOCUMENT_STATUS_HEIGHT,
    edge_surface::{PanelEdge, SLIDE_DURATION, edge_surface, slide_easing},
    outline_view::DragLabel,
    view::{button, column, icon, icon_button, row},
};
use crate::vault::{Chapter, Vault};

struct ChapterDrag {
    slot: usize,
    book: PathBuf,
    index: usize,
    title: String,
}

const PANEL_WIDTH: f32 = 272.;
const ADD_PANEL_WIDTH: f32 = 224.;
const ADD_PANEL_HEIGHT: f32 = 76.;
const ADD_HOVER_HEIGHT: f32 = 36.;

fn at_manuscript_end(scroll: &ScrollHandle) -> bool {
    scroll.bounds().size.height > px(0.) && scroll.max_offset().y + scroll.offset().y <= px(0.5)
}

pub(super) struct PanelFrame;

impl gpui::Render for PanelFrame {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity_id();
        gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| window.on_next_frame(move |_, cx| cx.notify(entity)),
        )
        .absolute()
        .size_0()
    }
}

impl PanelEdge {
    fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Bottom => "bottom",
        }
    }
}

#[derive(Default)]
pub(super) struct PanelSlide {
    edge: PanelEdge,
    open: bool,
    add_hovered: bool,
    transition: Option<(Instant, f32)>,
    anchor: f32,
}

impl PanelSlide {
    fn position(&self, now: Instant) -> (f32, bool) {
        let target = if self.open { 1. } else { 0. };
        let Some((started, from)) = self.transition else {
            return (target, false);
        };
        let progress = (now.saturating_duration_since(started).as_secs_f32()
            / SLIDE_DURATION.as_secs_f32())
        .min(1.);
        let eased = slide_easing(progress);
        (
            from + (target - from) * eased,
            progress < 1. && from != target,
        )
    }

    fn enter(&mut self, edge: PanelEdge, anchor: f32, cx: &App) -> bool {
        if self.edge != edge {
            *self = Self {
                edge,
                add_hovered: self.add_hovered,
                ..Self::default()
            };
        }
        let hidden = !self.open && !self.position(cx.background_executor().now()).1;
        if hidden {
            self.anchor = anchor;
        }
        self.set(true, cx)
    }

    fn set(&mut self, open: bool, cx: &App) -> bool {
        if self.open == open {
            return false;
        }
        let now = cx.background_executor().now();
        self.transition = (!cx.reduce_motion()).then(|| (now, self.position(now).0));
        self.open = open;
        true
    }
}

impl Workspace {
    pub(super) fn manuscript_panel(
        &self,
        slot: usize,
        book: &Path,
        chapters: &[Chapter],
        vault: &Vault,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        div().absolute().inset_0().children(
            [PanelEdge::Left, PanelEdge::Right]
                .map(|edge| self.manuscript_panel_edge(slot, edge, book, chapters, vault, cx)),
        )
    }

    fn manuscript_panel_edge(
        &self,
        slot: usize,
        side: PanelEdge,
        book: &Path,
        chapters: &[Chapter],
        vault: &Vault,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let slide = &self.panes[slot].manuscript_panel;
        let (position, animating) = slide.position(cx.background_executor().now());
        let visible = slide.edge == side && (slide.open || animating);
        let editable = !vault.is_export(book);
        let outlines = vault.outlines(book).len();
        let viewport = f32::from(self.panes[slot].scroll.bounds().size.height);
        let height = (154. + 38. * outlines as f32 + 39. * chapters.len().max(1) as f32)
            .min(440.)
            .min(viewport.max(1.));
        let top = (slide.anchor - height / 2.).clamp(0., (viewport - height).max(0.));
        let viewport_bounds = self.panes[slot].scroll.bounds();
        let edge_width = px(PANEL_WIDTH).min(viewport_bounds.size.width * 0.9);
        let x = if side == PanelEdge::Left {
            viewport_bounds.left()
        } else {
            viewport_bounds.right() - edge_width
        };
        let open_bounds = gpui::Bounds::new(
            gpui::point(x, viewport_bounds.top() + px(top)),
            gpui::size(edge_width, px(height)),
        );
        let edge = column()
            .id((side.name(), slot))
            .absolute()
            .when_else(
                side == PanelEdge::Left,
                |edge| edge.left_0(),
                |edge| edge.right_0(),
            )
            .when_else(
                visible,
                |edge| edge.top(px(top)).h(px(height)),
                |edge| edge.top_0().bottom_0(),
            )
            .w(px(if visible { PANEL_WIDTH } else { 12. }))
            .max_w(gpui::relative(0.9))
            .overflow_hidden()
            .debug_selector(move || format!("manuscript-panel-edge-{}-{slot}", side.name()));
        self.manuscript_edge_events(edge, slot, side, visible, open_bounds, cx)
            .when(visible && animating, |edge| {
                edge.child(self.panel_frames[slot].clone())
            })
            .when(visible, |edge| {
                edge.child(
                    column()
                        .relative()
                        .overflow_hidden()
                        .when_else(
                            side == PanelEdge::Left,
                            |panel| panel.left(gpui::relative(position - 1.)),
                            |panel| panel.right(gpui::relative(position - 1.)),
                        )
                        .size_full()
                        .px_3()
                        .py_3()
                        .child(edge_surface(side, cx))
                        .debug_selector(move || format!("manuscript-panel-{slot}"))
                        .child(
                            row().gap_2().px_3().h(px(42.)).flex_shrink_0().child(
                                div()
                                    .flex_1()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Chapters"),
                            ),
                        )
                        .child(self.manuscript_actions(slot, book, editable, vault, cx))
                        .child(
                            ScrollArea::new(("manuscript-chapters", slot))
                                .vertical()
                                .flex_1()
                                .min_h_0()
                                .child(
                                    column()
                                        .px_2()
                                        .pb_2()
                                        .gap_1()
                                        .when(chapters.is_empty(), |list| {
                                            list.child(
                                                div()
                                                    .px_2()
                                                    .py_2()
                                                    .text_color(cx.theme().colors.fg_muted)
                                                    .child("No chapters yet"),
                                            )
                                        })
                                        .children(chapters.iter().enumerate().map(
                                            |(index, chapter)| {
                                                self.manuscript_panel_chapter(
                                                    slot,
                                                    book,
                                                    index,
                                                    chapter,
                                                    editable && chapters.len() > 1,
                                                    cx,
                                                )
                                            },
                                        )),
                                ),
                        )
                        .when(editable, |panel| {
                            panel.child(self.manuscript_chapter_actions(slot, false, cx))
                        }),
                )
            })
    }

    fn manuscript_edge_events(
        &self,
        edge: Stateful<Div>,
        slot: usize,
        side: PanelEdge,
        visible: bool,
        open_bounds: Bounds<Pixels>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        edge.on_hover(cx.listener(move |view, hovered: &bool, window, cx| {
            if cx.has_active_drag() {
                return;
            }
            let allowed = side != PanelEdge::Bottom || view.can_open_manuscript_add(slot);
            // Resizing the hitbox can emit a hover exit while the pointer
            // is still inside the panel's open region.
            let inside = *hovered || (visible && open_bounds.contains(&window.mouse_position()));
            let pane = &mut view.panes[slot];
            let hover_changed =
                side == PanelEdge::Bottom && pane.manuscript_panel.add_hovered != inside;
            if side == PanelEdge::Bottom {
                pane.manuscript_panel.add_hovered = inside;
            }
            let changed = if *hovered && allowed {
                let anchor = f32::from(window.mouse_position().y - pane.scroll.bounds().top());
                pane.manuscript_panel.enter(side, anchor, cx)
            } else {
                pane.manuscript_panel.edge == side
                    && !inside
                    && pane.manuscript_panel.set(false, cx)
            };
            if changed || hover_changed {
                cx.notify();
            }
        }))
        .when(visible, |edge| {
            edge.when_else(
                side == PanelEdge::Bottom,
                |edge| edge.block_mouse_except_scroll(),
                |edge| edge.occlude(),
            )
            .on_mouse_up_out(
                gpui::MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    let panel = &mut view.panes[slot].manuscript_panel;
                    if panel.edge == side && panel.set(false, cx) {
                        cx.notify();
                    }
                }),
            )
        })
        .when(visible || side == PanelEdge::Bottom, |edge| {
            edge.on_mouse_exit(cx.listener(move |view, _, _, cx| {
                let panel = &mut view.panes[slot].manuscript_panel;
                let hover_changed =
                    side == PanelEdge::Bottom && std::mem::take(&mut panel.add_hovered);
                let closed = !cx.has_active_drag() && panel.edge == side && panel.set(false, cx);
                if hover_changed || closed {
                    cx.notify();
                }
            }))
        })
    }

    fn can_open_manuscript_add(&self, slot: usize) -> bool {
        !self.manuscript_add_blocked() && at_manuscript_end(&self.panes[slot].scroll)
    }

    fn manuscript_add_blocked(&self) -> bool {
        self.form.is_some() || self.context_menu.is_some() || self.image_preview.is_some()
    }

    pub(super) fn manuscript_add_edge(&self, slot: usize, cx: &Context<Self>) -> Div {
        let pane = &self.panes[slot];
        let slide = &pane.manuscript_panel;
        let side = PanelEdge::Bottom;
        let (position, animating) = slide.position(cx.background_executor().now());
        let open = slide.edge == side && slide.open;
        let visible =
            self.can_open_manuscript_add(slot) && (open || (slide.edge == side && animating));
        let viewport = pane.scroll.bounds();
        let width = px(ADD_PANEL_WIDTH).min(viewport.size.width * 0.9);
        let bottom = viewport.bottom() + px(DOCUMENT_STATUS_HEIGHT);
        let open_bounds = Bounds::new(
            gpui::point(
                viewport.center().x - width / 2.,
                bottom - px(ADD_PANEL_HEIGHT),
            ),
            gpui::size(width, px(ADD_PANEL_HEIGHT)),
        );
        let edge = column()
            .id(("manuscript-add-edge", slot))
            .debug_selector(move || format!("manuscript-add-edge-{slot}"))
            .relative()
            .w(px(ADD_PANEL_WIDTH))
            .max_w(gpui::relative(0.9))
            .h(px(if visible {
                ADD_PANEL_HEIGHT
            } else {
                ADD_HOVER_HEIGHT
            }))
            .overflow_hidden();
        div()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                self.manuscript_edge_events(edge, slot, side, visible, open_bounds, cx)
                    .child(self.watch_manuscript_add(slot, open, cx))
                    .when(visible && animating, |edge| {
                        edge.child(self.panel_frames[slot].clone())
                    })
                    .when(visible, |edge| {
                        edge.child(
                            column()
                                .relative()
                                .bottom(gpui::relative(position - 1.))
                                .size_full()
                                .px_4()
                                .pt_3()
                                .debug_selector(move || format!("manuscript-add-popup-{slot}"))
                                .child(edge_surface(side, cx))
                                .child(self.manuscript_chapter_actions(slot, true, cx)),
                        )
                    }),
            )
    }

    fn watch_manuscript_add(
        &self,
        slot: usize,
        open: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let workspace = cx.weak_entity();
        let scroll = self.panes[slot].scroll.clone();
        let book = self.panes[slot].document().map(Path::to_owned);
        let blocked = self.manuscript_add_blocked();
        let hovered = self.panes[slot].manuscript_panel.add_hovered;
        canvas(
            move |bounds, window, cx| {
                // The scroll offset is current after the writing pane's layout.
                // Recheck it even when the pointer has not moved.
                let allowed = !blocked && at_manuscript_end(&scroll);
                let hover = Bounds::new(
                    gpui::point(bounds.left(), bounds.bottom() - px(ADD_HOVER_HEIGHT)),
                    gpui::size(bounds.size.width, px(ADD_HOVER_HEIGHT)),
                );
                let close = open && !allowed;
                let reveal = !open
                    && allowed
                    && hovered
                    && !cx.has_active_drag()
                    && hover.contains(&window.mouse_position());
                if close || reveal {
                    let workspace = workspace.clone();
                    let book = book.clone();
                    window.on_next_frame(move |window, cx| {
                        let _ = workspace.update(cx, |view, cx| {
                            let pane = &view.panes[slot];
                            if pane.document() != book.as_deref()
                                || pane
                                    .document()
                                    .is_some_and(|path| pane.editors.contains_key(path))
                            {
                                return;
                            }
                            let allowed = view.can_open_manuscript_add(slot);
                            let panel = &mut view.panes[slot].manuscript_panel;
                            let changed = if close {
                                !allowed && panel.edge == PanelEdge::Bottom && panel.set(false, cx)
                            } else {
                                allowed
                                    && panel.add_hovered
                                    && !cx.has_active_drag()
                                    && hover.contains(&window.mouse_position())
                                    && panel.enter(PanelEdge::Bottom, 0., cx)
                            };
                            if changed {
                                cx.notify();
                            }
                        });
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn manuscript_actions(
        &self,
        slot: usize,
        book: &Path,
        editable: bool,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> Div {
        let outlines = vault.outlines(book);
        let (id, title, glyph, form) = if editable {
            (
                "link-book-outline",
                "Link outline",
                IconName::List,
                Form::LinkOutline,
            )
        } else {
            (
                "convert-export",
                "Convert to links",
                IconName::Link,
                Form::ConvertExport,
            )
        };
        let book = book.to_owned();
        column()
            .mx_2()
            .px_1()
            .pb_2()
            .mb_1()
            .flex_shrink_0()
            .child(
                row()
                    .gap_1()
                    .flex_wrap()
                    .child(icon_button(
                        (id, slot),
                        title,
                        glyph,
                        cx,
                        move |view, window, cx| {
                            view.panes[slot].manuscript_panel.set(false, cx);
                            view.show_form(slot, form, window, cx);
                        },
                    ))
                    .when(editable, |bar| {
                        bar.child(icon_button(
                            ("edit-book-links", slot),
                            "Edit chapter and outline links",
                            IconName::PenLine,
                            cx,
                            move |view, window, cx| {
                                view.start_editor(slot, book.clone(), None, window, cx)
                            },
                        ))
                    }),
            )
            .children(outlines.into_iter().map(|outline| {
                self.document_row(slot, &outline, "book-outline", cx)
                    .rounded(corner_radius(cx))
            }))
    }

    fn manuscript_chapter_actions(&self, slot: usize, popup: bool, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let actions = if popup {
            column().items_start()
        } else {
            row()
                .border_t_1()
                .border_color(colors.border)
                .py_2()
                .flex_shrink_0()
                .flex_wrap()
        };
        let surface = if popup { "manuscript" } else { "chapter-panel" };
        actions.children(
            [
                (
                    "new-chapter",
                    "New chapter",
                    IconName::Plus,
                    Form::NewChapter,
                ),
                (
                    "add-file",
                    "Add existing file",
                    IconName::Link,
                    Form::Attach(None),
                ),
            ]
            .map(|(name, label, icon, form)| {
                let id = format!("{surface}-{name}");
                div()
                    .id(SharedString::from(format!("{id}-{slot}")))
                    .debug_selector(move || id)
                    .child(button(
                        (name, slot),
                        label,
                        icon,
                        cx,
                        move |view, window, cx| {
                            view.panes[slot].manuscript_panel.set(false, cx);
                            view.show_form(slot, form, window, cx);
                        },
                    ))
            }),
        )
    }

    fn manuscript_panel_chapter(
        &self,
        slot: usize,
        book: &Path,
        index: usize,
        chapter: &Chapter,
        reorderable: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let selected = chapter
            .path
            .as_ref()
            .is_some_and(|path| self.panes[slot].selected_editor.as_ref() == Some(path));
        let missing = chapter.path.is_none();
        let chapter_path = chapter.path.clone();
        let book = book.to_owned();
        let drop_book = book.clone();
        let context_book = book.clone();
        let context_chapter = chapter_path.clone();
        let drag = ChapterDrag {
            slot,
            book,
            index,
            title: chapter.title.clone(),
        };
        row()
            .id(("manuscript-panel-chapter", index))
            .debug_selector(move || format!("manuscript-panel-chapter-{slot}-{index}"))
            .gap_1()
            .rounded(corner_radius(cx))
            .hover(|style| style.bg(colors.hover))
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |view, event, window, cx| {
                    let mut actions = Vec::new();
                    if let Some(path) = &context_chapter {
                        let open = path.clone();
                        let rename = path.clone();
                        actions.push(Action::new(
                            "Open chapter",
                            IconName::FileText,
                            move |view, window, cx| {
                                view.panes[slot].manuscript_panel.set(false, cx);
                                view.start_editor(slot, open.clone(), None, window, cx);
                            },
                        ));
                        actions.push(Action::new(
                            "Rename title",
                            IconName::PenLine,
                            move |view, window, cx| {
                                if let Some(title) = view
                                    .vault
                                    .as_ref()
                                    .and_then(|vault| vault.entries.get(&rename))
                                    .map(|entry| entry.title.clone())
                                {
                                    view.panes[slot].manuscript_panel.set(false, cx);
                                    view.start_editor(slot, rename.clone(), None, window, cx);
                                    view.show_document_rename(
                                        slot,
                                        rename.clone(),
                                        &title,
                                        window,
                                        cx,
                                    );
                                }
                            },
                        ));
                        actions.extend(view.path_context_actions(path));
                    } else if reorderable {
                        actions.push(Action::new(
                            "Replace missing chapter link",
                            IconName::Link,
                            move |view, window, cx| {
                                view.show_form(slot, Form::RelinkChapter(index), window, cx);
                            },
                        ));
                    }
                    if reorderable {
                        let count = view
                            .vault
                            .as_ref()
                            .map_or(0, |vault| vault.chapters(&context_book).len());
                        for (label, glyph, destination) in [
                            ("Move chapter up", IconName::ArrowUp, index.checked_sub(1)),
                            (
                                "Move chapter down",
                                IconName::ArrowDown,
                                (index + 1 < count).then_some(index + 1),
                            ),
                        ] {
                            if let Some(destination) = destination {
                                actions.push(Action::new(label, glyph, move |view, window, cx| {
                                    view.reorder_chapter(slot, index, destination, window, cx);
                                }));
                            }
                        }
                    }
                    view.show_context_actions(event, window, actions, cx);
                }),
            )
            .when(selected, |row| row.bg(colors.accent.opacity(0.13)))
            .when(reorderable, |row| {
                row.drag_over::<ChapterDrag>(move |style, drag, _, cx| {
                    if drag.slot != slot || drag.book != drop_book || drag.index == index {
                        return style;
                    }
                    let accent = cx.theme().colors.accent;
                    style.bg(accent.opacity(0.24))
                })
                .on_drop(cx.listener(move |view, drag: &ChapterDrag, window, cx| {
                    if drag.slot == slot
                        && drag.index != index
                        && view.panes[slot].document() == Some(drag.book.as_path())
                    {
                        view.reorder_chapter(slot, drag.index, index, window, cx);
                    }
                }))
                .child(
                    div()
                        .id(("manuscript-chapter-grip", index))
                        .debug_selector(move || format!("manuscript-chapter-grip-{slot}-{index}"))
                        .p_1()
                        .cursor(gpui::CursorStyle::OpenHand)
                        .on_drag(drag, |drag, _, _, cx| {
                            cx.new(|_| DragLabel(drag.title.clone()))
                        })
                        .child(icon(IconName::GripVertical, colors.fg_muted)),
                )
            })
            .child(
                row()
                    .id(("jump-to-manuscript-chapter", index))
                    .debug_selector(move || format!("jump-to-manuscript-chapter-{slot}-{index}"))
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .px_2()
                    .py_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .text_color(colors.fg_muted)
                            .child(format!("{}", index + 1)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(if missing { colors.danger } else { colors.fg })
                            .child(chapter.title.clone()),
                    )
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.panes[slot].manuscript_panel.set(false, cx);
                        if let Some(path) = &chapter_path {
                            view.start_editor(slot, path.clone(), None, window, cx);
                        } else {
                            view.show_form(slot, Form::RelinkChapter(index), window, cx);
                        }
                    })),
            )
    }
}
