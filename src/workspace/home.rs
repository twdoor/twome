use std::{collections::BTreeMap, path::PathBuf};

use chrono::Local;
use ely_core::{
    buttons::{Button, ButtonVariant},
    layout::ScrollArea,
    primitives::{IconName, Tooltip},
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, Hsla, IntoElement, SharedString, div, prelude::*, px,
};

use crate::config::corner_radius;

use super::{
    Form, Page, Workspace,
    view::{button, column, display_name, icon, icon_button, kind_icon, row, small_label},
};
use crate::{
    templates::{self, TemplateKey},
    vault::{Kind, Vault, wiki_root},
};

const COLLECTIONS: [(Kind, &str, &str, Form); 4] = [
    (
        Kind::Manuscript,
        "Manuscripts",
        "New manuscript",
        Form::new_document(Kind::Manuscript),
    ),
    (
        Kind::Outline,
        "Outlines",
        "New outline",
        Form::new_document(Kind::Outline),
    ),
    (Kind::Wiki, "Wikis", "New wiki", Form::NewWiki),
    (
        Kind::Text,
        "Texts",
        "New text",
        Form::new_document(Kind::Text),
    ),
];

#[derive(Clone, PartialEq, Eq)]
pub(super) enum CollectionId {
    Builtin(Kind),
    Template(String),
}

struct Collection<'a> {
    id: CollectionId,
    label: &'a str,
    pages: Vec<Page>,
}

pub(super) fn home_title(title: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(40.))
        .line_height(px(48.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title.into())
}

