use std::{ops::Range, path::Path};

use anyhow::{Context as _, Result, ensure};

use ely_core::{
    buttons::{Button, IconButton},
    forms::{History, Input, InputEvent, TextInput},
    layout::ScrollArea,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize, Radius},
};
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, ParentElement, SharedString, Styled, Window,
    div, prelude::*, px,
};

use super::{
    Form, Page, Workspace,
    edge_surface::{PanelEdge, full_height_edge_surface},
    search::match_rank,
    view::{button, column, display_name, icon, icon_button, row, small_label},
};
use crate::vault::{Kind, Vault, wiki_fact_name, wiki_facts, wiki_root};

impl Workspace {
    pub(super) fn wiki(
        &self,
        slot: usize,
        folder: &Path,
        entry: Option<&Path>,
        vault: &Vault,
        pane_width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let root = wiki_root(folder).expect("folder is within a wiki");
        let colors = &cx.theme().colors;
        let sidebar_right = self.split && slot == 1;
        let compact = pane_width < 520.;
        let hidden = self.panes[slot].wiki_hidden.unwrap_or(compact);
        let default = if compact {
            self.appearance.layout.sidebar_width.min(132.)
        } else if self.split {
            self.appearance.layout.sidebar_width.min(164.)
        } else {
            self.appearance.layout.sidebar_width
        };
        let limit = (pane_width - 170.).clamp(124., 460.);
        let width = self.panes[slot].wiki_width.unwrap_or(default).min(limit);
        let parent = folder.to_owned();
        let trail = folder.strip_prefix(&root).unwrap_or(Path::new(""));
        let top = root.clone();
        let mut breadcrumb = row()
            .h(px(40.))
            .px_3()
            .gap_2()
            .flex_shrink_0()
            .border_b_1()
            .border_color(colors.border)
            .child(
                IconButton::new(
                    ("wiki-tree", slot),
                    if sidebar_right {
                        IconName::PanelRight
                    } else {
                        IconName::PanelLeft
                    },
                )
                .size(ControlSize::Sm)
                .tooltip(if hidden {
                    "Show wiki categories"
                } else {
                    "Hide wiki categories"
                })
                .on_click(cx.listener(move |view, _, _, cx| {
                    view.panes[slot].wiki_hidden = Some(!hidden);
                    cx.notify();
                })),
            )
            .child(button(
                ("wiki-root", slot),
                display_name(&root),
                IconName::Globe,
                cx,
                move |view, window, cx| view.navigate(slot, Page::Wiki(top.clone()), window, cx),
            ));
        let mut path = root.clone();
        for (index, part) in trail.iter().enumerate() {
            path.push(part);
            let category = path.clone();
            breadcrumb = breadcrumb
                .child(icon(IconName::ChevronRight, colors.fg_muted))
                .child(button(
                    ("wiki-ancestor", index),
                    display_name(&category),
                    IconName::Folder,
                    cx,
                    move |view, window, cx| {
                        view.navigate(slot, Page::Wiki(category.clone()), window, cx)
                    },
                ));
        }

        row()
            .id(("wiki-body", slot))
            .when(sidebar_right, |body| body.flex_row_reverse())
            .on_mouse_move(
                cx.listener(move |view, event: &gpui::MouseMoveEvent, _, cx| {
                    let pane = &mut view.panes[slot];
                    if event.pressed_button == Some(MouseButton::Left) {
                        if let Some((origin, start)) = pane.wiki_resize {
                            let delta = f32::from(event.position.x - origin);
                            let width = (start + if sidebar_right { -delta } else { delta })
                                .clamp(124., limit);
                            if pane.wiki_width != Some(width) {
                                pane.wiki_width = Some(width);
                                cx.notify();
                            }
                        }
                    } else {
                        pane.wiki_resize = None;
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |view, _, _, _| view.panes[slot].wiki_resize = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |view, _, _, _| view.panes[slot].wiki_resize = None),
            )
            .items_stretch()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .when(!hidden, |body| {
                let query = self.wiki_search[slot].read(cx).text().trim().to_lowercase();
                body.child(
                    column()
                        .debug_selector(|| "wiki-sidebar".into())
                        .w(px(width))
                        .flex_shrink_0()
                        .min_h_0()
                        .relative()
                        .py_2()
                        .when_else(
                            sidebar_right,
                            |sidebar| sidebar.pl(px(18.)),
                            |sidebar| sidebar.pr(px(18.)),
                        )
                        .child(full_height_edge_surface(
                            if sidebar_right {
                                PanelEdge::Right
                            } else {
                                PanelEdge::Left
                            },
                            cx,
                        ))
                        .child(
                            div().p_3().child(
                                Input::new(&self.wiki_search[slot])
                                    .size(ControlSize::Sm)
                                    .clearable(),
                            ),
                        )
                        .child(
                            ScrollArea::new(("wiki-navigation", slot))
                                .flex_1()
                                .min_h_0()
                                .vertical()
                                .child(
                                    column()
                                        .px_3()
                                        .pb_3()
                                        .gap_1()
                                        .child(div().id(("wiki-overview-context", slot))
                                            .on_mouse_down(MouseButton::Right, cx.listener({
                                                let root = root.clone();
                                                move |view, event, window, cx| {
                                                    let actions = Self::wiki_context_actions(slot, &root);
                                                    view.show_context_actions(event, window, actions, cx);
                                                }
                                            }))
                                            .child(button(
                                            ("wiki-overview", slot),
                                            "Overview",
                                            IconName::Globe,
                                            cx,
                                            {
                                                let root = root.clone();
                                                move |view, window, cx| {
                                                    view.navigate(
                                                        slot,
                                                        Page::Wiki(root.clone()),
                                                        window,
                                                        cx,
                                                    )
                                                }
                                            },
                                        )))
                                        .children(
                                            self.wiki_tree(slot, &root, 0, &query, vault, cx),
                                        ),
                                ),
                        )
                        .child(
                            row()
                                .gap_1()
                                .px_3()
                                .py_2()
                                .child(icon_button(
                                    ("sidebar-entry", slot),
                                    "New entry",
                                    IconName::Plus,
                                    cx,
                                    move |view, window, cx| {
                                        view.show_form(slot, Form::New(Kind::Wiki), window, cx)
                                    },
                                ))
                                .child(icon_button(
                                    ("sidebar-category", slot),
                                    "New category",
                                    IconName::FolderPlus,
                                    cx,
                                    move |view, window, cx| {
                                        view.show_form(slot, Form::NewCategory, window, cx)
                                    },
                                )),
                        )
                        .child(
                            div()
                                .id(("wiki-resize", slot))
                                .debug_selector(|| "wiki-sidebar-divider".to_owned())
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .w(gpui::rems(0.75))
                                .when_else(
                                    sidebar_right,
                                    |handle| {
                                        handle
                                            .left(cx.theme().radius(Radius::Md) - gpui::rems(0.375))
                                    },
                                    |handle| {
                                        handle.right(
                                            cx.theme().radius(Radius::Md) - gpui::rems(0.375),
                                        )
                                    },
                                )
                                .cursor(gpui::CursorStyle::ResizeLeftRight)
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |view, event: &gpui::MouseDownEvent, _, cx| {
                                            view.panes[slot].wiki_resize =
                                                Some((event.position.x, width));
                                            cx.stop_propagation();
                                        },
                                    ),
                                ),
                        ),
                )
            })
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .child(self.pane_header(slot, vault, cx))
                    .child(breadcrumb)
                    .child(if let Some(path) = entry {
                        self.document(slot, path, vault, cx)
                    } else {
                        self.wiki_overview(slot, &parent, vault, cx)
                    }),
            )
            .into_any_element()
    }

    fn wiki_tree(
        &self,
        slot: usize,
        folder: &Path,
        depth: usize,
        query: &str,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let colors = &cx.theme().colors;
        let mut rows = Vec::new();
        let pane = &self.panes[slot];
        let inset = px(8. + depth.min(4) as f32 * 12.);
        for path in vault
            .wiki_folders
            .iter()
            .filter(|path| path.parent() == Some(folder))
        {
            let children = self.wiki_tree(slot, path, depth + 1, query, vault, cx);
            let title = display_name(path);
            if children.is_empty() && match_rank(&title, query).is_none() {
                continue;
            }
            let expanded = !pane.wiki_closed.contains(path) || !query.is_empty();
            let category = path.clone();
            let context_path = path.clone();
            let selected = pane.page == Page::Wiki(path.clone());
            let toggle = path.clone();
            let id = format!("category/{}", path.display());
            rows.push(
                row()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id.clone())
                    .pl(inset)
                    .pr_1()
                    .gap_1()
                    .min_h(px(27.))
                    .rounded(px(5.))
                    .bg(if selected {
                        colors.active
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|style| style.bg(colors.hover))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |view, event, window, cx| {
                        let actions = Self::wiki_context_actions(slot, &context_path);
                        view.show_context_actions(event, window, actions, cx);
                    }))
                    .child(
                        IconButton::new(
                            "toggle-category",
                            if expanded {
                                IconName::ChevronDown
                            } else {
                                IconName::ChevronRight
                            },
                        )
                        .size(ControlSize::Sm)
                        .tooltip(if expanded {
                            "Collapse category"
                        } else {
                            "Expand category"
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            let closed = &mut view.panes[slot].wiki_closed;
                            if !closed.remove(&toggle) {
                                closed.insert(toggle.clone());
                            }
                            cx.stop_propagation();
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .id("open-category")
                            .cursor_pointer()
                            .flex_1()
                            .min_w_0()
                            .child(title)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.navigate(slot, Page::Wiki(category.clone()), window, cx)
                            })),
                    )
                    .into_any_element(),
            );
            if expanded {
                rows.extend(children);
            }
        }
        for (path, entry) in vault
            .entries
            .iter()
            .filter(|(path, _)| path.parent() == Some(folder))
        {
            if !query.is_empty()
                && match_rank(&entry.title, query).is_none()
                && !vault
                    .aliases(path)
                    .any(|alias| match_rank(&alias, query).is_some())
                && !vault
                    .tags(path)
                    .iter()
                    .any(|tag| match_rank(tag, query.trim_start_matches('#')).is_some())
            {
                continue;
            }
            let to_open = path.clone();
            let context_path = path.clone();
            let selected = pane.document() == Some(path);
            let id = format!("entry/{}", path.display());
            rows.push(
                row()
                    .id(SharedString::from(id.clone()))
                    .debug_selector(move || id.clone())
                    .pl(inset + px(9.))
                    .pr_2()
                    .min_h(px(28.))
                    .gap_2()
                    .cursor_pointer()
                    .rounded(px(5.))
                    .bg(if selected {
                        colors.active
                    } else {
                        gpui::transparent_black()
                    })
                    .hover(|style| style.bg(colors.hover))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |view, event, window, cx| {
                        let actions = view.document_context_actions(slot, &context_path);
                        view.show_context_actions(event, window, actions, cx);
                    }))
                    .child(icon(
                        IconName::FileText,
                        if selected {
                            colors.accent
                        } else {
                            colors.fg_muted
                        },
                    ))
                    .child(div().min_w_0().flex_1().child(entry.title.clone()))
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.open_document(slot, to_open.clone(), window, cx)
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    fn wiki_overview(
        &self,
        slot: usize,
        folder: &Path,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = &cx.theme().colors;
        let categories: Vec<_> = vault
            .wiki_folders
            .iter()
            .filter(|path| path.parent() == Some(folder))
            .collect();
        let entries: Vec<_> = vault
            .entries
            .keys()
            .filter(|path| path.parent() == Some(folder))
            .collect();
        let total = vault
            .entries
            .keys()
            .filter(|path| path.starts_with(folder))
            .count();

        let category = vault.wiki_category(folder).cloned().unwrap_or_default();
        let writing = &self.appearance.typography;
        let here = folder.to_owned();
        ScrollArea::new(("wiki-overview-scroll", slot))
            .vertical()
            .track_scroll(&self.panes[slot].scroll)
            .flex_1()
            .min_h_0()
            .child(
                column()
                    .w_full()
                    .max_w(px(672.))
                    .mx_auto()
                    .px_5()
                    .pt(px(40.))
                    .pb_6()
                    .gap_5()
                    .child(
                        column()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(writing.writing_size * 1.8))
                                    .line_height(gpui::relative(1.25))
                                    .child(display_name(folder)),
                            )
                            .child(div().text_color(colors.fg_muted).child(format!(
                                "{total} {}",
                                if total == 1 { "entry" } else { "entries" }
                            ))),
                    )
                    .child(
                        self.wiki_editable_text(
                            slot,
                            Form::CategoryDescription,
                            if category.description.is_empty() {
                                "Add a description".to_owned()
                            } else {
                                category.description
                            },
                            cx,
                        )
                        .text_size(px(writing.writing_size))
                        .line_height(px(writing.line_height))
                        .text_color(colors.fg_muted),
                    )
                    .child(
                        row()
                            .gap_2()
                            .flex_wrap()
                            .child(small_label("Facts for entries here", colors.fg_muted))
                            .children(category.facts.into_iter().enumerate().map(
                                |(index, fact)| {
                                    let folder = here.clone();
                                    row()
                                        .gap_1()
                                        .px_2()
                                        .rounded(px(5.))
                                        .bg(colors.surface)
                                        .child(fact)
                                        .child(icon_button(
                                            ("remove-category-fact", index),
                                            "Remove default fact",
                                            IconName::X,
                                            cx,
                                            move |view, _, cx| {
                                                view.remove_category_fact(&folder, index, cx)
                                            },
                                        ))
                                },
                            ))
                            .child(self.wiki_add_field(slot, Form::CategoryFact, "Add fact", cx)),
                    )
                    .when(!categories.is_empty(), |body| {
                        body.child(
                            column()
                                .gap_2()
                                .child(small_label("Categories", colors.fg_muted))
                                .child(column().rounded(px(5.)).children(categories.iter().map(
                                    |path| {
                                        let count = vault
                                            .entries
                                            .keys()
                                            .filter(|entry| entry.starts_with(path))
                                            .count();
                                        let category = (*path).clone();
                                        let context_path = category.clone();
                                        let description = vault
                                            .wiki_category(path)
                                            .map(|metadata| metadata.description.trim())
                                            .filter(|description| !description.is_empty());
                                        row()
                                            .id(SharedString::from(format!(
                                                "category-card/{}",
                                                path.display()
                                            )))
                                            .gap_3()
                                            .px_3()
                                            .py_3()
                                            .cursor_pointer()
                                            .hover(|style| style.bg(colors.hover))
                                            .on_mouse_down(MouseButton::Right, cx.listener(move |view, event, window, cx| {
                                                let actions = Self::wiki_context_actions(slot, &context_path);
                                                view.show_context_actions(event, window, actions, cx);
                                            }))
                                            .child(icon(IconName::Folder, colors.accent))
                                            .child(
                                                column()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap_1()
                                                    .child(
                                                        div().truncate().child(display_name(path)),
                                                    )
                                                    .children(description.map(|description| {
                                                        let paragraph_end = description
                                                            .split_inclusive('\n')
                                                            .take_while(|line| {
                                                                !line.trim().is_empty()
                                                            })
                                                            .map(str::len)
                                                            .sum();
                                                        div()
                                                            .debug_selector(|| {
                                                                "wiki-category-description".into()
                                                            })
                                                            .text_size(px(12.))
                                                            .line_height(px(17.))
                                                            .text_color(colors.fg_muted)
                                                            .child(
                                                                description[..paragraph_end]
                                                                    .trim_end()
                                                                    .to_owned(),
                                                            )
                                                    })),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.))
                                                    .text_color(colors.fg_muted)
                                                    .child(format!(
                                                        "{count} {}",
                                                        if count == 1 {
                                                            "entry"
                                                        } else {
                                                            "entries"
                                                        }
                                                    )),
                                            )
                                            .child(icon(IconName::ChevronRight, colors.fg_muted))
                                            .on_click(cx.listener(move |view, _, window, cx| {
                                                view.navigate(
                                                    slot,
                                                    Page::Wiki(category.clone()),
                                                    window,
                                                    cx,
                                                )
                                            }))
                                    },
                                ))),
                        )
                    })
                    .when(!entries.is_empty(), |body| {
                        body.child(
                            column()
                                .gap_2()
                                .child(small_label("Entries", colors.fg_muted))
                                .children(entries.iter().map(|path| {
                                    self.document_row(slot, path, "wiki-overview-entry", cx)
                                })),
                        )
                    })
                    .child(
                        row()
                            .gap_2()
                            .flex_wrap()
                            .child(
                                Button::new(("new-wiki-entry", slot), "New entry")
                                    .size(ControlSize::Sm)
                                    .icon(IconName::Plus)
                                    .on_click(cx.listener(move |view, _, window, cx| {
                                        view.show_form(slot, Form::New(Kind::Wiki), window, cx)
                                    })),
                            )
                            .child(icon_button(
                                ("new-wiki-category", slot),
                                "New category",
                                IconName::FolderPlus,
                                cx,
                                move |view, window, cx| {
                                    view.show_form(slot, Form::NewCategory, window, cx)
                                },
                            )),
                    ),
            )
            .into_any_element()
    }
}

