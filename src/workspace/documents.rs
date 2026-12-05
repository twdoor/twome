use std::{cell::Cell, collections::BTreeSet, ops::Range, path::Path, rc::Rc, sync::Arc};

use ely_core::{
    buttons::IconButton,
    forms::TextInput,
    layout::ScrollArea,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, TextSize},
};
use ely_documents::{MarkdownBlock, MarkdownRenderer};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Render, ScrollHandle, SharedString, Styled, Window, canvas, div, point, prelude::*, px,
};

use crate::config::corner_radius;

use super::{
    Form, HoverTarget, LinkHover, Workspace, external_link,
    editor::Editor,
    references,
    view::{button, column, icon_button, row, small_label},
};
use crate::vault::{Chapter, Kind, Vault, file_title, text_title_end, word_count};

pub(super) const READING_TEXT_SIZE: TextSize = TextSize::Lg;
// MarkdownRenderer uses this leading for its body.
pub(super) const READING_LINE_SPACING: f32 = 1.6;

pub(super) enum ReadingMode {
    Plain,
    Chapter {
        start: usize,
    },
    Wiki,
    Editing {
        start: usize,
        chapter: bool,
        cursor: usize,
        visual: Rc<super::visual_text::VisualText>,
        selection: Range<usize>,
    },
}

#[derive(Clone, Copy)]
pub(super) enum CaretReveal {
    KeepVisible,
    Center,
}

pub(super) fn reveal_caret(
    input: &TextInput,
    scroll: &ScrollHandle,
    padding: &Rc<Cell<(Pixels, Pixels)>>,
    mode: CaretReveal,
    window: &mut Window,
) -> bool {
    if !input.focus().is_focused(window) {
        return false;
    }
    let Some(caret) = input.caret_bounds() else {
        return false;
    };
    reveal_visual_caret(caret, scroll, padding, mode, window)
}

fn reveal_visual_caret(
    caret: Bounds<Pixels>,
    scroll: &ScrollHandle,
    padding: &Rc<Cell<(Pixels, Pixels)>>,
    mode: CaretReveal,
    window: &mut Window,
) -> bool {
    let viewport = scroll.bounds();
    let offset = scroll.offset();
    let (mut top, mut bottom) = padding.get();
    let target = match mode {
        CaretReveal::Center => {
            let target = offset.y + viewport.center().y - caret.center().y;
            if target > px(0.) {
                top += target;
            } else if target < -scroll.max_offset().y {
                // Add only the room needed to center the caret near the end of the document.
                let content_height = scroll
                    .bounds_for_item(0)
                    .map_or(viewport.size.height, |content| content.size.height);
                bottom += (viewport.size.height - content_height - target)
                    .max(px(0.))
                    .ceil();
            }
            target
        }
        CaretReveal::KeepVisible => {
            let upper = viewport.top() + px(24.);
            let lower = viewport.bottom() - px(28.);
            offset.y
                + if caret.top() < upper {
                    upper - caret.top()
                } else if caret.bottom() > lower {
                    lower - caret.bottom()
                } else {
                    px(0.)
                }
        }
    };
    let target = target.min(px(0.));
    if target != offset.y || (top, bottom) != padding.get() {
        let scroll = scroll.clone();
        let padding = padding.clone();
        window.on_next_frame(move |window, _| {
            padding.set((top, bottom));
            scroll.set_offset(point(offset.x, target));
            window.refresh();
        });
    }
    true
}

fn visible_text_range(
    input: &TextInput,
    field: Bounds<Pixels>,
    viewport: Bounds<Pixels>,
) -> Range<usize> {
    let at = |y| input.offset_for_point(point(field.left(), y));
    let start = at(viewport.top().max(field.top()));
    let end = at(viewport.bottom().min(field.bottom()));
    let text = input.text();
    let end = text[end..]
        .find('\n')
        .map_or(text.len(), |length| end + length);
    start..end
}

// Ely sizes Markdown in rems. Scope the rem size to the rendered Markdown so that
// its body matches the writing preference and its headings and code scale with it.
struct ScaledMarkdown {
    child: AnyElement,
    rem: Pixels,
}

impl IntoElement for ScaledMarkdown {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for ScaledMarkdown {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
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
        let layout = window.with_rem_size(Some(self.rem), |window| {
            self.child.request_layout(window, cx)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.paint(window, cx));
    }
}

// Keep the full chapter height for scrolling, but only prepare text and input
// geometry near the viewport. The selected editor can reveal an offscreen caret.
struct VisibleChapter {
    child: AnyElement,
    selected: bool,
}

impl IntoElement for VisibleChapter {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for VisibleChapter {
    type RequestLayoutState = ();
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        None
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
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let visible = bounds.intersects(&window.content_mask().bounds);
        if visible || self.selected {
            self.child.prepaint(window, cx);
        }
        visible
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        visible: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        // A selected field still registers its input handlers when clipped.
        if *visible || self.selected {
            self.child.paint(window, cx);
        }
    }
}

pub(super) struct ManuscriptSurface {
    workspace: gpui::WeakEntity<Workspace>,
    slot: usize,
    _updates: gpui::Subscription,
    #[cfg(test)]
    pub(super) renders: usize,
}

impl ManuscriptSurface {
    pub(super) fn new(
        workspace: &gpui::Entity<Workspace>,
        slot: usize,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            workspace: workspace.downgrade(),
            slot,
            _updates: cx.observe(workspace, |_, _, cx| cx.notify()),
            #[cfg(test)]
            renders: 0,
        }
    }
}

