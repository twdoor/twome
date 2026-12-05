use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use ely_core::{
    buttons::{Button, ButtonVariant, IconButton},
    primitives::IconName,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, Div, ParentElement, Styled, Window, div, prelude::*, px};

use super::{
    Form, Page, Workspace,
    view::{column, display_name, icon_button, kind_icon, row},
};

#[derive(Default)]
pub(super) struct FileBrowser {
    pub(super) folder: PathBuf,
    selected: BTreeSet<PathBuf>,
    newest_first: bool,
    pub(super) return_to_files: bool,
}

impl Workspace {
    pub(super) fn show_new_vault_folder(
        &mut self,
        slot: usize,
        from_browser: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.file_browser.return_to_files = from_browser;
        self.show_form(slot, Form::NewFolder, window, cx);
    }

    pub(super) fn submit_new_vault_folder(
        &mut self,
        slot: usize,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.vault.as_mut().unwrap().create_folder(name) {
            Ok(path) => {
                let reopen = self.file_browser.return_to_files;
                self.close_form(window, cx);
                self.status = Some(format!("Created {}", path.display()));
                if reopen {
                    self.file_browser.folder = path;
                    self.show_form(slot, Form::Files, window, cx);
                }
            }
            Err(error) => self.set_status(error, cx),
        }
    }

    pub(super) fn move_current_document(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(path) = self.panes[slot].document().map(Path::to_owned) {
            self.file_browser.folder = path.parent().unwrap_or(Path::new("")).to_owned();
            self.file_browser.selected = BTreeSet::from([path]);
            self.file_browser.return_to_files = false;
            self.show_form(slot, Form::MoveFiles, window, cx);
        }
    }

    pub(super) fn submit_move_files(
        &mut self,
        slot: usize,
        folder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.flush(cx) {
            return;
        }
        let result = self
            .vault
            .as_mut()
            .unwrap()
            .move_files(&self.file_browser.selected, folder);
        match result {
            Ok(moves) => {
                self.remap_moved_files(&moves, cx);
                self.file_browser.selected.clear();
                let reopen = self.file_browser.return_to_files;
                self.close_form(window, cx);
                if let Some(path) = moves.values().next() {
                    self.file_browser.folder = path.parent().unwrap_or(Path::new("")).to_owned();
                }
                self.status = Some(format!(
                    "Moved {} {}",
                    moves.len(),
                    if moves.len() == 1 { "file" } else { "files" }
                ));
                self.save_session();
                if reopen {
                    self.show_form(slot, Form::Files, window, cx);
                }
            }
            Err(error) => self.set_status(error, cx),
        }
    }

    fn remap_moved_files(&mut self, moves: &BTreeMap<PathBuf, PathBuf>, cx: &mut Context<Self>) {
        if moves.is_empty() {
            return;
        }
        let remap = |path: &mut PathBuf| {
            if let Some(destination) = moves.get(path) {
                path.clone_from(destination);
            }
        };
        let vault = self.vault.as_ref().unwrap();
        if let Some(history) = self
            .session
            .vaults
            .iter_mut()
            .find(|history| history.path == vault.root)
        {
            for path in &mut history.recent {
                remap(path);
            }
            for (mut path, mut cursor) in std::mem::take(&mut history.cursors) {
                remap(&mut path);
                remap(&mut cursor.editor);
                history.cursors.insert(path, cursor);
            }
        }
        for pane in &mut self.panes {
            for page in std::iter::once(&mut pane.page)
                .chain(&mut pane.history)
                .chain(&mut pane.forward)
            {
                if let Page::Document(path) = page {
                    remap(path);
                }
            }
            if let Some(path) = &mut pane.selected_editor {
                remap(path);
            }
            for (_, mut editor) in std::mem::take(&mut pane.editors) {
                remap(&mut editor.path);
                pane.editors.insert(editor.path.clone(), editor);
            }
            pane.wiki_hover = None;
            pane.hover_close = None;
            pane.enter = None;
            pane.chapter_history = Default::default();
        }
        let paths: BTreeSet<_> = self
            .panes
            .iter()
            .flat_map(|pane| pane.editors.keys().cloned())
            .collect();
        for path in paths {
            self.sync_renamed_editor(&path, cx);
        }
    }