impl Workspace {
    pub(super) fn save_category_description(
        &mut self,
        slot: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        let text = self.form_input.read(cx).text().to_owned();
        match self.submit_wiki_field(slot, Form::CategoryDescription, &text, cx) {
            Ok(()) => {
                self.form_error = None;
                true
            }
            Err(error) => {
                self.set_status(error, cx);
                false
            }
        }
    }

    pub(super) fn submit_wiki_field(
        &mut self,
        slot: usize,
        form: Form,
        input: &str,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if matches!(form, Form::CategoryDescription | Form::CategoryFact) {
            let folder = self
                .wiki_context(slot)
                .context("Open a wiki category")?
                .0
                .to_owned();
            let vault = self.vault.as_mut().unwrap();
            let mut category = vault.wiki_category(&folder).cloned().unwrap_or_default();
            let mut word_delta = 0;
            if form == Form::CategoryDescription {
                if category.description == input {
                    return Ok(());
                }
                word_delta = super::activity::writing_words(input)
                    - super::activity::writing_words(&category.description);
                category.description = input.to_owned();
            } else {
                let name = wiki_fact_name(input)?;
                ensure!(
                    !category
                        .facts
                        .iter()
                        .any(|fact| fact.eq_ignore_ascii_case(name)),
                    "That fact already exists"
                );
                category.facts.push(name.to_owned());
            }
            vault.save_wiki_category(&folder, category)?;
            self.record_vault_work(word_delta, cx);
            return Ok(());
        }
        let path = self.panes[slot]
            .document()
            .context("Open a wiki entry")?
            .to_owned();
        ensure!(self.save_pane(slot, cx), "Save pending edits first");
        let vault = self.vault.as_mut().unwrap();
        match form {
            Form::WikiTags => vault.set_metadata(&path, false, input)?,
            Form::WikiAlias(index) => {
                ensure!(
                    !input.is_empty() && !input.contains(','),
                    "Enter one alias at a time"
                );
                let mut aliases: Vec<_> = vault.aliases(&path).collect();
                ensure!(
                    !aliases
                        .iter()
                        .enumerate()
                        .any(|(position, alias)| Some(position) != index
                            && alias.eq_ignore_ascii_case(input)),
                    "That alias already exists"
                );
                if let Some(index) = index {
                    *aliases.get_mut(index).context("The alias has changed")? = input.to_owned();
                } else {
                    aliases.push(input.to_owned());
                }
                vault.set_metadata(&path, true, &aliases.join(", "))?;
            }
            Form::WikiFact(index) => vault.set_wiki_fact(&path, index, Some(input))?,
            _ => unreachable!(),
        }
        self.sync_renamed_editor(&path, cx);
        Ok(())
    }