impl Render for ManuscriptSurface {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.renders += 1;
        }
        self.workspace
            .update(cx, |view, cx| {
                let vault = view.vault.as_ref().unwrap();
                let book = view.panes[self.slot].document().unwrap();
                let chapters = vault.chapters(book);
                view.writing_surface(
                    self.slot,
                    book,
                    vault,
                    view.manuscript(self.slot, chapters, vault, window, cx),
                    cx,
                )
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl Workspace {
    pub(super) fn document_controls(
        &self,
        slot: usize,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let pane = &self.panes[slot];
        let path = pane.document().unwrap();
        let kind = vault.entries[path].kind;
        let mut buttons = vec![
            IconButton::new(("links", slot), IconName::Link)
                .size(ControlSize::Sm)
                .tooltip(if pane.links {
                    "Hide connections"
                } else {
                    "Show connections"
                })
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.panes[slot].links = !view.panes[slot].links;
                    cx.notify();
                }))
                .into_any_element(),
        ];
        let manuscript_source =
            kind == Kind::Manuscript && pane.editor().is_some_and(|editor| editor.path == path);
        let outline_source = kind == Kind::Outline && pane.editor().is_some();
        let text_source = kind == Kind::Text && pane.editors.contains_key(path);
        let (icon, tooltip) = if text_source {
            (IconName::BookOpen, "Preview Markdown")
        } else if kind == Kind::Text {
            (IconName::PenLine, "Edit Markdown")
        } else if manuscript_source {
            (IconName::BookOpen, "Return to manuscript")
        } else if outline_source {
            (IconName::List, "Return to outline")
        } else if kind == Kind::Outline {
            (IconName::PenLine, "Edit outline Markdown")
        } else {
            return buttons;
        };
        let path = path.to_owned();
        buttons.push(
            IconButton::new(("document-mode", slot), icon)
                .size(ControlSize::Sm)
                .tooltip(tooltip)
                .on_click(cx.listener(move |view, _, window, cx| {
                    if manuscript_source || outline_source || text_source {
                        if view.save_pane(slot, cx) {
                            view.panes[slot].close_editor();
                            if !text_source {
                                view.begin_writing(slot, window, cx);
                            }
                            view.focus_pane(slot, window, cx);
                        }
                    } else if matches!(kind, Kind::Outline | Kind::Text) {
                        view.start_editor(slot, path.clone(), None, window, cx);
                    }
                }))
                .into_any_element(),
        );
        buttons
    }

    pub(super) fn document(
        &self,
        slot: usize,
        path: &Path,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> AnyElement {
        let entry = &vault.entries[path];
        let pane = &self.panes[slot];
        let colors = &cx.theme().colors;
        let editor = pane.editor().or_else(|| self.other_editor(slot, path));
        let chapter = pane.editor().filter(|editor| editor.path != path);
        let raw = pane.editors.contains_key(path);
        let chapters = (entry.kind == Kind::Manuscript && !raw).then(|| vault.chapters(path));
        let manuscript_panel = chapters
            .as_ref()
            .map(|chapters| self.manuscript_panel(slot, path, chapters, vault, cx));
        let chapter_title = chapter.map(|editor| {
            chapters
                .as_ref()
                .and_then(|chapters| {
                    chapters
                        .iter()
                        .find(|chapter| chapter.path.as_ref() == Some(&editor.path))
                })
                .map_or_else(
                    || vault.entries[&editor.path].title.clone(),
                    |chapter| chapter.title.clone(),
                )
        });
        let text = editor.map_or(entry.text.as_str(), |editor| editor.input.read(cx).text());
        let words = (entry.kind != Kind::Manuscript || editor.is_some()).then(|| word_count(text));
        let body = match (entry.kind, raw) {
            (Kind::Manuscript, false) => {
                let mut bounds = div().size_full();
                self.manuscript_surfaces[slot]
                    .clone()
                    .cached(bounds.style().clone())
                    .into_any_element()
            }
            (Kind::Outline, false) => self
                .structured_outline(slot, path, vault, cx)
                .into_any_element(),
            (Kind::Text | Kind::Wiki, true) => {
                let editor = &pane.editors[path];
                let start = if entry.kind == Kind::Text {
                    text.len() - body_without_title(text, &[&entry.title, &file_title(path)]).len()
                } else {
                    0
                };
                self.live_editor(slot, editor, start, false, cx)
            }
            (_, true) => self.editor_view(slot, &pane.editors[path], cx),
            _ => {
                let wiki_text = (entry.kind == Kind::Wiki && editor.is_none())
                    .then(|| vault.editor_text(path, text));
                let text = wiki_text.as_deref().unwrap_or(text);
                let (body, mode) = if entry.kind == Kind::Wiki {
                    (text, ReadingMode::Wiki)
                } else {
                    (
                        body_without_title(text, &[&entry.title, &file_title(path)]),
                        ReadingMode::Plain,
                    )
                };
                let body = self.reading_view(slot, path, body, mode, cx);
                self.click_to_edit(slot, path, body, cx)
            }
        };

        column()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .children(pane.links.then(|| self.connections(slot, path, vault, cx)))
            .child(
                column()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(if entry.kind == Kind::Manuscript && !raw {
                        div().absolute().inset_0().child(body).into_any_element()
                    } else {
                        self.writing_surface(slot, path, vault, body, cx)
                    })
                    .children(manuscript_panel),
            )
            .child(
                row()
                    .px_4()
                    .h(px(28.))
                    .flex_shrink_0()
                    .gap_2()
                    .text_size(px(11.))
                    .text_color(colors.fg_muted)
                    .when(self.dirty(slot, cx), |bar| bar.child("Saving…"))
                    .children(chapter_title.map(|title| div().min_w_0().truncate().child(title)))
                    .child(div().flex_1())
                    .children(words.map(|words| {
                        format!("{words} {}", if words == 1 { "word" } else { "words" })
                    })),
            )
            .into_any_element()
    }

    fn writing_surface(
        &self,
        slot: usize,
        path: &Path,
        vault: &Vault,
        body: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let pane = &self.panes[slot];
        let (top, bottom) = pane.writing_padding.get();
        let wiki = vault.entries[path].kind == Kind::Wiki;
        column()
            .size_full()
            .min_h_0()
            .child(
                ScrollArea::new(("writing", slot))
                    .vertical()
                    .track_scroll(&pane.scroll)
                    .flex_1()
                    .min_h_0()
                    .child(
                        column()
                            .max_w(px(self.appearance.layout.writing_width))
                            .w_full()
                            .mx_auto()
                            .px_6()
                            .pt(px(22.) + top)
                            .pb(px(76.) + bottom)
                            .gap_5()
                            .when(wiki, |body| {
                                body.child(self.wiki_metadata(slot, path, vault, cx))
                            })
                            .child(body)
                            .when(wiki && !pane.links, |body| {
                                body.child(self.wiki_relations(slot, path, vault, cx))
                            }),
                    ),
            )
            .child(pane.smooth_scroll.capture_wheel(&pane.scroll))
            .relative()
            .into_any_element()
    }

    fn manuscript(
        &self,
        slot: usize,
        chapters: Vec<Chapter>,
        vault: &Vault,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let colors = &cx.theme().colors;
        let pane = &self.panes[slot];
        let mut shown = BTreeSet::new();
        column()
            .gap_6()
            .when(chapters.is_empty(), |body| {
                body.child(
                    div().text_color(colors.fg_muted).child(
                        "Create a chapter or attach an existing text to start this manuscript.",
                    ),
                )
            })
            .children(chapters.into_iter().enumerate().map(|(index, chapter)| {
                let Some(path) = chapter.path else {
                    return div()
                        .text_color(colors.danger)
                        .child(format!("Missing chapter: {}", chapter.title))
                        .into_any_element();
                };
                let first = shown.insert(path.clone());
                let editor = pane.editors.get(&path);
                let shared = self.other_editor(slot, &path);
                let text = editor
                    .or(shared)
                    .map_or(vault.entries[&path].text.as_str(), |editor| {
                        editor.input.read(cx).text()
                    });
                let body = body_without_title(text, &[&chapter.title, &file_title(&path)]);
                let start = text.len() - body.len();
                let child = column()
                    .id(("chapter", index))
                    .gap_3()
                    .pt_3()
                    .child(self.editable_document_title(slot, &path, &chapter.title, false, cx))
                    .child(
                        if let Some(editor) = editor.filter(|editor| {
                            first && editor.input.read(cx).focus().is_focused(window)
                        }) {
                            self.live_editor(slot, editor, start, true, cx)
                        } else {
                            let body = self.reading_view(
                                slot,
                                &path,
                                body,
                                ReadingMode::Chapter { start },
                                cx,
                            );
                            self.click_to_edit(slot, &path, body, cx)
                        },
                    )
                    .into_any_element();
                VisibleChapter {
                    child,
                    selected: first && pane.selected_editor.as_ref() == Some(&path),
                }
                .into_any_element()
            }))
    }

    fn click_to_edit(
        &self,
        slot: usize,
        path: &Path,
        body: AnyElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let path = path.to_owned();
        div()
            .id(SharedString::from(format!(
                "{slot}/edit/{}",
                path.display()
            )))
            .debug_selector(|| "click-to-edit".to_owned())
            .cursor_text()
            .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                if !event.modifiers().modified() {
                    view.start_editor(slot, path.clone(), None, window, cx);
                }
            }))
            .child(body)
            .into_any_element()
    }

    pub(super) fn editable_document_title(
        &self,
        slot: usize,
        path: &Path,
        title: &str,
        centered_header: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let target = path.to_owned();
        let title = title.to_owned();
        let editing = self.form == Some((slot, Form::RenameDocument))
            && self.pending_document.as_deref() == Some(path);
        div()
            .id(("document-title", slot))
            .debug_selector(|| "document-title".to_owned())
            .min_w_0()
            .when(!centered_header, |heading| {
                let writing = &self.appearance.typography;
                heading
                    .text_size(px(writing.writing_size * 1.25))
                    .line_height(gpui::relative(1.25))
            })
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .when_else(
                editing,
                |heading| {
                    let heading = if centered_header {
                        // Size the centered heading to the draft, with room for its caret.
                        let draft = self.form_input.read(cx).text().to_owned();
                        heading
                            .relative()
                            .max_w_full()
                            .child(
                                div()
                                    .truncate()
                                    .pr(px(2.))
                                    .opacity(0.)
                                    .child(if draft.is_empty() { " ".into() } else { draft }),
                            )
                            .child(div().absolute().inset_0().child(self.form_input.clone()))
                    } else {
                        heading
                            .w(px(360.))
                            .max_w_full()
                            .child(self.form_input.clone())
                    };
                    heading.on_mouse_down_out(cx.listener(|view, _, window, cx| {
                        if matches!(view.form, Some((_, Form::RenameDocument))) {
                            view.close_form(window, cx);
                        }
                    }))
                },
                |heading| {
                    heading
                        .truncate()
                        .cursor_text()
                        .child(title.clone())
                        .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                            if event.click_count() == 2 {
                                view.show_document_rename(slot, target.clone(), &title, window, cx);
                            }
                        }))
                },
            )
    }

    fn wiki_relations(&self, slot: usize, path: &Path, vault: &Vault, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        column()
            .gap_2()
            .pt_4()
            .border_t_1()
            .border_color(colors.border)
            .children(
                ["Linked from", "Mentions", "Links to"]
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| {
                        let paths = vault.relations(path, index);
                        let open = self.panes[slot].relation_open[index];
                        column()
                            .rounded(corner_radius(cx))
                            .bg(colors.surface)
                            .child(button(
                                ("wiki-relation", index),
                                format!("{label} · {}", paths.len()),
                                if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                },
                                cx,
                                move |view, _, cx| {
                                    view.panes[slot].relation_open[index] = !open;
                                    cx.notify();
                                },
                            ))
                            .when(open, |body| {
                                body.when(paths.is_empty(), |body| {
                                    body.child(
                                        div()
                                            .px_3()
                                            .pb_2()
                                            .text_color(colors.fg_muted)
                                            .child("No results."),
                                    )
                                })
                                .children(
                                    paths
                                        .iter()
                                        .map(|target| self.document_row(slot, target, label, cx)),
                                )
                            })
                    }),
            )
    }

    fn connections(
        &self,
        slot: usize,
        path: &Path,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        column()
            .id(("connections", slot))
            .max_h(px(210.))
            .overflow_y_scroll()
            .px_5()
            .py_2()
            .bg(colors.surface)
            .border_b_1()
            .border_color(colors.border)
            .child(
                row()
                    .gap_3()
                    .child(small_label("Connections", colors.fg_muted))
                    .when(self.panes[slot].writing_input().is_some(), |bar| {
                        bar.child(icon_button(
                            ("insert-link", slot),
                            "Insert link",
                            IconName::Link,
                            cx,
                            move |view, window, cx| {
                                view.show_form(slot, Form::InsertLink, window, cx)
                            },
                        ))
                    }),
            )
            .when_else(
                vault.entries[path].kind == Kind::Wiki,
                |body| body.child(self.wiki_relations(slot, path, vault, cx)),
                |body| body.child(self.backlinks(slot, path, vault, cx)),
            )
    }

    fn backlinks(&self, slot: usize, path: &Path, vault: &Vault, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let paths = vault.backlinks(path);
        column()
            .gap_1()
            .py_2()
            .child(small_label("Referenced in", colors.fg_muted))
            .when(paths.is_empty(), |body| {
                body.child(
                    div()
                        .text_color(colors.fg_muted)
                        .child("Nothing links here yet."),
                )
            })
            .children(
                paths
                    .iter()
                    .map(|path| self.document_row(slot, path, "backlink", cx)),
            )
    }
    pub(super) fn reference_input(
        &self,
        slot: usize,
        path: &Path,
        source: &gpui::Entity<TextInput>,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let text = source.read(cx).text();
        let ranges = self.vault.as_ref().unwrap().editor_references(path, text);
        let hit_ranges = ranges.clone();
        let hover_ranges = ranges.clone();
        let editor_id = source.entity_id();
        let hover_id = ElementId::View(editor_id);
        let leave_id = hover_id.clone();
        let geometry = source.clone();
        let hover_geometry = source.clone();
        let entity = source.clone();
        let scroll = self.panes[slot].scroll.clone();
        let reference_color = cx.theme().colors.fg_muted;
        let link_color = cx.theme().colors.link.opacity(0.4);
        let rule = cx.theme().underline_thickness();

        div()
            .id(("editor-input", editor_id))
            .relative()
            .on_mouse_move(
                cx.listener(move |view, event: &gpui::MouseMoveEvent, _, cx| {
                    let input = hover_geometry.read(cx);
                    let target = hover_ranges.iter().find(|mention| {
                        input
                            .bounds_for_range(mention.span.clone())
                            .iter()
                            .any(|bounds| bounds.contains(&event.position))
                    });
                    if let Some(mention) = target {
                        view.show_link_hover(
                            slot,
                            LinkHover {
                                source: hover_id.clone(),
                                target: HoverTarget::Document(mention.target.clone()),
                                range: mention.span.clone(),
                                location: event.position,
                                on_card: false,
                            },
                            cx,
                        );
                    } else {
                        view.leave_link_hover(slot, &hover_id, cx);
                    }
                }),
            )
            .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                if !hovered {
                    view.leave_link_hover(slot, &leave_id, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                    view.panes[slot].enter = None;
                    if event.modifiers.secondary(cx) {
                        let source = geometry.read(cx);
                        if let Some(mention) = hit_ranges.iter().find(|mention| {
                            source
                                .bounds_for_range(mention.span.clone())
                                .iter()
                                .any(|bounds| bounds.contains(&event.position))
                        }) {
                            cx.stop_propagation();
                            view.open_link(slot, mention.target.clone(), true, window, cx);
                        }
                    }
                }),
            )
            .child(source.clone())
            .when(!ranges.is_empty(), |field| {
                field.child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window, cx| {
                            let input = entity.read(cx);
                            let viewport = scroll.bounds();
                            let Some(field) = input.bounds() else { return };
                            if field.bottom() < viewport.top() || field.top() > viewport.bottom() {
                                return;
                            }
                            let visible = (ranges.len() > 8)
                                .then(|| visible_text_range(input, field, viewport));
                            for mention in ranges.iter().filter(|mention| {
                                visible.as_ref().is_none_or(|visible| {
                                    mention.span.end >= visible.start
                                        && mention.span.start <= visible.end
                                })
                            }) {
                                for bounds in input.bounds_for_range(mention.span.clone()) {
                                    if bounds.bottom() >= viewport.top()
                                        && bounds.top() <= viewport.bottom()
                                    {
                                        if mention.automatic {
                                            references::paint_reference(
                                                bounds,
                                                reference_color,
                                                window,
                                            );
                                        } else {
                                            let origin = gpui::point(
                                                bounds.left(),
                                                (bounds.bottom() - px(4.)).round(),
                                            );
                                            let line = Bounds::new(
                                                origin,
                                                gpui::size(bounds.size.width, rule),
                                            );
                                            window.paint_quad(gpui::fill(line, link_color));
                                        }
                                    }
                                }
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
            })
    }

    fn live_editor(
        &self,
        slot: usize,
        editor: &Editor,
        start: usize,
        chapter: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let field = editor.input.read(cx);
        let visual = editor.visual.clone();
        let painted = self.reading_view(
            slot,
            &editor.path,
            &field.text()[start..],
            ReadingMode::Editing {
                start,
                chapter,
                cursor: field.text().floor_char_boundary(
                    visual
                        .editing_offset(field.cursor(), &field.selection())
                        .min(field.text().len()),
                ),
                visual: visual.clone(),
                selection: field.selection(),
            },
            cx,
        );
        let input = editor.input.clone();
        let drag_input = input.clone();
        let paint_input = input.clone();
        let down = visual.clone();
        let drag = visual.clone();
        let clear = visual.clone();
        let scroll = self.panes[slot].scroll.clone();
        let padding = self.panes[slot].writing_padding.clone();
        let reveal = editor.reveal.clone();
        let color = cx.theme().colors.focus;
        div()
            .id(("visual-editor", input.entity_id()))
            .debug_selector(|| "visual-markdown-editor".into())
            .relative()
            .min_h(px(self.appearance.typography.line_height))
            .cursor_text()
            .when(chapter || editor.wiki_saved_source.is_none(), |surface| {
                surface
                    .key_context("TwomeProse")
                    .capture_key_down(cx.listener(move |view, event, window, cx| {
                        view.handle_editor_key(slot, event, window, cx)
                    }))
            })
            // Keep the text field's input handler, history and clipboard on the same focus handle.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .overflow_hidden()
                    .opacity(0.)
                    .child(input.clone()),
            )
            .child(
                div()
                    .id("rendered-input")
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |_, event: &MouseDownEvent, window, cx| {
                            if event.modifiers.secondary(cx) {
                                return;
                            }
                            down.reset_navigation();
                            let field = input.read(cx);
                            let offset = down
                                .offset(event.position)
                                .unwrap_or(start)
                                .min(field.text().len());
                            let original = field.cursor();
                            let anchor = if event.modifiers.shift {
                                original
                            } else {
                                offset
                            };
                            down.anchor.set(Some(anchor));
                            window.focus(&field.focus().clone(), cx);
                            input.update(cx, |input, cx| {
                                input.select(anchor.min(offset)..anchor.max(offset), cx)
                            });
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(move |_, event: &gpui::MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left)
                            && let Some(anchor) = drag.anchor.get()
                            && let Some(offset) = drag.offset(event.position)
                        {
                            let offset = offset.min(drag_input.read(cx).text().len());
                            drag_input.update(cx, |input, cx| {
                                input.select(anchor.min(offset)..anchor.max(offset), cx)
                            });
                            cx.notify();
                        }
                    }))
                    .child(
                        canvas(move |_, _, _| clear.clear(), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(painted),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        let input = paint_input.read(cx);
                        if !input.focus().is_focused(window) {
                            return;
                        }
                        let caret = visual.caret(input.cursor()).or_else(|| {
                            input.text().trim().is_empty().then(|| {
                                Bounds::new(
                                    bounds.origin,
                                    gpui::size(px(1.5), window.line_height()),
                                )
                            })
                        });
                        if let Some(caret) = caret {
                            if input.selection().is_empty() {
                                window.paint_quad(gpui::fill(caret, color));
                            }
                            if let Some(mode) = reveal.get()
                                && reveal_visual_caret(caret, &scroll, &padding, mode, window)
                            {
                                reveal.set(None);
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    fn editor_view(&self, slot: usize, editor: &Editor, cx: &Context<Self>) -> AnyElement {
        let input = editor.input.clone();
        let scroll = self.panes[slot].scroll.clone();
        let padding = self.panes[slot].writing_padding.clone();
        let reveal = editor.reveal.clone();
        let writing = &self.appearance.typography;
        self.reference_input(slot, &editor.path, &editor.input, cx)
            .w_full()
            .text_size(px(writing.writing_size))
            .line_height(px(writing.line_height))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, cx| {
                        if let Some(mode) = reveal.get()
                            && reveal_caret(input.read(cx), &scroll, &padding, mode, window)
                        {
                            reveal.set(None);
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    pub(super) fn reading_rem(&self, cx: &App) -> Pixels {
        px(self.appearance.typography.writing_size / cx.theme().text_size(READING_TEXT_SIZE).0)
    }

    pub(super) fn reading_view(
        &self,
        slot: usize,
        path: &Path,
        text: &str,
        mode: ReadingMode,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        if text.trim().is_empty() && !matches!(mode, ReadingMode::Editing { .. }) {
            return div()
                .text_color(colors.fg_muted)
                .child(if matches!(mode, ReadingMode::Editing { .. }) {
                    "Start writing…"
                } else {
                    "This document is empty."
                })
                .into_any_element();
        }
        let vault = self.vault.as_ref().unwrap();
        let drop_cap = matches!(
            mode,
            ReadingMode::Chapter { .. } | ReadingMode::Editing { chapter: true, .. }
        );
        let scene_breaks = drop_cap
            || vault
                .entries
                .get(path)
                .is_some_and(|entry| entry.kind == Kind::Text);
        let document = match &mode {
            ReadingMode::Editing { visual, .. } => visual.document(vault, path, text),
            _ => Rc::new(super::live::Document::read(vault, path, text)),
        };
        let (point, visual, active) = match mode {
            ReadingMode::Wiki | ReadingMode::Chapter { .. } => {
                let start = match mode {
                    ReadingMode::Chapter { start } => start,
                    _ => 0,
                };
                let chapter = matches!(mode, ReadingMode::Chapter { .. });
                let source_offset = document.source_offset.clone();
                let workspace = cx.weak_entity();
                let page = path.to_owned();
                let click: Rc<dyn Fn(usize, &mut Window, &mut App)> =
                    Rc::new(move |offset, window, cx| {
                        let _ = workspace.update(cx, |view, cx| {
                            if chapter || view.panes[slot].document() == Some(page.as_path()) {
                                view.start_editor(
                                    slot,
                                    page.clone(),
                                    Some(start + source_offset(offset)),
                                    window,
                                    cx,
                                );
                            }
                        });
                    });
                (Some((document.markdown.clone(), click)), None, None)
            }
            ReadingMode::Editing {
                start,
                cursor,
                visual,
                selection,
                ..
            } => {
                let source_offset = document.source_offset.clone();
                let visual = references::VisualSelection {
                    geometry: visual,
                    source: document.markdown.clone(),
                    source_offset: Rc::new(move |offset| start + source_offset(offset)),
                    selection,
                    literal: None,
                };
                (
                    None,
                    Some(visual),
                    Some((start, cursor.saturating_sub(start).min(text.len()))),
                )
            }
            _ => (None, None, None),
        };
        let base = vault.root.join(path.parent().unwrap_or(Path::new("")));
        let from = path.to_owned();
        let workspace = cx.weak_entity();
        let rem = self.reading_rem(cx);
        let writing = &self.appearance.typography;
        let follow = Rc::new(move |url: &str, window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            let _ = workspace.update(cx, |view, cx| view.follow(slot, &from, url, window, cx));
        });
        let hover_workspace = cx.weak_entity();
        let hover_from = path.to_owned();
        let handlers = references::ReferenceHandlers {
            follow,
            point,
            visual,
            hover: Rc::new(move |source, target, cx| {
                let _ = hover_workspace.update(cx, |view, cx| {
                    if let Some((range, url, location)) = target
                        && let Some(target) = crate::vault::internal_path(url)
                            .or_else(|| view.vault.as_ref()?.resolve(&hover_from, url, false))
                            .map(HoverTarget::Document)
                            .or_else(|| external_link(url).then(|| HoverTarget::External(url.to_owned())))
                    {
                        view.show_link_hover(
                            slot,
                            LinkHover {
                                source,
                                target,
                                range,
                                location,
                                on_card: false,
                            },
                            cx,
                        );
                    } else {
                        view.leave_link_hover(slot, &source, cx);
                    }
                });
            }),
        };
        let renderer = |renderer: MarkdownRenderer| {
            let child = renderer
                .base(Arc::<Path>::from(base.clone()))
                .text_size(READING_TEXT_SIZE)
                .into_any_element();
            ScaledMarkdown { child, rem }
        };
        let font_size = px(writing.writing_size);
        let leading = (font_size * READING_LINE_SPACING).round();
        let gap = rem * 0.75;
        let mut content = column().min_w_0().text_size(font_size).line_height(leading);
        let render_blocks = |index: usize, blocks: &[MarkdownBlock]| {
            renderer(references::render_blocks(
                SharedString::from(format!("{index}/{}", path.display())),
                blocks.to_vec(),
                handlers.clone(),
                cx,
            ))
        };
        let active_block = active.and_then(|(_, caret)| document.active_block(caret));
        let geometry = handlers
            .visual
            .as_ref()
            .map(|visual| visual.geometry.clone());
        let start = active.map_or(0, |(start, _)| start);
        let blank = |span: Range<usize>| {
            let raw = text[span.clone()].to_owned();
            let geometry = geometry.clone();
            div()
                .debug_selector(|| "markdown-blank-line".into())
                .w_full()
                .h(leading)
                .children(geometry.map(|geometry| {
                    canvas(
                        move |bounds, window, _| {
                            let mut positions = vec![(px(0.), start + span.start)];
                            if !raw.is_empty() {
                                let runs = [window.text_style().to_run(raw.len())];
                                let line = window.text_system().shape_line(
                                    raw.clone().into(),
                                    font_size,
                                    &runs,
                                    None,
                                );
                                positions.extend(raw.char_indices().skip(1).map(|(index, _)| {
                                    (line.x_for_index(index), start + span.start + index)
                                }));
                                positions.push((line.width, start + span.end));
                            }
                            geometry.add_blank(bounds, positions);
                        },
                        |_, _, _, _| {},
                    )
                    .size_full()
                }))
        };

        let mut previous = None;
        let mut opening_seen = false;
        for (index, block) in document.blocks.iter().enumerate() {
            let literal = active_block == Some(index) && block.shows_literal(text);
            if block.nodes.is_empty() && !literal {
                continue;
            }
            let lines = super::live::blank_lines(
                text,
                previous.unwrap_or(0),
                block.span.start,
                previous.is_some(),
                false,
            );
            if previous.is_some() && lines.is_empty() {
                content = content.child(div().h(gap));
            }
            content = content.children(lines.into_iter().map(&blank));

            let opening = block.nodes.iter().find_map(|node| match node {
                MarkdownBlock::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            });
            let decorate = drop_cap && !opening_seen && opening.is_some();
            opening_seen |= opening.is_some();
            let id = SharedString::from(format!("{index}/{}/{}", slot, path.display()));
            let child = if literal {
                let mut raw = text[block.span.clone()].to_owned();
                if raw.is_empty() || raw.ends_with('\n') {
                    raw.push('\u{200b}');
                }
                let mut literal_handlers = handlers.clone();
                literal_handlers.visual.as_mut().unwrap().literal =
                    Some(start + block.span.start..start + block.span.end);
                let mut styles = super::live::source_highlights(&raw, cx);
                let mut links: Vec<_> = vault
                    .editor_references(path, text)
                    .iter()
                    .filter_map(|mention| {
                        let from = mention.span.start.max(block.span.start);
                        let to = mention.span.end.min(block.span.end);
                        (from < to).then(|| {
                            let range = from - block.span.start..to - block.span.start;
                            if !mention.automatic {
                                styles.push((range.clone(), ely_documents::Style::Link));
                            }
                            (range, mention.url())
                        })
                    })
                    .collect();
                for link in crate::vault::written_links(&raw)
                    .into_iter()
                    .filter(|link| !link.wiki && !link.label_span.is_empty() && external_link(&link.target))
                {
                    styles.push((link.label_span.clone(), ely_documents::Style::Link));
                    links.push((link.label_span, link.target));
                }
                let inline = ely_documents::Inline {
                    text: raw,
                    styles,
                    links,
                    sources: Vec::new(),
                };
                if let Some(initial) = decorate.then(|| drop_cap_initial(&inline)).flatten() {
                    super::drop_cap::DropCap {
                        paragraph: Rc::new(inline),
                        initial,
                        handlers: literal_handlers,
                        id: id.into(),
                    }
                    .into_any_element()
                } else {
                    let role = block.heading.map_or(
                        references::InlineRole::Paragraph,
                        references::InlineRole::Heading,
                    );
                    let child = references::formatted_fragment(
                        id.into(),
                        &inline,
                        role,
                        &literal_handlers,
                        &colors,
                        cx.theme().text_size(READING_TEXT_SIZE),
                        cx.theme().underline_thickness(),
                        None,
                    );
                    ScaledMarkdown { child, rem }.into_any_element()
                }
            } else if scene_breaks && matches!(block.nodes.as_slice(), [MarkdownBlock::Rule]) {
                div()
                    .py_2()
                    .text_center()
                    .text_color(colors.fg_muted)
                    .child("*  *  *")
                    .into_any_element()
            } else if decorate
                && let Some(paragraph) = opening
                && let Some(initial) = drop_cap_initial(paragraph)
                && let Some(at) = block
                    .nodes
                    .iter()
                    .position(|node| matches!(node, MarkdownBlock::Paragraph(_)))
            {
                let cap = super::drop_cap::DropCap {
                    paragraph: Rc::new(paragraph.clone()),
                    initial,
                    handlers: handlers.clone(),
                    id: id.into(),
                };
                column()
                    .gap(gap)
                    .children((at > 0).then(|| render_blocks(index, &block.nodes[..at])))
                    .child(cap)
                    .children(
                        (at + 1 < block.nodes.len())
                            .then(|| render_blocks(index, &block.nodes[at + 1..])),
                    )
                    .into_any_element()
            } else {
                render_blocks(index, &block.nodes).into_any_element()
            };
            content = content.child(child);
            previous = Some(block.span.end);
        }
        let lines = super::live::blank_lines(
            text,
            previous.unwrap_or(0),
            text.len(),
            previous.is_some(),
            true,
        );
        content
            .children(lines.into_iter().map(blank))
            .into_any_element()
    }
}

pub(super) fn body_without_title<'a>(text: &'a str, titles: &[&str]) -> &'a str {
    let text = &text[text_title_end(text)..];
    if let Some((heading, body)) = text.split_once('\n')
        && heading
            .trim_end()
            .strip_prefix("# ")
            .is_some_and(|heading| {
                titles
                    .iter()
                    .any(|title| heading.eq_ignore_ascii_case(title))
            })
    {
        return body.trim_start_matches(['\n', '\r']);
    }
    text
}

fn drop_cap_initial(paragraph: &ely_documents::Inline) -> Option<usize> {
    static INITIAL: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#"^[“‘"«‹']*\p{L}\p{M}*"#).unwrap());
    let end = INITIAL.find(&paragraph.text)?.end();
    (end < paragraph.text.len()
        && !paragraph.links.iter().any(|(range, _)| range.start < end)
        && !paragraph.styles.iter().any(|(range, style)| {
            range.start < end
                && matches!(
                    style,
                    ely_documents::Style::Code
                        | ely_documents::Style::Math
                        | ely_documents::Style::Footnote
                )
        }))
    .then_some(end)
}

#[test]
fn drop_caps_keep_the_full_unicode_initial_and_skip_linked_openings() {
    let lead = "“E\u{301}";
    let mut paragraph = ely_documents::Inline {
        text: format!("{lead}lan” and more"),
        ..Default::default()
    };
    assert_eq!(drop_cap_initial(&paragraph), Some(lead.len()));
    paragraph
        .links
        .push((0..lead.len(), "https://example.com".into()));
    assert_eq!(drop_cap_initial(&paragraph), None);
}
