use std::path::PathBuf;

use ely_core::{
    buttons::{ButtonVariant, IconButton},
    primitives::{FocusScope, IconName, Tooltip},
    theme::{ActiveTheme, ControlSize},
};
use gpui::{
    ClickEvent, Context, Div, FocusHandle, Keystroke, MouseButton, ParentElement, Role,
    ScrollHandle, SharedString, Styled, Window, div, prelude::*, px,
};

use crate::config::corner_radius;

use super::{
    Form, Workspace,
    search::match_rank,
    view::{
        Field, TOOLBAR_HEIGHT, column, icon, kind_icon, row, toolbar_panel, toolbar_panel_overlay,
    },
};
use crate::{templates::TemplateKey, vault::Kind};

pub(super) struct CommandPanel {
    focus: FocusHandle,
    selected: usize,
    scroll: ScrollHandle,
}

impl CommandPanel {
    pub(super) fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            selected: 0,
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.selected = 0;
        self.scroll.set_offset(Default::default());
    }
}

#[derive(Clone)]
enum Target {
    Document(PathBuf),
    Form(Form),
    Browse,
    Save,
    Refresh,
    VaultHome,
    Library,
    ToggleSplit,
    SwapPanes,
    History { forward: bool },
    Rename,
    NewFolder,
    MoveDocument,
    ApplyOutlineOrder,
    ImportOutlineChapters,
    SplitChapter,
}

struct CommandRow {
    id: SharedString,
    label: SharedString,
    detail: Option<SharedString>,
    icon: IconName,
    target: Target,
}

