use std::{cell::Cell, ops::Range, path::Path, rc::Rc, sync::Arc};

use ely_core::{
    forms::TextInput,
    theme::{ActiveTheme, TextSize},
};
use ely_documents::{MarkdownBlock, MarkdownRenderer};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Element, ElementId, GlobalElementId, InspectorElementId,
    IntoElement, LayoutId, MouseButton, MouseDownEvent, ParentElement, Pixels, ScrollHandle,
    SharedString, Stateful, Styled, Window, canvas, div, point, prelude::*, px,
};

use crate::templates::{MarkdownStyle, SectionLayout};

use super::{
    HoverTarget, LinkHover, Workspace,
    editor::Editor,
    external_link, references,
    template_view::{self, Sections},
    view::column,
};

pub(super) const READING_TEXT_SIZE: TextSize = TextSize::Lg;
// MarkdownRenderer uses this leading for its body.
const READING_LINE_SPACING: f32 = 1.6;

pub(super) enum ReadingMode {
    Plain,
    ClickToEdit {
        start: usize,
        chapter: bool,
    },
    Editing {
        start: usize,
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

fn reveal_caret(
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

impl Workspace {
    pub(super) fn live_editor(
        &self,
        slot: usize,
        editor: &Editor,
        start: usize,
        style: MarkdownStyle<'_>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let field = editor.input.read(cx);
        let visual = editor.visual.clone();
        let painted = self.reading_view(
            slot,
            &editor.path,
            &field.text()[start..],
            ReadingMode::Editing {
                start,
                cursor: field.text().floor_char_boundary(
                    visual
                        .editing_offset(field.cursor(), &field.selection())
                        .min(field.text().len()),
                ),
                visual: visual.clone(),
                selection: field.selection(),
            },
            style,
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
    }

    pub(super) fn editor_view(
        &self,
        slot: usize,
        editor: &Editor,
        cx: &Context<Self>,
    ) -> AnyElement {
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

    fn reading_rem(&self, cx: &App) -> Pixels {
        px(self.appearance.typography.writing_size / cx.theme().text_size(READING_TEXT_SIZE).0)
    }

    pub(super) fn reading_view(
        &self,
        slot: usize,
        path: &Path,
        text: &str,
        mode: ReadingMode,
        style: MarkdownStyle<'_>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = cx.theme().colors.clone();
        if text.trim().is_empty() && !matches!(mode, ReadingMode::Editing { .. }) {
            return div()
                .text_color(colors.fg_muted)
                .child("This document is empty.")
                .into_any_element();
        }
        let vault = self.vault.as_ref().unwrap();
        let document = match &mode {
            ReadingMode::Editing { visual, .. } => visual.document(vault, path, text),
            _ => Rc::new(super::live::Document::read(vault, path, text)),
        };
        let (point, visual, active) = match mode {
            ReadingMode::ClickToEdit { start, chapter } => {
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
                            .or_else(|| {
                                external_link(url).then(|| HoverTarget::External(url.to_owned()))
                            })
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
        let mut sections = Sections::default();
        for (index, block) in document.blocks.iter().enumerate() {
            let literal = active_block == Some(index) && block.shows_literal(text);
            if block.nodes.is_empty() && !literal {
                continue;
            }
            if let Some(level) = block.heading {
                sections.close_from(level, cx);
            }
            let lines = super::live::blank_lines(
                text,
                previous.unwrap_or(0),
                block.span.start,
                previous.is_some(),
                false,
            );
            if previous.is_some() && lines.is_empty() {
                sections.children().push(div().h(gap).into_any_element());
            }
            sections
                .children()
                .extend(lines.into_iter().map(|line| blank(line).into_any_element()));
            if let Some(MarkdownBlock::Heading(level, inline)) = block.nodes.first()
                && let Some(section) = style.section(inline.text.trim())
            {
                sections.start(inline.text.trim(), *level, section);
            }

            let opening = block.nodes.iter().find_map(|node| match node {
                MarkdownBlock::Paragraph(paragraph) => Some(paragraph),
                _ => None,
            });
            let decorate = style.drop_cap && !opening_seen && opening.is_some();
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
                    .filter(|link| {
                        !link.wiki && !link.label_span.is_empty() && external_link(&link.target)
                    })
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
            } else if let Some(rule) = style.scene_break
                && matches!(block.nodes.as_slice(), [MarkdownBlock::Rule])
            {
                div()
                    .py_2()
                    .text_center()
                    .text_color(colors.fg_muted)
                    .child(rule.to_owned())
                    .into_any_element()
            } else if sections.layout() == Some(SectionLayout::Fields)
                && let Some(fields) =
                    template_view::field_list(&id, &block.nodes, &document.markdown, &handlers, cx)
            {
                fields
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
            sections.children().push(child);
            previous = Some(block.span.end);
        }
        let lines = super::live::blank_lines(
            text,
            previous.unwrap_or(0),
            text.len(),
            previous.is_some(),
            true,
        );
        sections
            .children()
            .extend(lines.into_iter().map(|line| blank(line).into_any_element()));
        column()
            .min_w_0()
            .text_size(font_size)
            .line_height(leading)
            .children(sections.finish(cx))
            .into_any_element()
    }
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