    fn remove_category_fact(&mut self, folder: &Path, index: usize, cx: &mut Context<Self>) {
        let vault = self.vault.as_mut().unwrap();
        let Some(mut category) = vault.wiki_category(folder).cloned() else {
            return;
        };
        if index < category.facts.len() {
            category.facts.remove(index);
            if let Err(error) = vault.save_wiki_category(folder, category) {
                self.set_status(error, cx);
            }
            cx.notify();
        }
    }

    fn remove_wiki_field(
        &mut self,
        slot: usize,
        index: usize,
        alias: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.panes[slot].document().map(Path::to_owned) else {
            return;
        };
        if !self.save_pane(slot, cx) {
            return;
        }
        let vault = self.vault.as_mut().unwrap();
        let result = if alias {
            let mut aliases: Vec<_> = vault.aliases(&path).collect();
            if index >= aliases.len() {
                return;
            }
            aliases.remove(index);
            vault.set_metadata(&path, true, &aliases.join(", "))
        } else {
            vault.set_wiki_fact(&path, Some(index), None)
        };
        match result {
            Ok(()) => self.sync_renamed_editor(&path, cx),
            Err(error) => self.set_status(error, cx),
        }
        cx.notify();
    }

    pub(super) fn wiki_metadata(
        &self,
        slot: usize,
        path: &Path,
        vault: &Vault,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let colors = &cx.theme().colors;
        let facts = wiki_facts(&vault.entries[path].text);
        let writing = &self.appearance.typography;
        row()
            .items_start()
            .flex_wrap()
            .gap_4()
            .child(
                column()
                    .flex_1()
                    .min_w(px(174.))
                    .max_w_full()
                    .gap_2()
                    .child(
                        div()
                            .text_size(px(writing.writing_size * 1.6))
                            .line_height(gpui::relative(1.25))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(vault.entries[path].title.clone()),
                    )
                    .child(
                        row()
                            .flex_wrap()
                            .gap_1()
                            .child(small_label("Also known as", colors.fg_muted))
                            .children(vault.aliases(path).enumerate().map(|(index, alias)| {
                                row()
                                    .gap_1()
                                    .px_2()
                                    .rounded(px(7.))
                                    .bg(colors.surface)
                                    .child(self.wiki_editable_text(
                                        slot,
                                        Form::WikiAlias(Some(index)),
                                        alias,
                                        cx,
                                    ))
                                    .child(icon_button(
                                        ("remove-alias", index),
                                        "Remove alias",
                                        IconName::X,
                                        cx,
                                        move |view, _, cx| {
                                            view.remove_wiki_field(slot, index, true, cx)
                                        },
                                    ))
                            }))
                            .child(self.wiki_add_field(
                                slot,
                                Form::WikiAlias(None),
                                "Add alias",
                                cx,
                            )),
                    )
                    .child(if self.form == Some((slot, Form::WikiTags)) {
                        self.wiki_inline_input(slot, Form::WikiTags, cx)
                            .into_any_element()
                    } else {
                        let tags = vault.tags(path);
                        if tags.is_empty() {
                            self.wiki_add_field(slot, Form::WikiTags, "Add tags", cx)
                                .into_any_element()
                        } else {
                            row()
                                .id("edit-wiki-tags-inline")
                                .flex_wrap()
                                .gap_2()
                                .cursor_text()
                                .children(
                                    tags.into_iter()
                                        .map(|tag| small_label(format!("#{tag}"), colors.fg_muted)),
                                )
                                .on_click(cx.listener(
                                    move |view, event: &gpui::ClickEvent, window, cx| {
                                        if event.click_count() == 2 {
                                            view.show_form(slot, Form::WikiTags, window, cx);
                                        }
                                    },
                                ))
                                .into_any_element()
                        }
                    }),
            )
            .child(
                column()
                    .w(px(265.))
                    .max_w_full()
                    .flex_shrink_0()
                    .p_2()
                    .bg(colors.surface)
                    .rounded(px(5.))
                    .children(facts.into_iter().enumerate().map(|(index, fact)| {
                        let target = vault.wiki_fact_target(path, fact.value);
                        row()
                            .id(("wiki-fact", index))
                            .group("wiki-fact")
                            .items_start()
                            .gap_1()
                            .border_b_1()
                            .border_color(colors.border)
                            .py_1()
                            .child(
                                div()
                                    .w(px(82.))
                                    .flex_shrink_0()
                                    .text_color(colors.fg_muted)
                                    .child(fact.name.to_owned()),
                            )
                            .child(
                                self.wiki_editable_text(
                                    slot,
                                    Form::WikiFact(Some(index)),
                                    if fact.value.is_empty() {
                                        "Set value".to_owned()
                                    } else {
                                        fact.value.to_owned()
                                    },
                                    cx,
                                )
                                .flex_1()
                                .min_w_0(),
                            )
                            .children(target.map(|target| {
                                icon_button(
                                    "fact-link",
                                    "Open linked wiki entry",
                                    IconName::ArrowUpRight,
                                    cx,
                                    move |view, window, cx| {
                                        view.open_link(
                                            slot,
                                            target.clone(),
                                            window.modifiers().secondary(cx),
                                            window,
                                            cx,
                                        )
                                    },
                                )
                            }))
                            .child(
                                div()
                                    .opacity(0.)
                                    .group_hover("wiki-fact", |style| style.opacity(1.))
                                    .child(icon_button(
                                        "remove-fact",
                                        "Remove fact",
                                        IconName::X,
                                        cx,
                                        move |view, _, cx| {
                                            view.remove_wiki_field(slot, index, false, cx)
                                        },
                                    )),
                            )
                    }))
                    .child(self.wiki_add_field(slot, Form::WikiFact(None), "Add fact", cx)),
            )
    }

