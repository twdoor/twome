use ely_core::theme::ActiveTheme;
use ely_documents::{Inline, MarkdownBlock, Style};
use gpui::{
    AnyElement, App, ElementId, IntoElement, ParentElement, SharedString, Styled, canvas, div,
    prelude::*, px, relative,
};

use crate::{
    config::corner_radius,
    templates::{SectionLayout, SectionStyle, SectionTone},
};

use super::{
    markdown_view::READING_TEXT_SIZE,
    references::{self, InlineRole, ReferenceHandlers},
    view::{column, row},
};

#[derive(Default)]
pub(super) struct Sections {
    root: Vec<AnyElement>,
    open: Vec<Section>,
}

struct Section {
    heading: SharedString,
    level: u8,
    style: SectionStyle,
    children: Vec<AnyElement>,
}

impl Sections {
    pub(super) fn children(&mut self) -> &mut Vec<AnyElement> {
        self.open
            .last_mut()
            .map_or(&mut self.root, |section| &mut section.children)
    }

    pub(super) fn start(&mut self, heading: &str, level: u8, style: SectionStyle) {
        self.open.push(Section {
            heading: heading.to_owned().into(),
            level,
            style,
            children: Vec::new(),
        });
    }

    pub(super) fn layout(&self) -> Option<SectionLayout> {
        self.open.last().map(|section| section.style.layout)
    }

    pub(super) fn close_from(&mut self, level: u8, cx: &App) {
        let colors = &cx.theme().colors;
        while self
            .open
            .last()
            .is_some_and(|section| section.level >= level)
        {
            let section = self.open.pop().unwrap();
            let tone = match section.style.tone {
                SectionTone::Neutral => colors.border,
                SectionTone::Accent => colors.accent,
                SectionTone::Success => colors.success,
                SectionTone::Warning => colors.warning,
                SectionTone::Danger => colors.danger,
            };
            self.children().push(
                column()
                    .debug_selector(move || format!("template-section/{}", section.heading))
                    .min_w_0()
                    .p_3()
                    .border_1()
                    .border_color(tone.opacity(0.55))
                    .bg(colors.surface.blend(tone.opacity(0.08)))
                    .rounded(corner_radius(cx))
                    .children(section.children)
                    .into_any_element(),
            );
        }
    }

    pub(super) fn finish(mut self, cx: &App) -> Vec<AnyElement> {
        self.close_from(0, cx);
        self.root
    }
}

pub(super) fn field_list(
    id: &SharedString,
    blocks: &[MarkdownBlock],
    source: &str,
    handlers: &ReferenceHandlers,
    cx: &App,
) -> Option<AnyElement> {
    let [MarkdownBlock::List { start: None, items }] = blocks else {
        return None;
    };
    let theme = cx.theme();
    let colors = &theme.colors;
    let body_size = theme.text_size(READING_TEXT_SIZE);
    let rule = theme.underline_thickness();
    let mut list = column().debug_selector(|| "template-fields".into()).gap_1();
    for (index, (task, blocks)) in items.iter().enumerate() {
        let [MarkdownBlock::Paragraph(inline)] = blocks.as_slice() else {
            return None;
        };
        if task.is_some() || inline.styles.iter().any(|(_, style)| *style == Style::Math) {
            return None;
        }
        let label_end = inline.styles.iter().find_map(|(range, style)| {
            (*style == Style::Strong && range.start == 0 && !range.is_empty()).then_some(range.end)
        })?;
        let tail = &inline.text[label_end..];
        let value = if tail.trim().is_empty() {
            ""
        } else {
            tail.trim_start().strip_prefix(':')?.trim_start()
        };
        let value_start = inline.text.len() - value.len();
        let label = references::inline_fragment(inline, 0..label_end);
        let fragment = |suffix: &str, part: &Inline, start: usize| {
            references::formatted_fragment(
                ElementId::from(SharedString::from(format!("{id}/field/{index}/{suffix}"))),
                part,
                InlineRole::Paragraph,
                handlers,
                colors,
                body_size,
                rule,
                Some((inline, start)),
            )
        };
        let value = if value.is_empty() {
            empty_value(&label.text, inline, source, handlers, cx)?
        } else {
            let value = references::inline_fragment(inline, value_start..inline.text.len());
            fragment("value", &value, value_start)
        };
        list = list.child(
            row()
                .items_start()
                .gap_3()
                .px_2()
                .py_1()
                .rounded(corner_radius(cx))
                .bg(colors.sunken.opacity(0.55))
                .child(
                    div()
                        .w(relative(0.34))
                        .min_w_0()
                        .child(fragment("label", &label, 0)),
                )
                .child(div().flex_1().min_w_0().child(value)),
        );
    }
    Some(list.into_any_element())
}

fn empty_value(
    label: &str,
    inline: &Inline,
    source: &str,
    handlers: &ReferenceHandlers,
    cx: &App,
) -> Option<AnyElement> {
    let offset = references::source_offset(inline, source, inline.text.len())?;
    let tail = &source[offset..];
    let tail = tail
        .strip_prefix("**")
        .or_else(|| tail.strip_prefix("__"))
        .unwrap_or(tail);
    let offset = source.len() - tail.trim_start_matches([' ', '\t']).len();
    let selector = format!("empty-template-field/{label}");
    Some(
        div()
            .id(("empty-template-field", offset))
            .debug_selector(move || selector.clone())
            .relative()
            .cursor_text()
            .text_color(cx.theme().colors.fg_muted)
            .child("Add value")
            .when_some(handlers.point.clone(), |value, (_, point)| {
                value.on_click(move |event, window, cx| {
                    if !event.modifiers().modified() {
                        cx.stop_propagation();
                        point(offset, window, cx);
                    }
                })
            })
            .when_some(handlers.visual.as_ref(), |value, visual| {
                let offset = (visual.source_offset)(offset);
                let geometry = visual.geometry.clone();
                value.child(
                    canvas(
                        move |bounds, _, _| geometry.add_region(bounds, vec![(px(0.), offset)]),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
            })
            .into_any_element(),
    )
}