    pub(super) fn cancel_file_form(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.file_browser.return_to_files {
            self.show_form(slot, Form::Files, window, cx);
        } else {
            self.file_browser.selected.clear();
            self.close_form(window, cx);
        }
    }

    pub(super) fn submit_duplicate_manuscript(
        &mut self,
        slot: usize,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(book) = self.panes[slot].document().map(Path::to_owned) else {
            return;
        };
        if !self.flush(cx) {
            return;
        }
        match self
            .vault
            .as_mut()
            .unwrap()
            .duplicate_manuscript(&book, name)
        {
            Ok(draft) => self.open_document(slot, draft, window, cx),
            Err(error) => self.set_status(error, cx),
        }
    }

    pub(super) fn update_manuscript_from_outline(
        &mut self,
        slot: usize,
        import: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(book) = self.panes[slot].document().map(Path::to_owned) else {
            return;
        };
        if !self.flush(cx) {
            return;
        }
        let vault = self.vault.as_mut().unwrap();
        let result = if import {
            vault.import_outline_chapters(&book)
        } else {
            vault.apply_outline_order(&book)
        };
        match result {
            Ok(()) => {
                self.sync_index_editor(slot, cx);
                self.sync_manuscript_editors(slot, window, cx);
                self.status = Some(
                    if import {
                        "Imported chapters from the outline"
                    } else {
                        "Applied outline order to this manuscript"
                    }
                    .into(),
                );
                cx.notify();
            }
            Err(error) => self.set_status(error, cx),
        }
    }

    pub(super) fn reorder_chapter(
        &mut self,
        slot: usize,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(book) = self.panes[slot].document().map(Path::to_owned) else {
            return;
        };
        if !self.flush(cx) {
            return;
        }
        match self.vault.as_mut().unwrap().move_chapter(&book, from, to) {
            Ok(()) => {
                self.sync_index_editor(slot, cx);
                self.sync_manuscript_editors(slot, window, cx);
                cx.notify();
            }
            Err(error) => self.set_status(error, cx),
        }
    }