    fn wiki_inline_input(
        &self,
        slot: usize,
        form: Form,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id("wiki-inline-field")
            .debug_selector(|| "wiki-inline-field".to_owned())
            .min_w_0()
            .child(self.form_input.clone())
            .on_mouse_down_out(cx.listener(move |view, _, window, cx| {
                if view.form == Some((slot, form))
                    && (form != Form::CategoryDescription
                        || view.save_category_description(slot, cx))
                {
                    view.close_form(window, cx);
                }
            }))
    }

    fn wiki_editable_text(
        &self,
        slot: usize,
        form: Form,
        label: String,
        cx: &Context<Self>,
    ) -> gpui::Div {
        if self.form == Some((slot, form)) {
            return div()
                .w_full()
                .min_w_0()
                .when(matches!(form, Form::WikiAlias(Some(_))), |field| {
                    field.w(px(150.)).max_w_full()
                })
                .child(self.wiki_inline_input(slot, form, cx));
        }
        let direct_click = matches!(form, Form::WikiFact(_) | Form::CategoryDescription);
        div().child(
            div()
                .id(format!("wiki-editable-{form:?}"))
                .debug_selector(move || format!("wiki-editable-{form:?}"))
                .cursor_text()
                .child(label)
                .on_click(
                    cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                        if direct_click || event.click_count() == 2 {
                            view.show_form(slot, form, window, cx);
                        }
                    }),
                ),
        )
    }

    fn wiki_add_field(
        &self,
        slot: usize,
        form: Form,
        label: &'static str,
        cx: &Context<Self>,
    ) -> gpui::Div {
        if self.form == Some((slot, form)) {
            return div()
                .w_full()
                .min_w_0()
                .child(self.wiki_inline_input(slot, form, cx));
        }
        div().child(button(
            format!("wiki-add-{form:?}"),
            label,
            IconName::Plus,
            cx,
            move |view, window, cx| view.show_form(slot, form, window, cx),
        ))
    }
}