impl Workspace {
    pub(super) fn toggle_command_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.form, Some((_, Form::Commands))) {
            self.close_form(window, cx);
        } else {
            self.show_form(self.active, Form::Commands, window, cx);
        }
    }

    fn command_results(&self, slot: usize, input: &str) -> Vec<CommandRow> {
        let input = input.trim_start();
        let command_query = input.strip_prefix('>');
        let query = command_query.unwrap_or(input).trim().to_lowercase();
        let mut results = Vec::new();
        if let Some(vault) = &self.vault
            && command_query.is_none()
        {
            results.extend(vault.entries.iter().filter_map(|(path, entry)| {
                if vault.exported_copies.contains(path) {
                    return None;
                }
                let display = path.to_string_lossy();
                let rank = match_rank(&entry.title, &query)
                    .map(|rank| (rank, 0))
                    .into_iter()
                    .chain(match_rank(&display, &query).map(|rank| (rank, 1)))
                    .min()?;
                Some((
                    rank,
                    CommandRow {
                        id: format!("command-file/{display}").into(),
                        label: entry.title.clone().into(),
                        detail: Some(display.into_owned().into()),
                        icon: kind_icon(entry.kind),
                        target: Target::Document(path.clone()),
                    },
                ))
            }));
        }

        let mut add = |label: &str, icon, target| {
            if let Some(rank) = match_rank(label, &query) {
                let template = match target {
                    Target::Form(Form::New(key @ TemplateKey::Local(_))) => {
                        Some(self.templates.get(key))
                    }
                    _ => None,
                };
                results.push((
                    (rank, 0),
                    CommandRow {
                        id: template
                            .map_or_else(
                                || format!("command/{label}"),
                                |template| format!("command-template/{}", template.id),
                            )
                            .into(),
                        label: label.to_owned().into(),
                        detail: template.map(|template| template.id.to_string().into()),
                        icon,
                        target,
                    },
                ));
            }
        };
        let pane = &self.panes[slot];
        add("Open vault folder", IconName::FolderOpen, Target::Browse);
        add(
            "Open vault by path",
            IconName::Folder,
            Target::Form(Form::Folder),
        );
        add(
            "New vault",
            IconName::FolderPlus,
            Target::Form(Form::NewVault),
        );
        add("Settings", IconName::Settings, Target::Form(Form::Settings));
        if let Some(vault) = &self.vault {
            add("Save changes", IconName::Save, Target::Save);
            add(
                "Browse files",
                IconName::FolderOpen,
                Target::Form(Form::Files),
            );

            add(
                "Refresh vault from disk",
                IconName::RotateCw,
                Target::Refresh,
            );
            add("Go to vault home", IconName::Folder, Target::VaultHome);
            add("Return to library", IconName::Library, Target::Library);
            add(
                if self.split {
                    "Switch to single pane"
                } else {
                    "Split view"
                },
                IconName::Columns2,
                Target::ToggleSplit,
            );
            if self.split {
                add("Swap panes", IconName::Repeat, Target::SwapPanes);
            }
            if !pane.history.is_empty() {
                add(
                    "Go back",
                    IconName::ArrowLeft,
                    Target::History { forward: false },
                );
            }
            if !pane.forward.is_empty() {
                add(
                    "Go forward",
                    IconName::ArrowRight,
                    Target::History { forward: true },
                );
            }
            for (key, template) in self.templates.iter() {
                add(
                    &template.action_label("New"),
                    kind_icon(template.view.kind()),
                    Target::Form(Form::New(key)),
                );
            }
            add("New wiki", IconName::Globe, Target::Form(Form::NewWiki));
            add("New folder", IconName::FolderPlus, Target::NewFolder);
            if self.wiki_context(slot).is_some() {
                add(
                    "New wiki category",
                    IconName::FolderPlus,
                    Target::Form(Form::NewCategory),
                );
            }
            if pane.writing_input().is_some() {
                add(
                    "Insert link",
                    IconName::Link,
                    Target::Form(Form::InsertLink),
                );
            }
            if let Some(path) = pane.document() {
                add("Rename document", IconName::Pencil, Target::Rename);
                if !vault.is_export(path) {
                    add(
                        "Move file to folder",
                        IconName::Folder,
                        Target::MoveDocument,
                    );
                }
                match vault.entries[path].kind {
                    Kind::Manuscript => {
                        add(
                            "Show chapters",
                            IconName::List,
                            Target::Form(Form::Contents),
                        );
                        add(
                            "New chapter",
                            IconName::FilePlus,
                            Target::Form(Form::NewChapter),
                        );
                        add(
                            "Attach chapter",
                            IconName::Link,
                            Target::Form(Form::Attach(None)),
                        );
                        if !vault.is_export(path) {
                            if self.manuscript_editor(slot).is_some() {
                                add(
                                    "Split chapter at caret",
                                    IconName::FilePlus,
                                    Target::SplitChapter,
                                );
                            }
                            add(
                                "Duplicate manuscript with chapters",
                                IconName::FilePlus,
                                Target::Form(Form::DuplicateManuscript),
                            );
                            if vault.outline(path).is_some() {
                                add(
                                    "Apply outline order",
                                    IconName::List,
                                    Target::ApplyOutlineOrder,
                                );
                                add(
                                    "Import chapters from outline",
                                    IconName::List,
                                    Target::ImportOutlineChapters,
                                );
                            }
                            add(
                                "Link outline",
                                IconName::List,
                                Target::Form(Form::LinkOutline),
                            );
                        }
                    }
                    Kind::Outline if !pane.editors.contains_key(path) => {
                        add(
                            "New outline section",
                            IconName::Plus,
                            Target::Form(Form::OutlineAdd(None)),
                        );
                    }
                    _ => {}
                }
            }
        }
        results.sort_by_key(|(rank, _)| *rank);
        results.into_iter().map(|(_, row)| row).collect()
    }

    pub(super) fn command_panel_key(
        &mut self,
        slot: usize,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.form_input.read(cx).focus().is_focused(window) {
            return false;
        }
        match key.key.as_str() {
            "up" | "down" if !key.modifiers.modified() => {
                let count = self
                    .command_results(slot, self.form_input.read(cx).text())
                    .len();
                if count > 0 {
                    let at = self.command_panel.selected.min(count - 1);
                    let step = if key.key == "up" { count - 1 } else { 1 };
                    self.command_panel.selected = (at + step) % count;
                    self.command_panel
                        .scroll
                        .scroll_to_item(self.command_panel.selected);
                    cx.notify();
                }
                true
            }
            "enter" if key.modifiers == gpui::Modifiers::secondary_key(cx) => {
                self.run_selected_command(slot, true, window, cx);
                true
            }
            _ => false,
        }
    }

    pub(super) fn run_selected_command(
        &mut self,
        slot: usize,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let results = self.command_results(slot, self.form_input.read(cx).text());
        let selected = self
            .command_panel
            .selected
            .min(results.len().saturating_sub(1));
        if let Some(row) = results.into_iter().nth(selected) {
            self.run_command(slot, row.target, beside, window, cx);
        }
    }

    fn run_command(
        &mut self,
        slot: usize,
        target: Target,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form != Some((slot, Form::Commands)) {
            return;
        }
        self.close_form(window, cx);
        match target {
            Target::Document(path) => {
                if !beside
                    && self.split
                    && self
                        .panes
                        .iter()
                        .all(|pane| pane.document() != Some(path.as_path()))
                {
                    self.show_form(slot, Form::PlaceDocument, window, cx);
                    self.pending_document = Some(path);
                } else {
                    self.open_link(slot, path, beside, window, cx);
                }
            }
            Target::Form(form) => self.show_form(slot, form, window, cx),
            Target::Browse => self.browse(window, cx),
            Target::Save => {
                self.flush(cx);
            }
            Target::Refresh => self.refresh(window, cx),
            Target::VaultHome => self.vault_home_only(window, cx),
            Target::Library => self.close_vault(window, cx),
            Target::ToggleSplit => self.toggle_split(window, cx),
            Target::SwapPanes => self.swap_panes(window, cx),
            Target::History { forward } => self.travel(slot, forward, window, cx),
            Target::NewFolder => self.show_new_vault_folder(slot, false, window, cx),
            Target::MoveDocument => self.move_current_document(slot, window, cx),
            Target::ApplyOutlineOrder => {
                self.update_manuscript_from_outline(slot, false, window, cx)
            }
            Target::ImportOutlineChapters => {
                self.update_manuscript_from_outline(slot, true, window, cx)
            }
            Target::SplitChapter => self.split_current_chapter(slot, window, cx),
            Target::Rename => {
                if let Some(path) = self.panes[slot].document().map(ToOwned::to_owned) {
                    let title = self.vault.as_ref().unwrap().entries[&path].title.clone();
                    self.show_document_rename(slot, path, &title, window, cx);
                }
            }
        }
    }

    fn toggle_command_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.form_input.update(cx, |input, cx| {
            let query = input.text().trim_start();
            let text = match query.strip_prefix('>') {
                Some(query) => query.trim_start().to_owned(),
                None => format!("> {query}"),
            };
            input.set_text(text, cx);
        });
        window.focus(&self.form_input.read(cx).focus().clone(), cx);
    }

    pub(super) fn command_panel_view(
        &self,
        slot: usize,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let colors = &cx.theme().colors;
        let query = self.form_input.read(cx).text();
        let commands_only = query.trim_start().starts_with('>');
        let results = self.command_results(slot, query);
        let selected = self
            .command_panel
            .selected
            .min(results.len().saturating_sub(1));
        let has_files = self.vault.is_some() && !commands_only;
        let viewport = f32::from(window.viewport_size().height);

        let header = row()
            .px_3()
            .py_2()
            .gap_2()
            .child(div().flex_1().min_w_0().child(Field::new(&self.form_input)))
            .when(self.vault.is_some(), |bar| {
                bar.child(
                    div()
                        .id("command-filter")
                        .debug_selector(|| "command-filter".into())
                        .child(
                            IconButton::new("commands-only", IconName::Terminal)
                                .size(ControlSize::Sm)
                                .variant(if commands_only {
                                    ButtonVariant::Subtle
                                } else {
                                    ButtonVariant::Ghost
                                })
                                .tooltip(if commands_only {
                                    "Show files and commands"
                                } else {
                                    "Show commands only"
                                })
                                .on_click(cx.listener(|view, _, window, cx| {
                                    view.toggle_command_filter(window, cx)
                                })),
                        ),
                )
            })
            .child(
                IconButton::new("close-command-panel", IconName::X)
                    .size(ControlSize::Sm)
                    .tooltip("Close command panel")
                    .on_click(cx.listener(|view, _, window, cx| view.close_form(window, cx))),
            );

        let list =
            column()
                .id("command-results")
                .role(Role::ListBox)
                .max_h(px((viewport * 0.55).min(350.)))
                .p_2()
                .overflow_y_scroll()
                .track_scroll(&self.command_panel.scroll)
                .when(results.is_empty(), |list| {
                    list.child(div().px_3().py_4().text_color(colors.fg_muted).child(
                        if has_files {
                            "No matching files or commands."
                        } else {
                            "No matching commands."
                        },
                    ))
                })
                .children(results.into_iter().enumerate().map(|(index, result)| {
                    self.command_row(slot, index, selected == index, result, cx)
                }));

        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(TOOLBAR_HEIGHT))
            .px_4()
            .when(self.form.is_some(), |layer| {
                layer.child(
                    toolbar_panel_overlay()
                        .id("command-panel-overlay")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _, window, cx| {
                                window.prevent_default();
                                cx.stop_propagation();
                                view.close_form(window, cx);
                            }),
                        ),
                )
            })
            .child(
                FocusScope::new(&self.command_panel.focus)
                    .trap()
                    .relative()
                    .w_full()
                    .max_w(px(620.))
                    .child(
                        self.slide_from_toolbar(
                            toolbar_panel(cx)
                                .w_full()
                                .id("command-panel")
                                .debug_selector(|| "command-panel".into())
                                .role(Role::Dialog)
                                .aria_label("Command panel")
                                .occlude()
                                .child(header)
                                .child(list),
                            cx,
                        ),
                    ),
            )
    }

    fn command_row(
        &self,
        slot: usize,
        index: usize,
        selected: bool,
        result: CommandRow,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let CommandRow {
            id,
            label,
            detail,
            icon: glyph,
            target,
        } = result;
        let file = matches!(target, Target::Document(_));
        let beside = target.clone();
        let selector = id.clone();
        let split_selector = format!("{id}/open-beside");
        row()
            .id(id.clone())
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_selected(selected)
            .h(px(38.))
            .flex_shrink_0()
            .pr_2()
            .rounded(corner_radius(cx))
            .when(selected, |line| line.bg(colors.selection))
            .on_mouse_move(cx.listener(move |view, _, _, cx| {
                if view.command_panel.selected != index {
                    view.command_panel.selected = index;
                    cx.notify();
                }
            }))
            .child(
                row()
                    .id("run")
                    .debug_selector(move || selector.to_string())
                    .h_full()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .gap_2()
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, event: &ClickEvent, window, cx| {
                        view.run_command(
                            slot,
                            target.clone(),
                            event.modifiers().secondary(cx),
                            window,
                            cx,
                        );
                    }))
                    .child(icon(
                        glyph,
                        if selected {
                            colors.accent
                        } else {
                            colors.fg_muted
                        },
                    ))
                    .child(div().min_w_0().truncate().child(label))
                    .children(detail.map(|detail| {
                        div()
                            .ml_auto()
                            .min_w_0()
                            .max_w(gpui::relative(0.55))
                            .truncate()
                            .text_color(colors.fg_muted)
                            .text_size(px(11.))
                            .child(detail)
                    })),
            )
            .when(file, |line| {
                line.child(
                    row()
                        .id("open-beside")
                        .debug_selector(move || split_selector.clone())
                        .role(Role::Button)
                        .aria_label("Open beside")
                        .size(px(26.))
                        .justify_center()
                        .rounded(corner_radius(cx))
                        .cursor_pointer()
                        .hover(|style| style.bg(colors.hover))
                        .child(icon(IconName::Columns2, colors.fg_muted))
                        .tooltip(Tooltip::text("Open beside"))
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.run_command(slot, beside.clone(), true, window, cx);
                        })),
                )
            })
    }
}
