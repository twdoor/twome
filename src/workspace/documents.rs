use std::{cell::Cell, collections::BTreeSet, ops::Range, path::Path, rc::Rc, sync::Arc};

use ely_core::{
    buttons::IconButton,
    forms::TextInput,
    layout::ScrollArea,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, TextSize},
};
use ely_documents::{
    MarkdownBlock, MarkdownReader, MarkdownRenderer, alert, is_toc, markdown_tree, mdast,
};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Render, ScrollHandle, SharedString, Styled, Window, canvas, div, point, prelude::*, px,
};

use crate::config::corner_radius;

use super::{
    Form, WikiHover, Workspace,
    editor::Editor,
    live, references,
    view::{button, column, icon_button, row, small_label},
};
use crate::vault::{Chapter, Kind, Vault, file_title, text_title_end, wiki_title, word_count};

pub(super) const READING_TEXT_SIZE: TextSize = TextSize::Lg;
// MarkdownRenderer uses this leading for its body.
pub(super) const READING_LINE_SPACING: f32 = 1.6;

pub(super) enum ReadingMode {
    Plain,
    Chapter,
    WikiBlock(Range<usize>),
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
            (Kind::Wiki, true) => self.wiki_body_editor(slot, path, text, cx),
            (_, true) => self.editor_view(slot, &pane.editors[path], cx),
            _ => {
                let wiki_body = (entry.kind == Kind::Wiki).then(|| crate::vault::wiki_body(text));
                let text = wiki_body.as_deref().unwrap_or(text);
                let source_title = if entry.kind == Kind::Wiki {
                    wiki_title(text).unwrap_or_else(|| file_title(path))
                } else {
                    file_title(path)
                };
                let body = self.reading_view(
                    slot,
                    path,
                    body_without_title(text, &[&entry.title, &source_title]),
                    ReadingMode::Plain,
                    cx,
                );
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
                            .into_any_element()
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
                let child = column()
                    .id(("chapter", index))
                    .gap_3()
                    .pt_3()
                    .child(self.editable_document_title(slot, &path, &chapter.title, false, cx))
                    .child(
                        if let Some(editor) = editor.filter(|editor| {
                            first && editor.input.read(cx).focus().is_focused(window)
                        }) {
                            self.editor_view(slot, editor, cx)
                        } else {
                            let body = self.reading_view(
                                slot,
                                &path,
                                body_without_title(text, &[&chapter.title, &file_title(&path)]),
                                ReadingMode::Chapter,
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
        let rule = cx.theme().colors.fg_muted;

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
                        view.show_reference_hover(
                            slot,
                            WikiHover {
                                source: hover_id.clone(),
                                path: mention.target.clone(),
                                range: mention.span.clone(),
                                location: event.position,
                                on_card: false,
                            },
                            cx,
                        );
                    } else {
                        view.leave_reference_hover(slot, &hover_id, cx);
                    }
                }),
            )
            .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                if !hovered {
                    view.leave_reference_hover(slot, &leave_id, cx);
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
                                        references::paint_reference(bounds, rule, window);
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

    fn editor_view(&self, slot: usize, editor: &Editor, cx: &Context<Self>) -> AnyElement {
        let prose = self.is_prose(editor);
        let highlight_selection = editor.highlight_selection.clone();
        let entity = editor.input.clone();
        let scroll = self.panes[slot].scroll.clone();
        let padding = self.panes[slot].writing_padding.clone();
        let reveal = editor.reveal.clone();
        let writing = &self.appearance.typography;
        let break_color = cx.theme().colors.fg_muted;
        let font_size = px(writing.writing_size);
        let line_height = px(writing.line_height);
        let scene_font = gpui::font(cx.theme().font_family.clone());
        let breaks = prose.then(|| {
            editor
                .markdown
                .borrow_mut()
                .scene_breaks(editor.input.read(cx).text())
        });

        self.reference_input(slot, &editor.path, &editor.input, cx)
            .w_full()
            .text_size(font_size)
            .line_height(line_height)
            .when(prose, |element| {
                element
                    .key_context("TwomeProse")
                    .capture_key_down(cx.listener(move |view, event, window, cx| {
                        view.handle_editor_key(slot, event, window, cx)
                    }))
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, cx| {
                        let input = entity.read(cx);
                        let viewport = scroll.bounds();
                        let selection = input.selection();
                        let focus_line = input
                            .focus()
                            .is_focused(window)
                            .then_some((selection.start, selection.end));
                        if highlight_selection.replace(focus_line) != focus_line {
                            window.on_next_frame(|window, _| window.refresh());
                        }
                        if let Some(mode) = reveal.get()
                            && reveal_caret(input, &scroll, &padding, mode, window)
                        {
                            reveal.set(None);
                        }
                        let break_rows = input
                            .bounds()
                            .filter(|field| {
                                field.bottom() >= viewport.top() && field.top() <= viewport.bottom()
                            })
                            .map(|field| {
                                let rows: Vec<_> = breaks
                                    .iter()
                                    .flat_map(|breaks| breaks.iter())
                                    .filter_map(|range| {
                                        input
                                            .bounds_for_range(range.clone())
                                            .into_iter()
                                            .next()
                                            .filter(|bounds| {
                                                bounds.bottom() >= viewport.top()
                                                    && bounds.top() <= viewport.bottom()
                                            })
                                            .map(|bounds| bounds.top())
                                    })
                                    .collect();
                                (field, rows)
                            });
                        if let Some((field, rows)) = break_rows
                            && !rows.is_empty()
                        {
                            let marks = "*  *  *";
                            let line = window.text_system().shape_line(
                                marks.into(),
                                font_size,
                                &[gpui::TextRun {
                                    len: marks.len(),
                                    font: scene_font,
                                    color: break_color,
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                }],
                                None,
                            );
                            let x = field.origin.x + (field.size.width - line.width) / 2.;
                            for y in rows {
                                let _ = line.paint(
                                    point(x, y),
                                    line_height,
                                    gpui::TextAlign::Left,
                                    None,
                                    window,
                                    cx,
                                );
                            }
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
        if text.trim().is_empty() {
            return div()
                .text_color(colors.fg_muted)
                .child("This document is empty.")
                .into_any_element();
        }
        let vault = self.vault.as_ref().unwrap();
        let drop_cap = matches!(mode, ReadingMode::Chapter);
        let block_start = match &mode {
            ReadingMode::WikiBlock(range) => range.start,
            _ => 0,
        };
        let (markdown, point) = if let ReadingMode::WikiBlock(range) = mode {
            let (markdown, source_offset) = vault.reading_markdown_with_offsets(path, text);
            let workspace = cx.weak_entity();
            let page = path.to_owned();
            let source = Rc::<str>::from(markdown.as_str());
            let click: Rc<dyn Fn(usize, &mut Window, &mut App)> =
                Rc::new(move |offset, window, cx| {
                    let _ = workspace.update(cx, |view, cx| {
                        if view.panes[slot].document() == Some(page.as_path()) {
                            let caret = source_offset(offset).min(range.len());
                            view.edit_wiki_block(
                                slot,
                                range.clone(),
                                false,
                                Some(caret),
                                window,
                                cx,
                            );
                        }
                    });
                });
            (markdown, Some((source, click)))
        } else {
            (vault.reading_markdown(path, text), None)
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
        let handlers = references::ReferenceHandlers {
            follow: follow.clone(),
            point,
            hover: Rc::new(move |source, target, cx| {
                let _ = hover_workspace.update(cx, |view, cx| {
                    if let Some((range, url, location)) = target
                        && let Some(path) = crate::vault::internal_path(url)
                    {
                        view.show_reference_hover(
                            slot,
                            WikiHover {
                                source,
                                path,
                                range,
                                location,
                                on_card: false,
                            },
                            cx,
                        );
                    } else {
                        view.leave_reference_hover(slot, &source, cx);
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
        let mut content = column()
            .min_w_0()
            .gap_3()
            .text_size(px(writing.writing_size))
            .line_height(px(writing.writing_size * READING_LINE_SPACING));
        if !drop_cap
            && handlers.point.is_none()
            && !markdown.contains("](twome:")
            && live::scene_breaks(&markdown).next().is_none()
        {
            return content
                .child(renderer(
                    MarkdownRenderer::new(
                        SharedString::from(format!("{block_start}/{}", path.display())),
                        markdown,
                    )
                    .on_link({
                        let follow = follow.clone();
                        move |url, window, cx| follow(url, window, cx)
                    }),
                ))
                .into_any_element();
        }
        let tree = markdown_tree(&markdown);
        let reader = MarkdownReader::joined(&markdown, &tree);
        let mut blocks = Vec::new();
        for node in tree.children().into_iter().flatten() {
            if let mdast::Node::Blockquote(quote) = node
                && let Some((kind, parts)) = alert(quote)
            {
                let mut body = Vec::new();
                for part in &parts {
                    reader.block(part, &mut body);
                }
                blocks.push(MarkdownBlock::Alert { kind, body });
                continue;
            }
            if is_toc(node, &markdown) {
                blocks.push(MarkdownBlock::Toc(reader.headings.clone()));
                continue;
            }
            reader.block(node, &mut blocks);
        }
        let decorated = if drop_cap {
            blocks
                .iter_mut()
                .enumerate()
                .find(|(_, block)| matches!(block, MarkdownBlock::Paragraph(_)))
                .and_then(|(index, block)| take_drop_cap(block).map(|initial| (index, initial)))
        } else {
            None
        };
        let render_blocks = |index: usize, blocks: &[MarkdownBlock]| {
            renderer(references::render_blocks(
                SharedString::from(format!("{block_start}/{index}/{}", path.display())),
                blocks.to_vec(),
                handlers.clone(),
                cx,
            ))
        };
        let mut cursor = 0;
        for end in 0..=blocks.len() {
            let is_break = matches!(blocks.get(end), Some(MarkdownBlock::Rule));
            let drop_cap = decorated.as_ref().filter(|(index, _)| *index == end);
            if !is_break && drop_cap.is_none() && end < blocks.len() {
                continue;
            }
            if cursor < end {
                content = content.child(render_blocks(cursor, &blocks[cursor..end]));
            }
            if is_break {
                content = content.child(
                    div()
                        .py_2()
                        .text_center()
                        .text_color(colors.fg_muted)
                        .child("*  *  *"),
                );
            } else if let Some((_, initial)) = drop_cap {
                let size = writing.writing_size * 3.;
                content = content.child(
                    row()
                        .items_start()
                        .gap_2()
                        .child(
                            div()
                                .debug_selector(|| "chapter-drop-cap".into())
                                .flex_shrink_0()
                                .text_size(px(size))
                                .line_height(px(size))
                                .text_color(colors.accent)
                                .child(initial.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(render_blocks(end, &blocks[end..=end])),
                        ),
                );
            }
            cursor = end + 1;
        }
        content.into_any_element()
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

fn take_drop_cap(block: &mut MarkdownBlock) -> Option<String> {
    static INITIAL: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#"^[“‘"«‹']*\p{L}\p{M}*"#).unwrap());
    let MarkdownBlock::Paragraph(paragraph) = block else {
        return None;
    };
    let end = INITIAL.find(&paragraph.text)?.end();
    if end == paragraph.text.len()
        || paragraph.links.iter().any(|(range, _)| range.start < end)
        || paragraph.styles.iter().any(|(range, style)| {
            range.start < end
                && matches!(
                    style,
                    ely_documents::Style::Code
                        | ely_documents::Style::Math
                        | ely_documents::Style::Footnote
                )
        })
    {
        return None;
    }
    let initial = paragraph.text.drain(..end).collect();
    paragraph.styles.retain_mut(|(range, _)| {
        *range = range.start.saturating_sub(end)..range.end.saturating_sub(end);
        range.start < range.end
    });
    for (range, _) in &mut paragraph.links {
        *range = range.start - end..range.end - end;
    }
    paragraph.sources.clear();
    Some(initial)
}

#[cfg(test)]
#[test]
fn drop_caps_preserve_unicode_and_later_inline_ranges() {
    use ely_documents::{Inline, Style};
    let lead = "“E\u{301}";
    let start = lead.len();
    let mut block = MarkdownBlock::Paragraph(Inline {
        text: format!("{lead}lan” and more"),
        styles: vec![(0..start + 4, Style::Emphasis)],
        links: vec![(start + 8..start + 12, "https://example.com".into())],
        ..Inline::default()
    });
    assert_eq!(take_drop_cap(&mut block).as_deref(), Some(lead));
    let MarkdownBlock::Paragraph(paragraph) = &block else {
        unreachable!()
    };
    assert_eq!(paragraph.text, "lan” and more");
    assert_eq!(paragraph.styles, [(0..4, Style::Emphasis)]);
    assert_eq!(paragraph.links[0].0, 8..12);

    let mut linked = MarkdownBlock::Paragraph(Inline {
        text: "Linked opening".into(),
        links: vec![(0..6, "https://example.com".into())],
        ..Inline::default()
    });
    assert!(take_drop_cap(&mut linked).is_none());
}