pub(super) struct WikiDraft {
    pub(super) saved_source: String,
    pub(super) history: History<WikiRevision>,
}

impl WikiDraft {
    pub(super) fn new(saved_source: String) -> Self {
        Self {
            saved_source,
            history: History::default(),
        }
    }
}

pub(super) struct WikiRevision {
    source: String,
    selection: Range<usize>,
}

pub(super) struct WikiBlock {
    pub(super) input: gpui::Entity<TextInput>,
    range: Range<usize>,
    written: String,
    separator: &'static str,
    heading: Option<u8>,
    _changes: gpui::Subscription,
}

impl WikiBlock {
    pub(super) fn cursor(&self, cx: &gpui::App) -> usize {
        let offset = self.input.read(cx).cursor();
        self.document_selection(offset..offset).start
    }

    pub(super) fn matches(&self, source: &str) -> bool {
        source.get(self.range.clone()) == Some(self.written.as_str())
    }

    fn document_selection(&self, selection: Range<usize>) -> Range<usize> {
        let start = self.range.start + self.written.len().min(self.separator.len());
        start + selection.start..start + selection.end
    }

    fn restore(&mut self, source: &str, revision: &WikiRevision) -> Option<(String, Range<usize>)> {
        // Keep the field open only when the change belongs to this block.
        if !self.matches(source) {
            return None;
        }
        let replacement = revision
            .source
            .strip_prefix(&source[..self.range.start])?
            .strip_suffix(&source[self.range.end..])?;
        let text = if replacement.is_empty() {
            ""
        } else {
            replacement.strip_prefix(self.separator)?
        };
        let start = self.range.start + replacement.len().min(self.separator.len());
        let selection = revision.selection.start.checked_sub(start)?
            ..revision.selection.end.checked_sub(start)?;
        if selection.end > text.len() {
            return None;
        }
        self.range.end = self.range.start + replacement.len();
        self.written = replacement.to_owned();
        Some((text.to_owned(), selection))
    }
}