impl Workspace {
    pub(super) fn vault_home(
        &self,
        slot: usize,
        vault: &Vault,
        pane_width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = &cx.theme().colors;
        let padding = if pane_width < 450. { 16. } else { 28. };
        let mut groups: [Vec<Page>; 4] = Default::default();
        let mut plugin_groups: BTreeMap<_, _> = self
            .templates
            .local()
            .map(|(_, template)| (template.id.as_ref(), (template.name(), Vec::new())))
            .collect();
        let mut wiki_entries = BTreeMap::new();
        let mut wiki_total = 0;
        let mut draft_words = 0;
        for (path, entry) in &vault.entries {
            if vault.exported_copies.contains(path) {
                continue;
            }
            draft_words += entry.draft_words;
            let index = match entry.kind {
                Kind::Manuscript => 0,
                Kind::Outline => 1,
                Kind::Wiki => {
                    wiki_total += 1;
                    if let Some(root) = path.parent().and_then(wiki_root) {
                        *wiki_entries.entry(root).or_insert(0) += 1;
                    }
                    continue;
                }
                Kind::Text => {
                    if let Some((id, _)) = templates::binding(&entry.text)
                        && let Some((_, pages)) = plugin_groups.get_mut(id)
                    {
                        pages.push(Page::Document(path.clone()));
                        continue;
                    }
                    3
                }
            };
            groups[index].push(Page::Document(path.clone()));
        }
        groups[2].extend(vault.wikis().cloned().map(Page::Wiki));
        let collections: Vec<_> = COLLECTIONS
            .iter()
            .zip(groups)
            .map(|(&(kind, label, _, _), pages)| Collection {
                id: CollectionId::Builtin(kind),
                label,
                pages,
            })
            .chain(
                plugin_groups
                    .into_iter()
                    .map(|(id, (label, pages))| Collection {
                        id: CollectionId::Template(id.to_owned()),
                        label,
                        pages,
                    }),
            )
            .collect();
        let recent: Vec<_> = self
            .active_vault_history()
            .map_or_else(Vec::new, |history| history.recent_documents())
            .into_iter()
            .filter(|path| {
                vault.entries.contains_key(path) && !vault.exported_copies.contains(path)
            })
            .take(3)
            .collect();
        let selected = self.panes[slot]
            .home_category
            .as_ref()
            .and_then(|id| {
                collections
                    .iter()
                    .position(|collection| &collection.id == id)
            })
            .or_else(|| {
                collections
                    .iter()
                    .position(|collection| !collection.pages.is_empty())
            })
            .unwrap_or(0);
        let current_collection = &collections[selected];
        let wide = pane_width >= 740.;
        ScrollArea::new(("vault-home", slot))
            .vertical()
            .track_scroll(&self.panes[slot].scroll)
            .flex_1()
            .min_h_0()
            .child(
                column()
                    .w_full()
                    .max_w(px(1070.))
                    .mx_auto()
                    .px(px(padding))
                    .pt_4()
                    .pb_8()
                    .gap_6()
                    .child(
                        row()
                            .gap_3()
                            .justify_between()
                            .child(
                                column()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        home_title(display_name(&vault.root))
                                            .truncate()
                                            .when(pane_width < 450., |title| {
                                                title.text_size(px(29.)).line_height(px(36.))
                                            }),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_color(colors.fg_muted)
                                            .text_size(px(12.))
                                            .child(vault.root.to_string_lossy().into_owned()),
                                    ),
                            )
                            .when(pane_width >= 350., |header| {
                                header.child(button(
                                    "browse-vault-files",
                                    "Files",
                                    IconName::FolderOpen,
                                    cx,
                                    move |view, window, cx| {
                                        view.show_form(slot, Form::Files, window, cx);
                                    },
                                ))
                            })
                            .when(pane_width < 350., |header| {
                                header.child(icon_button(
                                    "browse-vault-files",
                                    "Files",
                                    IconName::FolderOpen,
                                    cx,
                                    move |view, window, cx| {
                                        view.show_form(slot, Form::Files, window, cx);
                                    },
                                ))
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .when_else(wide, |area| area.items_stretch(), |area| area.flex_col())
                            .gap_3()
                            .child(
                                column()
                                    .min_w_0()
                                    .flex_1()
                                    .p_4()
                                    .gap_3()
                                    .rounded(corner_radius(cx))
                                    .bg(colors.accent.opacity(0.07))
                                    .child(
                                        row()
                                            .gap_2()
                                            .child(icon(IconName::BookOpen, colors.accent))
                                            .child(section_title("Vault at a glance")),
                                    )
                                    .child(
                                        div()
                                            .grid()
                                            .grid_cols(if pane_width < 410. { 2 } else { 4 })
                                            .gap_3()
                                            .child(metric("Draft words", draft_words, true, cx))
                                            .child(metric(
                                                "Manuscripts",
                                                collections[0].pages.len(),
                                                false,
                                                cx,
                                            ))
                                            .child(metric(
                                                "Outlines",
                                                collections[1].pages.len(),
                                                false,
                                                cx,
                                            ))
                                            .child(metric("Wiki entries", wiki_total, false, cx)),
                                    )
                                    .child(self.activity_row(slot, pane_width, cx)),
                            )
                            .when(!recent.is_empty(), |area| {
                                area.child(self.resume_card(slot, vault, &recent, wide, cx))
                            }),
                    )
                    .child(
                        column().gap_2().child(section_title("Create")).child(
                            div()
                                .grid()
                                .grid_cols(if pane_width < 680. { 2 } else { 4 })
                                .gap_2()
                                .children(COLLECTIONS.map(|(kind, _, label, form)| {
                                    self.creation_tile(
                                        slot,
                                        kind,
                                        label,
                                        form,
                                        pane_width < 400.,
                                        cx,
                                    )
                                }))
                                .children(self.templates.local().map(|(key, template)| {
                                    self.creation_tile(
                                        slot,
                                        template.view.kind(),
                                        template.action_label("New"),
                                        Form::New(key),
                                        pane_width < 400.,
                                        cx,
                                    )
                                })),
                        ),
                    )
                    .child(
                        column()
                            .gap_3()
                            .child(section_title("Collections"))
                            .child(row().flex_wrap().gap_1().children(
                                collections.iter().enumerate().map(|(index, collection)| {
                                    let id = collection.id.clone();
                                    let label = collection.label;
                                    let selector = match &id {
                                        CollectionId::Builtin(_) => {
                                            format!("home-category-{label}")
                                        }
                                        CollectionId::Template(id) => format!("home-template/{id}"),
                                    };
                                    div()
                                        .debug_selector({
                                            let selector = selector.clone();
                                            move || selector.clone()
                                        })
                                        .child(
                                            Button::new(
                                                SharedString::from(selector),
                                                format!("{label}  {}", collection.pages.len()),
                                            )
                                            .size(ControlSize::Sm)
                                            .variant(if index == selected {
                                                ButtonVariant::Subtle
                                            } else {
                                                ButtonVariant::Ghost
                                            })
                                            .on_click(
                                                cx.listener(move |view, _, _, cx| {
                                                    view.panes[slot].home_category =
                                                        Some(id.clone());
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                }),
                            ))
                            .child(
                                div()
                                    .id("browse-documents")
                                    .grid()
                                    .grid_cols(if wide {
                                        3
                                    } else if pane_width >= 420. {
                                        2
                                    } else {
                                        1
                                    })
                                    .gap_3()
                                    .children(current_collection.pages.iter().map(|page| {
                                        self.collection_card(slot, vault, page, &wiki_entries, cx)
                                    })),
                            )
                            .when(current_collection.pages.is_empty(), |section| {
                                let message = match current_collection.id {
                                    CollectionId::Builtin(_) => format!(
                                        "No {} in this vault yet.",
                                        current_collection.label.to_lowercase(),
                                    ),
                                    CollectionId::Template(_) => {
                                        "No documents in this collection yet.".to_owned()
                                    }
                                };
                                section.child(div().text_color(colors.fg_muted).child(message))
                            }),
                    ),
            )
            .into_any_element()
    }

    fn activity_row(&self, slot: usize, pane_width: f32, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let today = Local::now().date_naive();
        let activity = self
            .active_vault_history()
            .map(|history| history.activity_summary());
        let streak = activity
            .as_ref()
            .map_or(0, |activity| activity.streak(today));
        let words = activity
            .as_ref()
            .map_or(0, |activity| activity.words_on(today));
        let goal = activity.and_then(|activity| activity.daily_goal);
        let seconds = self.current_vault_millis(cx) / 1_000;
        let minutes = seconds / 60;
        let time = match minutes {
            0 => format!("{seconds} s"),
            1..60 => format!("{minutes} min"),
            _ => format!("{} h {} min", minutes / 60, minutes % 60),
        };
        let day_label = if streak == 1 {
            "1 day".to_owned()
        } else {
            format!("{streak} days")
        };
        let goal = goal.map(u64::from).filter(|goal| *goal > 0);
        let goal_tile = column()
            .id("daily-word-goal")
            .debug_selector(|| "daily-word-goal".into())
            .role(gpui::Role::Button)
            .aria_label(goal.map_or_else(
                || "Set daily word goal".to_owned(),
                |goal| {
                    format!(
                        "{} words left. Edit daily word goal",
                        format_count(goal.saturating_sub(words))
                    )
                },
            ))
            .tab_index(0)
            .min_w_0()
            .p_2()
            .rounded(corner_radius(cx))
            .bg(colors.accent.opacity(0.09))
            .hover(|style| style.bg(colors.active))
            .focus_visible(|style| style.bg(colors.active))
            .cursor_pointer()
            .when_some(goal, |tile, goal| {
                let progress = (words.min(goal) as f32) / goal as f32;
                tile.gap_2()
                    .child(activity_metric(
                        format_count(goal.saturating_sub(words)),
                        "Words left",
                        cx,
                    ))
                    .child(
                        div()
                            .h(px(4.))
                            .rounded(corner_radius(cx))
                            .overflow_hidden()
                            .bg(colors.border)
                            .child(div().h_full().w(gpui::relative(progress)).bg(colors.accent)),
                    )
            })
            .when(goal.is_none(), |tile| {
                tile.justify_center().child(
                    row()
                        .gap_1()
                        .child(icon(IconName::Target, colors.accent))
                        .child("Set daily goal"),
                )
            })
            .on_click(cx.listener(move |view, _, window, cx| {
                view.show_form(slot, Form::DailyGoal, window, cx);
            }));

        div()
            .grid()
            .grid_cols(if pane_width < 310. { 2 } else { 3 })
            .gap_3()
            .border_t_1()
            .border_color(colors.border)
            .pt_2()
            .child(activity_metric(day_label, "Writing streak", cx).py_2())
            .child(activity_metric(time, "Focused time", cx).py_2())
            .child(goal_tile)
    }

    fn resume_card(
        &self,
        slot: usize,
        vault: &Vault,
        recent: &[PathBuf],
        wide: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let path = &recent[0];
        let entry = &vault.entries[path];
        let resume = path.clone();
        column()
            .min_w_0()
            .when(wide, |card| card.w(gpui::relative(0.34)))
            .p_3()
            .gap_1()
            .rounded(corner_radius(cx))
            .bg(colors.surface)
            .child(small_label("Continue writing", colors.fg_muted).px_1())
            .child(
                row()
                    .id("resume-document")
                    .debug_selector(|| "resume-document".into())
                    .role(gpui::Role::Button)
                    .tab_index(0)
                    .min_w_0()
                    .p_1()
                    .gap_2()
                    .rounded(corner_radius(cx))
                    .hover(|style| style.bg(colors.hover))
                    .focus_visible(|style| style.bg(colors.active))
                    .cursor_pointer()
                    .child(home_glyph(entry.kind, cx))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(entry.title.clone()),
                    )
                    .child(icon(IconName::ArrowRight, colors.accent))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.navigate(slot, Page::Document(resume.clone()), window, cx);
                    })),
            )
            .children(recent.iter().skip(1).map(|path| {
                let entry = &vault.entries[path];
                let path = (*path).clone();
                self.pick_row(
                    format!("dashboard-recent/{}", path.display()),
                    entry.title.clone(),
                    kind_icon(entry.kind),
                    None,
                    cx,
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.navigate(slot, Page::Document(path.clone()), window, cx);
                }))
            }))
    }

    fn creation_tile(
        &self,
        slot: usize,
        kind: Kind,
        label: impl Into<SharedString>,
        form: Form,
        compact: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let label = label.into();
        let id = match form {
            Form::New(key @ TemplateKey::Local(_)) => {
                format!("create-template/{}", self.templates.get(key).id).into()
            }
            _ => label.clone(),
        };
        row()
            .id(id.clone())
            .debug_selector(move || id.to_string())
            .role(gpui::Role::Button)
            .tab_index(0)
            .min_w_0()
            .p_2()
            .gap_2()
            .when(compact, |tile| {
                tile.flex_col().justify_center().text_center()
            })
            .rounded(corner_radius(cx))
            .bg(colors.surface)
            .cursor_pointer()
            .hover(|style| style.bg(colors.surface.blend(colors.hover)))
            .focus_visible(|style| style.bg(colors.surface.blend(colors.focus.opacity(0.18))))
            .child(home_glyph(kind, cx))
            .child(div().min_w_0().line_clamp(2).child(label))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.show_form(slot, form, window, cx);
            }))
    }

    fn collection_card(
        &self,
        slot: usize,
        vault: &Vault,
        page: &Page,
        wiki_entries: &BTreeMap<PathBuf, usize>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let (path, title, kind, details) = match page {
            Page::Document(path) => {
                let entry = &vault.entries[path];
                let details = if entry.kind == Kind::Text {
                    format!("{} words", format_count(entry.draft_words as u64))
                } else {
                    entry.kind.label().to_owned()
                };
                (path, entry.title.clone(), entry.kind, details)
            }
            Page::Wiki(path) => {
                let count = wiki_entries.get(path).copied().unwrap_or(0);
                let label = if count == 1 { "entry" } else { "entries" };
                (
                    path,
                    display_name(path),
                    Kind::Wiki,
                    format!("{} {label}", format_count(count as u64)),
                )
            }
            Page::Home => unreachable!(),
        };
        let id = format!("home-card/{}", path.display());
        let target = page.clone();
        let context_target = target.clone();
        let tint = kind_color(kind, colors.accent);
        column()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .role(gpui::Role::Button)
            .tab_index(0)
            .tooltip(Tooltip::text(path.to_string_lossy().into_owned()))
            .min_w_0()
            .min_h(px(104.))
            .px_3()
            .py_2()
            .gap_2()
            .rounded(corner_radius(cx))
            .bg(colors.surface)
            .hover(|style| style.bg(colors.surface.blend(tint.opacity(0.12))))
            .focus_visible(|style| style.bg(colors.surface.blend(colors.focus.opacity(0.18))))
            .cursor_pointer()
            .on_mouse_down(
                gpui::MouseButton::Right,
                cx.listener(move |view, event, window, cx| {
                    let actions = match &context_target {
                        Page::Document(path) => view.document_context_actions(slot, path),
                        Page::Wiki(folder) => Self::wiki_context_actions(slot, folder),
                        Page::Home => return,
                    };
                    view.show_context_actions(event, window, actions, cx);
                }),
            )
            .child(
                row()
                    .justify_between()
                    .child(home_glyph(kind, cx))
                    .child(icon(IconName::ArrowUpRight, colors.fg_muted)),
            )
            .child(
                column()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(colors.fg_muted)
                            .child(details),
                    ),
            )
            .on_click(cx.listener(move |view, _, window, cx| {
                view.navigate(slot, target.clone(), window, cx);
            }))
    }
}