    pub(super) fn folder_choices(&self, cx: &Context<Self>) -> impl IntoElement {
        let vault = self.vault.as_ref().unwrap();
        let query = self.form_input.read(cx).text().trim();
        let root = Path::new("");
        let folders: Vec<_> = vault
            .folders
            .iter()
            .filter(|path| {
                path.as_path() == root
                    || query == "."
                    || path
                        .to_string_lossy()
                        .to_lowercase()
                        .contains(&query.to_lowercase())
            })
            .collect();
        column()
            .id("destination-folders")
            .max_h(px(180.))
            .overflow_y_scroll()
            .children(folders.into_iter().map(|path| {
                let value = if path.as_path() == root {
                    ".".to_owned()
                } else {
                    path.to_string_lossy().into_owned()
                };
                let label = if path.as_path() == root {
                    "Vault root".to_owned()
                } else {
                    value.clone()
                };
                self.pick_row(
                    format!("destination/{value}"),
                    label,
                    IconName::Folder,
                    None,
                    cx,
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.form_input
                        .update(cx, |input, cx| input.set_text(value.clone(), cx));
                    view.submit_form(window, cx);
                }))
            }))
    }

    pub(super) fn file_browser(&self, slot: usize, cx: &Context<Self>) -> Div {
        let vault = self.vault.as_ref().unwrap();
        let colors = &cx.theme().colors;
        let folder = self
            .file_browser
            .folder
            .ancestors()
            .find(|path| vault.folders.contains(*path))
            .unwrap_or(Path::new(""));
        let parent = folder.parent().map(Path::to_owned);
        let mut directories: Vec<_> = vault
            .folders
            .iter()
            .filter(|path| path.parent() == Some(folder))
            .collect();
        directories.sort_by_cached_key(|path| display_name(path).to_lowercase());
        let mut files: Vec<_> = vault
            .entries
            .iter()
            .filter(|(path, _)| {
                path.parent() == Some(folder) && !vault.exported_copies.contains(*path)
            })
            .collect();
        files.sort_by_cached_key(|(path, entry)| {
            let modified = self
                .file_browser
                .newest_first
                .then(|| {
                    std::fs::metadata(vault.root.join(path))
                        .and_then(|info| info.modified())
                        .ok()
                })
                .flatten();
            (
                std::cmp::Reverse(modified),
                entry.title.to_lowercase(),
                *path,
            )
        });
        let is_empty = directories.is_empty() && files.is_empty();
        let count = self.file_browser.selected.len();
        column()
            .gap_3()
            .child(
                row()
                    .gap_2()
                    .when_some(parent, |bar, parent| {
                        bar.child(icon_button(
                            "files-up",
                            "Parent folder",
                            IconName::ArrowUp,
                            cx,
                            move |view, _, cx| {
                                view.file_browser.folder.clone_from(&parent);
                                cx.notify();
                            },
                        ))
                    })
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(if folder.as_os_str().is_empty() {
                                "Vault root".to_owned()
                            } else {
                                folder.to_string_lossy().into_owned()
                            }),
                    )
                    .child(
                        Button::new(
                            "file-sort",
                            if self.file_browser.newest_first {
                                "Sort by name"
                            } else {
                                "Sort by date modified"
                            },
                        )
                        .size(ControlSize::Sm)
                        .variant(ButtonVariant::Subtle)
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.file_browser.newest_first = !view.file_browser.newest_first;
                            cx.notify();
                        })),
                    ),
            )
            .child(
                column()
                    .id("vault-files-list")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .when(is_empty, |list| {
                        list.child(
                            div()
                                .py_2()
                                .text_color(colors.fg_muted)
                                .child("This folder is empty."),
                        )
                    })
                    .children(directories.into_iter().map(|path| {
                        let path = path.clone();
                        let selector = format!("folder/{}", path.display());
                        self.pick_row(
                            selector.clone(),
                            display_name(&path),
                            IconName::Folder,
                            None,
                            cx,
                        )
                        .debug_selector(move || selector.clone())
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.file_browser.folder.clone_from(&path);
                            cx.notify();
                        }))
                    }))
                    .children(files.into_iter().map(|(path, entry)| {
                        let open = path.clone();
                        let select = path.clone();
                        let selected = self.file_browser.selected.contains(path);
                        let can_move = !vault.is_export(path);
                        let selector = format!("select/{}", path.display());
                        row()
                            .gap_2()
                            .child(
                                div()
                                    .debug_selector({
                                        let selector = selector.clone();
                                        move || selector.clone()
                                    })
                                    .child(
                                        IconButton::new(
                                            selector,
                                            if selected {
                                                IconName::SquareCheck
                                            } else {
                                                IconName::Square
                                            },
                                        )
                                        .size(ControlSize::Sm)
                                        .tooltip(if selected {
                                            "Deselect file"
                                        } else {
                                            "Select file"
                                        })
                                        .disabled(!can_move)
                                        .on_click(
                                            cx.listener(move |view, _, _, cx| {
                                                if !view.file_browser.selected.remove(&select) {
                                                    view.file_browser
                                                        .selected
                                                        .insert(select.clone());
                                                }
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            )
                            .child(
                                div().flex_1().min_w_0().child(
                                    self.pick_row(
                                        format!("browse/{}", path.display()),
                                        entry.title.clone(),
                                        kind_icon(entry.kind),
                                        Some(
                                            path.file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy()
                                                .into_owned(),
                                        ),
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        move |view, _, window, cx| {
                                            view.close_form(window, cx);
                                            view.open_document(slot, open.clone(), window, cx);
                                        },
                                    )),
                                ),
                            )
                    })),
            )
            .child(
                row()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("new-vault-folder", "New folder")
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.show_new_vault_folder(slot, true, window, cx)
                            })),
                    )
                    .child(
                        div().debug_selector(|| "move-selected-files".into()).child(
                            Button::new("move-selected-files", format!("Move selected ({count})"))
                                .size(ControlSize::Sm)
                                .primary()
                                .disabled(count == 0)
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.file_browser.return_to_files = true;
                                    view.show_form(slot, Form::MoveFiles, window, cx);
                                })),
                        ),
                    ),
            )
    }
}