impl Workspace {
    pub(super) fn close_wiki_block(&mut self, slot: usize, cx: &mut Context<Self>) -> bool {
        let pane = &mut self.panes[slot];
        if let Some(block) = pane.wiki_block.take() {
            pane.wiki_caret = Some(block.cursor(cx));
            self.clear_hover(slot);
            cx.notify();
            true
        } else {
            false
        }
    }

    pub(super) fn resume_wiki_block(
        &mut self,
        slot: usize,
        offset: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use super::documents::body_without_title;
        use ely_documents::{markdown_tree, mdast::Node};

        let Some(editor) = self.panes[slot].editor() else {
            return;
        };
        let source = editor.input.read(cx).text();
        let offset = source.floor_char_boundary(offset.min(source.len()));
        let title = &self.vault.as_ref().unwrap().entries[&editor.path].title;
        let heading = crate::vault::wiki_title(source).unwrap_or_else(|| title.clone());
        let start = source.len() - body_without_title(source, &[title, &heading]).len();
        let tree = markdown_tree(&source[start..]);
        let mut blocks = tree
            .children()
            .into_iter()
            .flatten()
            .filter(|node| !matches!(node, Node::Definition(_)));
        let range = blocks
            .find(|node| start + node.position().end >= offset)
            .map(|node| start + node.position().start..start + node.position().end);
        if let Some(range) = range {
            let caret = offset.saturating_sub(range.start);
            self.edit_wiki_block(slot, range, false, Some(caret), window, cx);
        } else {
            let end = source.len();
            self.edit_wiki_block(slot, end..end, true, None, window, cx);
        }
    }