fn section_title(label: &'static str) -> Div {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

fn metric(label: &'static str, count: usize, featured: bool, cx: &App) -> Div {
    let colors = &cx.theme().colors;
    column()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .text_size(px(if featured { 26. } else { 22. }))
                .line_height(px(29.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if featured { colors.accent } else { colors.fg })
                .child(format_count(count as u64)),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(colors.fg_muted)
                .child(label),
        )
}

fn activity_metric(value: String, label: &'static str, cx: &App) -> Div {
    let colors = &cx.theme().colors;
    column()
        .min_w_0()
        .gap_1()
        .child(
            div()
                .text_size(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(value),
        )
        .child(
            div()
                .text_size(px(11.))
                .text_color(colors.fg_muted)
                .child(label),
        )
}

fn format_count(count: u64) -> String {
    let digits = count.to_string();
    let mut formatted = String::new();
    for (index, digit) in digits.bytes().enumerate() {
        if index != 0 && (digits.len() - index).is_multiple_of(3) {
            formatted.push(',');
        }
        formatted.push(char::from(digit));
    }
    formatted
}

fn home_glyph(kind: Kind, cx: &App) -> Div {
    let colors = &cx.theme().colors;
    let tint = kind_color(kind, colors.accent);
    row()
        .size(px(30.))
        .flex_none()
        .justify_center()
        .rounded(corner_radius(cx))
        .bg(tint.opacity(0.16))
        .child(icon(kind_icon(kind), colors.fg))
}

fn kind_color(kind: Kind, mut accent: Hsla) -> Hsla {
    let shift = match kind {
        Kind::Text => 0.45,
        Kind::Manuscript => 0.,
        Kind::Outline => 0.22,
        Kind::Wiki => 0.72,
    };
    accent.h = (accent.h + shift) % 1.;
    accent
}