    pub(super) fn wiki_body_editor(
        &self,
        slot: usize,
        path: &Path,
        source: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        use super::documents::{
            READING_LINE_SPACING, ReadingMode, body_without_title, reveal_caret,
        };
        use ely_documents::{markdown_tree, mdast::Node};

        let entry = &self.vault.as_ref().unwrap().entries[path];
        let heading = crate::vault::wiki_title(source).unwrap_or_else(|| entry.title.clone());
        let start = source.len() - body_without_title(source, &[&entry.title, &heading]).len();
        let tree = markdown_tree(&source[start..]);
        let definitions: String = tree
            .children()
            .into_iter()
            .flatten()
            .filter(|node| matches!(node, Node::Definition(_)))
            .map(|node| {
                format!(
                    "\n\n{}",
                    &source[start + node.position().start..start + node.position().end]
                )
            })
            .collect();
        let active = self.panes[slot]
            .wiki_block
            .as_ref()
            .filter(|block| block.matches(source));
        let writing = &self.appearance.typography;
        let body_size = px(writing.writing_size);
        let mut layout = column()
            .min_w_0()
            .gap_3()
            .text_size(body_size)
            .line_height(body_size * READING_LINE_SPACING);
        let render_range = |range: std::ops::Range<usize>| {
            let raw = &source[range.clone()];
            let tree = markdown_tree(raw);
            tree.children()
                .into_iter()
                .flatten()
                .filter(|node| !matches!(node, Node::Definition(_)))
                .map(|node| {
                    let span =
                        (range.start + node.position().start)..(range.start + node.position().end);
                    let rendered = format!("{}{}", &source[span.clone()], definitions);
                    let page = path.to_owned();
                    let mode = ReadingMode::WikiBlock(span.clone());
                    div()
                        .id(("wiki-body-block", span.start))
                        .debug_selector(|| "wiki-rendered-block".to_owned())
                        .cursor_text()
                        .on_click(
                            cx.listener(move |view, event: &gpui::ClickEvent, window, cx| {
                                if !event.modifiers().modified()
                                    && view.panes[slot].document() == Some(page.as_path())
                                {
                                    view.edit_wiki_block(
                                        slot,
                                        span.clone(),
                                        false,
                                        Some(0),
                                        window,
                                        cx,
                                    );
                                    if let Some(block) = &view.panes[slot].wiki_block {
                                        let input = block.input.downgrade();
                                        let position = event.position();
                                        window.on_next_frame(move |window, cx| {
                                            if let Some(input) = input.upgrade() {
                                                input.update(cx, |input, cx| {
                                                    if input.focus().is_focused(window) {
                                                        let caret =
                                                            input.offset_for_point(position);
                                                        input.select(caret..caret, cx);
                                                    }
                                                });
                                            }
                                        });
                                    }
                                }
                            }),
                        )
                        .child(self.reading_view(slot, path, &rendered, mode, cx))
                })
                .collect::<Vec<_>>()
        };
        if let Some(block) = active {
            let scroll = self.panes[slot].scroll.clone();
            let padding = self.panes[slot].writing_padding.clone();
            let input = block.input.clone();
            let reveal = self.panes[slot].editor().unwrap().reveal.clone();
            layout = layout.children(render_range(
                start.min(block.range.start)..block.range.start,
            ));
            layout = layout.child(
                div()
                    .debug_selector(|| "wiki-source-block".to_owned())
                    .when_some(block.heading, |field, level| {
                        // Match the heading scale and leading used by Ely's MarkdownRenderer.
                        let scale = super::references::heading_scale(level);
                        field
                            .pt(self.reading_rem(cx) * 0.5)
                            .text_size(body_size * scale)
                            .line_height(gpui::relative(1.3))
                            .font_weight(gpui::FontWeight::BOLD)
                    })
                    .relative()
                    .child(self.reference_input(slot, path, &block.input, cx))
                    .child(
                        gpui::canvas(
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
                    ),
            );
            layout = layout.children(render_range(block.range.end..source.len()));
        } else {
            layout = layout.children(render_range(start..source.len()));
        }

        if active.is_none_or(|block| block.range.end < source.len()) {
            let end = source.len();
            layout = layout.child(
                div()
                    .id("append-wiki-block")
                    .cursor_text()
                    .min_h(px(24.))
                    .child(if source[start..].trim().is_empty() {
                        "Start writing…"
                    } else {
                        ""
                    })
                    .text_color(cx.theme().colors.fg_muted)
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.edit_wiki_block(slot, end..end, true, None, window, cx);
                    })),
            );
        }
        layout.into_any_element()
    }

    pub(super) fn edit_wiki_block(
        &mut self,
        slot: usize,
        range: Range<usize>,
        append: bool,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.panes[slot].editor() else {
            return;
        };
        let source = editor.input.read(cx).text();
        let Some(written) = source.get(range.clone()).map(str::to_owned) else {
            return;
        };
        let heading =
            ely_documents::markdown_tree(&written)
                .children()
                .and_then(|nodes| match nodes.first() {
                    Some(ely_documents::mdast::Node::Heading(heading)) => Some(heading.depth),
                    _ => None,
                });
        let separator = if !append || source.is_empty() || source.ends_with("\n\n") {
            ""
        } else if source.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        };
        let input = cx.new(|cx| {
            let mut field = TextInput::new(window, cx)
                .label("Wiki Markdown block")
                .multi_line(1, usize::MAX)
                .highlighter(super::live::source_highlights);
            field.set_text(&written, cx);
            if let Some(caret) = caret {
                let caret = written.floor_char_boundary(caret.min(written.len()));
                field.select(caret..caret, cx);
            }
            field
        });
        let changes = cx.subscribe(&input, move |view, input, event, cx| {
            let Some(slot) = view.panes.iter().position(|pane| {
                pane.wiki_block
                    .as_ref()
                    .is_some_and(|block| block.input == input)
            }) else {
                return;
            };
            match event {
                InputEvent::Changed => view.write_wiki_block(slot, cx),
                InputEvent::Blur if view.form.is_none_or(|(owner, _)| owner != slot) => {
                    view.close_wiki_block(slot, cx);
                }
                InputEvent::Focus => view.active = slot,
                _ => {}
            }
        });
        window.focus(&input.read(cx).focus().clone(), cx);
        self.clear_hover(slot);
        self.panes[slot].wiki_block = Some(WikiBlock {
            input,
            range,
            written,
            separator,
            heading,
            _changes: changes,
        });
        self.active = slot;
        cx.notify();
    }

    fn write_wiki_block(&mut self, slot: usize, cx: &mut Context<Self>) {
        let pane = &mut self.panes[slot];
        let Some(editor) = pane
            .selected_editor
            .as_ref()
            .and_then(|path| pane.editors.get_mut(path))
        else {
            return;
        };
        let Some(wiki) = &mut editor.wiki else { return };
        let document = editor.input.clone();
        let Some(block) = &mut pane.wiki_block else {
            return;
        };
        if !block.matches(document.read(cx).text()) {
            self.set_status(
                anyhow::anyhow!("The wiki text changed while this block was open"),
                cx,
            );
            return;
        }
        let field = block.input.read(cx);
        let text = field.text();
        let written = if text.is_empty() {
            String::new()
        } else {
            format!("{}{text}", block.separator)
        };
        if written == block.written {
            return;
        }
        let mut source = document.read(cx).text().to_owned();
        let selection = block.document_selection(field.edited_from());
        let after = field.selection();
        let end = block.range.start + written.len();
        let previous = WikiRevision {
            source: source.clone(),
            selection,
        };
        source.replace_range(block.range.clone(), &written);
        // Keep history at the article level so changing blocks does not lose it.
        // Each committed input change becomes one step, including paste and IME commits.
        wiki.history.record(previous, false);
        block.range.end = end;
        block.written = written;
        let selection = block.document_selection(after);
        document.update(cx, |input, cx| {
            input.set_text(source, cx);
            input.select(selection, cx);
        });
        self.clear_hover(slot);
        cx.notify();
    }

    pub(super) fn step_wiki_history(
        &mut self,
        slot: usize,
        redo: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let pane = &mut self.panes[slot];
        let Some(editor) = pane
            .selected_editor
            .as_ref()
            .and_then(|path| pane.editors.get_mut(path))
        else {
            return false;
        };
        let Some(wiki) = &mut editor.wiki else {
            return false;
        };
        let document = editor.input.clone();
        let field = document.read(cx);
        let current = WikiRevision {
            source: field.text().to_owned(),
            selection: pane.wiki_block.as_ref().map_or_else(
                || field.selection(),
                |block| block.document_selection(block.input.read(cx).selection()),
            ),
        };
        let old_source = field.text();
        let revision = if redo {
            wiki.history.redo(current)
        } else {
            wiki.history.undo(current)
        };
        let Some(revision) = revision else {
            return true;
        };
        let active = pane.wiki_block.take().and_then(|mut block| {
            let (text, selection) = block.restore(old_source, &revision)?;
            Some((block, text, selection))
        });
        if let Some((block, text, selection)) = active {
            block.input.update(cx, |input, cx| {
                input.set_text(text, cx);
                input.select(selection, cx);
            });
            pane.wiki_block = Some(block);
        }
        pane.wiki_caret = Some(revision.selection.end);
        document.update(cx, |input, cx| {
            input.set_text(revision.source, cx);
            input.select(revision.selection, cx);
        });
        let focus_document = pane.wiki_block.is_none();
        self.clear_hover(slot);
        if focus_document {
            self.focus_pane(slot, window, cx);
        }
        cx.notify();
        true
    }
}
