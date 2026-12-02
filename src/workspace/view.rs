use std::path::Path;

use ely_core::{
    buttons::{Button, ButtonVariant, IconButton},
    forms::{ColorPicker, ColorSwatch, FontPicker, Input, NumberInput, hex},
    layout::ScrollArea,
    primitives::{Icon, IconName},
    theme::{ActiveTheme, ControlSize, IconSize},
};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Hsla, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, Render, SharedString, Styled, Window, div, prelude::*, px,
};

use super::{Form, Page, Workspace};
use crate::{
    config::{self, Preference},
    vault::{Kind, Vault},
};

pub(super) fn kind_icon(kind: Kind) -> IconName {
    match kind {
        Kind::Text => IconName::FileText,
        Kind::Manuscript => IconName::BookOpen,
        Kind::Outline => IconName::List,
        Kind::Wiki => IconName::Globe,
    }
}

pub(super) fn icon(name: IconName, color: Hsla) -> Icon {
    Icon::new(name).size(IconSize::Sm).color(color)
}

pub(super) fn column() -> Div {
    div().flex().flex_col()
}

pub(super) fn row() -> Div {
    div().flex().items_center()
}

pub(super) fn small_label(label: impl Into<SharedString>, color: Hsla) -> Div {
    div()
        .text_size(px(12.))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(color)
        .child(label.into())
}

pub(super) fn preview_card(cx: &App) -> Div {
    let theme = cx.theme();
    column()
        .w(px(255.))
        .p_3()
        .gap_1()
        .rounded(px(5.))
        .bg(theme.colors.overlay)
        .shadow_lg()
        .font_family(theme.font_family.clone())
        .text_size(px(13.))
        .text_color(theme.colors.fg)
}

pub(super) fn preview_excerpt(excerpt: impl Into<SharedString>) -> Div {
    div()
        .line_height(px(16.))
        .line_clamp(3)
        .text_ellipsis()
        .child(excerpt.into())
}

pub(super) fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(super) fn button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    glyph: IconName,
    cx: &Context<Workspace>,
    on_click: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> Button {
    Button::new(id, label)
        .variant(ButtonVariant::Ghost)
        .size(ControlSize::Sm)
        .icon(glyph)
        .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| on_click(view, window, cx)))
}

pub(super) fn icon_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    glyph: IconName,
    cx: &Context<Workspace>,
    on_click: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
) -> IconButton {
    IconButton::new(id, glyph)
        .size(ControlSize::Sm)
        .tooltip(label)
        .on_click(cx.listener(move |view, _: &ClickEvent, window, cx| on_click(view, window, cx)))
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        for slot in 0..if self.split { 2 } else { 1 } {
            self.sync_index_editor(slot, cx);
            self.sync_manuscript_editors(slot, window, cx);
        }
        let colors = cx.theme().colors.clone();
        let width = f32::from(window.viewport_size().width);
        let split_width = (width - 36.).max(1.);
        let minimum = 220_f32.min(split_width / 2.);
        let left_width = (split_width * self.split_fraction).clamp(minimum, split_width - minimum);
        let settings_open = matches!(self.form, Some((_, Form::Settings)));
        column()
            .key_context("Twome")
            .track_focus(&self.focus)
            .when(settings_open, |root| {
                root.on_key_down(cx.listener(Self::workspace_key))
            })
            .when(!settings_open, |root| {
                root.capture_key_down(cx.listener(Self::workspace_key))
            })
            .size_full()
            .relative()
            .bg(colors.bg)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(13.))
            .text_color(colors.fg)
            .child(self.toolbar(cx))
            .child(if let Some(vault) = &self.vault {
                row()
                    .items_stretch()
                    .px_3()
                    .pb_3()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.pane(
                        0,
                        vault,
                        if self.split { left_width } else { width - 24. },
                        cx,
                    ))
                    .when(self.split, |body| {
                        body.on_mouse_move(cx.listener(
                            move |view, event: &gpui::MouseMoveEvent, _, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    if let Some((origin, start)) = view.split_resize {
                                        let width = (start + f32::from(event.position.x - origin))
                                            .clamp(minimum, split_width - minimum);
                                        view.split_fraction = width / split_width;
                                        cx.notify();
                                    }
                                } else {
                                    view.split_resize = None;
                                }
                            },
                        ))
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|view, _, _, _| view.split_resize = None),
                        )
                        .on_mouse_up_out(
                            MouseButton::Left,
                            cx.listener(|view, _, _, _| view.split_resize = None),
                        )
                        .child(
                            div()
                                .id("split-divider")
                                .debug_selector(|| "split-divider".into())
                                .w(px(12.))
                                .flex_shrink_0()
                                .cursor(gpui::CursorStyle::ResizeLeftRight)
                                .hover(|style| style.bg(colors.accent.opacity(0.25)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |view, event: &gpui::MouseDownEvent, _, cx| {
                                            view.split_resize =
                                                Some((event.position.x, left_width));
                                            cx.stop_propagation();
                                        },
                                    ),
                                ),
                        )
                        .child(self.pane(
                            1,
                            vault,
                            split_width - left_width,
                            cx,
                        ))
                    })
                    .into_any_element()
            } else {
                self.library(cx)
            })
            .children(
                self.status
                    .as_ref()
                    .or(self.form_error.as_ref().filter(|_| {
                        self.form.is_some_and(|(_, form)| {
                            form == Form::RenameDocument || form.wiki_inline()
                        })
                    }))
                    .or(self.theme_error.as_ref())
                    .map(|error| {
                        div()
                            .px_5()
                            .py_2()
                            .border_t_1()
                            .border_color(colors.border)
                            .text_color(colors.danger)
                            .text_size(px(12.))
                            .child(error.clone())
                    }),
            )
            .children(self.hover_preview(window, cx))
            .children(
                self.form
                    .filter(|(_, form)| {
                        !form.inline() && !form.wiki_inline() && *form != Form::RenameDocument
                    })
                    .map(|(slot, form)| self.form_view(slot, form, window, cx)),
            )
    }
}

impl Workspace {
    fn workspace_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if key == "escape" && !modifiers.modified() && self.form.is_some() {
            if self.settings_color.take().is_some() {
                cx.notify();
            } else if !matches!(self.form, Some((_, Form::CategoryDescription)))
                || self.flush_inline(cx)
            {
                self.close_form(window, cx);
            }
        } else if key == "escape"
            && !modifiers.modified()
            && self.panes[self.active].wiki_block.take().is_some()
        {
            self.clear_hover(self.active);
            self.focus_pane(self.active, window, cx);
        } else if !modifiers.secondary(cx) || modifiers.alt || modifiers.shift || event.is_held {
            return;
        } else {
            let slot = self.active;
            match key {
                "," => self.show_form(slot, Form::Settings, window, cx),
                "s" => {
                    self.flush(cx);
                }
                "o" => self.show_form(slot, Form::Folder, window, cx),
                "n" if self.vault.is_some() => {
                    self.show_form(slot, Form::New(Kind::Text), window, cx)
                }
                "k" if self.panes[slot].writing_input().is_some() => {
                    self.show_form(slot, Form::InsertLink, window, cx)
                }
                _ => return,
            }
        }
        cx.stop_propagation();
    }

    fn toolbar(&self, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let slot = self.active;
        let home = self.panes[slot].page == Page::Home;
        row()
            .h(px(46.))
            .px_4()
            .gap_2()
            .flex_shrink_0()
            .child(
                row()
                    .gap_2()
                    .child(icon(IconName::BookOpen, colors.accent))
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("Twome"),
                    ),
            )
            .when_some(self.vault.as_ref(), |bar, vault| {
                bar.child(div().mx_1().h(px(18.)).w(px(1.)).bg(colors.border))
                    .child(button(
                        "library",
                        "Library",
                        IconName::Library,
                        cx,
                        |view, window, cx| view.close_vault(window, cx),
                    ))
                    .child(icon(IconName::ChevronRight, colors.fg_muted))
                    .child(
                        button(
                            "vault-home",
                            display_name(&vault.root),
                            IconName::Folder,
                            cx,
                            |view, window, cx| view.vault_home_only(window, cx),
                        )
                        .variant(if home {
                            ButtonVariant::Subtle
                        } else {
                            ButtonVariant::Ghost
                        }),
                    )
                    .child(div().flex_1())
                    .child(
                        IconButton::new("find-documents", IconName::Search)
                            .size(ControlSize::Sm)
                            .tooltip("Find a document (Ctrl+Space)")
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.show_form(slot, Form::Find, window, cx)
                            })),
                    )
                    .child(
                        IconButton::new("refresh", IconName::RotateCw)
                            .size(ControlSize::Sm)
                            .tooltip("Refresh vault from disk")
                            .on_click(cx.listener(|view, _, window, cx| view.refresh(window, cx))),
                    )
                    .child(icon_button(
                        "split",
                        if self.split { "Single pane" } else { "Split" },
                        IconName::Columns2,
                        cx,
                        |view, window, cx| view.toggle_split(window, cx),
                    ))
                    .when(self.split, |bar| {
                        bar.child(icon_button(
                            "swap-panes",
                            "Swap panes",
                            IconName::Repeat,
                            cx,
                            |view, window, cx| view.swap_panes(window, cx),
                        ))
                    })
            })
            .when(self.vault.is_none(), |bar| bar.child(div().flex_1()))
            .child(
                IconButton::new("settings", IconName::Settings)
                    .size(ControlSize::Sm)
                    .tooltip("Settings")
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.show_form(slot, Form::Settings, window, cx)
                    })),
            )
    }

    fn library(&self, cx: &Context<Self>) -> AnyElement {
        let colors = cx.theme().colors.clone();
        ScrollArea::new("library-scroll")
            .vertical()
            .flex_1()
            .min_h_0()
            .child(
                column()
                    .max_w(px(890.))
                    .w_full()
                    .mx_auto()
                    .px_6()
                    .py(px(64.))
                    .gap_7()
                    .child(
                        row()
                            .gap_4()
                            .justify_between()
                            .flex_wrap()
                            .child(
                                column()
                                    .gap_2()
                                    .child(self.page_title("Your library"))
                                    .child(
                                        div()
                                            .text_color(colors.fg_muted)
                                            .child("Open a vault to get back to writing."),
                                    ),
                            )
                            .child(
                                row()
                                    .gap_2()
                                    .child(
                                        Button::new("browse-vault", "Open folder")
                                            .primary()
                                            .icon(IconName::FolderOpen)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.browse(window, cx)
                                            })),
                                    )
                                    .child(
                                        Button::new("create-vault-path", "New vault")
                                            .icon(IconName::FolderPlus)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.show_form(0, Form::NewVault, window, cx)
                                            })),
                                    ),
                            ),
                    )
                    .when(self.session.vaults.is_empty(), |body| {
                        body.child(
                            div()
                                .p_5()
                                .rounded(px(5.))
                                .bg(colors.sunken)
                                .text_color(colors.fg_muted)
                                .child("Your opened vaults will appear here."),
                        )
                    })
                    .children(self.session.vaults.iter().map(|history| {
                        let path = history.path.clone();
                        let forget = path.clone();
                        row()
                            .id(SharedString::from(format!("vault/{}", path.display())))
                            .gap_4()
                            .px_4()
                            .py_3()
                            .cursor_pointer()
                            .rounded(px(5.))
                            .bg(colors.surface)
                            .hover(|style| style.bg(colors.hover))
                            .child(
                                row()
                                    .justify_center()
                                    .size(px(42.))
                                    .rounded(px(5.))
                                    .bg(colors.accent.opacity(0.12))
                                    .child(icon(IconName::BookOpen, colors.accent)),
                            )
                            .child(
                                column()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .truncate()
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_size(px(16.))
                                            .child(display_name(&path)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(colors.fg_muted)
                                            .child(path.to_string_lossy().into_owned()),
                                    ),
                            )
                            .child(
                                IconButton::new("remove-vault", IconName::Trash2)
                                    .size(ControlSize::Sm)
                                    .tooltip("Remove from library")
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        cx.stop_propagation();
                                        view.forget_vault(&forget, cx);
                                    })),
                            )
                            .child(icon(IconName::ArrowRight, colors.fg_muted))
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.open_folder(&path, window, cx)
                            }))
                    })),
            )
            .into_any_element()
    }

    fn pane(&self, slot: usize, vault: &Vault, pane_width: f32, cx: &Context<Self>) -> AnyElement {
        let pane = &self.panes[slot];
        let colors = &cx.theme().colors;
        column()
            .id(("pane", slot))
            .bg(colors.sunken)
            .rounded(px(5.))
            .overflow_hidden()
            .flex_1()
            .when(self.split && slot == 0, |pane| {
                pane.flex_none().w(px(pane_width))
            })
            .min_w_0()
            .min_h_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |view, _, _, cx| {
                    if view.active != slot {
                        view.active = slot;
                        cx.notify();
                    }
                }),
            )
            .child(
                row()
                    .h(px(36.))
                    .px_2()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        row().flex_1().min_w_0().children(
                            [
                                (false, IconName::ArrowLeft, "Back", &pane.history),
                                (true, IconName::ArrowRight, "Forward", &pane.forward),
                            ]
                            .into_iter()
                            .filter(|(_, _, _, pages)| !pages.is_empty())
                            .map(|(forward, icon, label, _)| {
                                icon_button(
                                    ("history", slot * 2 + usize::from(forward)),
                                    label,
                                    icon,
                                    cx,
                                    move |view, window, cx| view.travel(slot, forward, window, cx),
                                )
                            }),
                        ),
                    )
                    .child(self.pane_title(slot, vault, cx))
                    .child(
                        row()
                            .flex_1()
                            .min_w_0()
                            .justify_end()
                            .when(pane.document().is_some(), |bar| {
                                bar.children(self.document_controls(slot, vault, cx))
                            })
                            .when(self.split, |bar| {
                                bar.child(
                                    IconButton::new(("close-pane", slot), IconName::X)
                                        .size(ControlSize::Sm)
                                        .tooltip("Close pane")
                                        .on_click(cx.listener(move |view, _, window, cx| {
                                            view.close_pane(slot, window, cx)
                                        })),
                                )
                            }),
                    ),
            )
            .child(match &pane.page {
                Page::Home => self.vault_home(slot, vault, pane_width, cx),
                Page::Wiki(folder) => self.wiki(slot, folder, None, vault, pane_width, cx),
                Page::Document(path) => {
                    if let Some((folder, _)) = self.wiki_context(slot) {
                        self.wiki(slot, folder, Some(path), vault, pane_width, cx)
                    } else {
                        self.document(slot, path, vault, cx)
                    }
                }
            })
            .into_any_element()
    }

    fn pane_title(&self, slot: usize, vault: &Vault, cx: &Context<Self>) -> Div {
        if let Some(path) = self.panes[slot].document() {
            return div()
                .max_w(gpui::relative(0.56))
                .child(self.editable_document_title(
                    slot,
                    path,
                    &vault.entries[path].title,
                    true,
                    cx,
                ));
        }
        let label = match &self.panes[slot].page {
            Page::Home if self.split && slot == 1 => "Open beside".to_owned(),
            Page::Home => return div(),
            Page::Wiki(folder) => display_name(folder),
            Page::Document(path) => vault.entries[path].title.clone(),
        };
        div()
            .max_w(gpui::relative(0.56))
            .truncate()
            .text_center()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(label)
    }

    fn page_title(&self, title: impl Into<SharedString>) -> Div {
        div()
            .text_size(px(34.))
            .line_height(px(43.))
            .child(title.into())
    }

    fn vault_home(
        &self,
        slot: usize,
        vault: &Vault,
        pane_width: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = &cx.theme().colors;
        let columns = if pane_width >= 820. {
            3
        } else if pane_width >= 480. {
            2
        } else {
            1
        };
        let recent: Vec<_> = self
            .session
            .vaults
            .iter()
            .find(|history| history.path == vault.root)
            .into_iter()
            .flat_map(|history| history.recent.iter())
            .filter(|path| {
                vault.entries.contains_key(*path) && !vault.exported_copies.contains(*path)
            })
            .take(3)
            .collect();
        let categories = [
            (
                Kind::Manuscript,
                "Manuscripts",
                "New manuscript",
                Form::New(Kind::Manuscript),
            ),
            (
                Kind::Outline,
                "Outlines",
                "New outline",
                Form::New(Kind::Outline),
            ),
            (Kind::Wiki, "Wikis", "New wiki", Form::NewWiki),
            (Kind::Text, "Texts", "New text", Form::New(Kind::Text)),
        ];
        let groups = categories.map(|(kind, _, _, _)| {
            if kind == Kind::Wiki {
                vault.wikis().cloned().map(Page::Wiki).collect::<Vec<_>>()
            } else {
                vault
                    .entries
                    .iter()
                    .filter_map(|(path, entry)| {
                        (entry.kind == kind && !vault.exported_copies.contains(path))
                            .then(|| Page::Document(path.clone()))
                    })
                    .collect()
            }
        });
        let first = groups.iter().position(|pages| !pages.is_empty());
        let category = self.panes[slot]
            .home_category
            .and_then(|kind| {
                categories
                    .iter()
                    .position(|(candidate, _, _, _)| *candidate == kind)
            })
            .or(first);
        ScrollArea::new(("vault-home", slot))
            .vertical()
            .track_scroll(&self.panes[slot].scroll)
            .flex_1()
            .min_h_0()
            .child(
                column()
                    .w_full()
                    .max_w(px(1120.))
                    .mx_auto()
                    .px_6()
                    .pt(px(28.))
                    .pb_8()
                    .gap_6()
                    .child(
                        row()
                            .justify_between()
                            .flex_wrap()
                            .gap_3()
                            .child(
                                self.page_title(display_name(&vault.root))
                                    .min_w_0()
                                    .truncate(),
                            )
                            .child(row().flex_wrap().gap_1().children(categories.map(
                                |(kind, _, label, form)| {
                                    button(
                                        label,
                                        label,
                                        kind_icon(kind),
                                        cx,
                                        move |view, window, cx| {
                                            view.show_form(slot, form, window, cx)
                                        },
                                    )
                                },
                            ))),
                    )
                    .when(!recent.is_empty(), |home| {
                        home.child(
                            column()
                                .gap_2()
                                .child(small_label("Recent", colors.fg_muted))
                                .child(
                                    div()
                                        .id("recent-documents")
                                        .grid()
                                        .grid_cols(columns)
                                        .gap_3()
                                        .children(recent.into_iter().enumerate().map(
                                            |(index, path)| {
                                                self.home_card(
                                                    slot,
                                                    Page::Document(path.clone()),
                                                    index == 0,
                                                    cx,
                                                )
                                            },
                                        )),
                                ),
                        )
                    })
                    .when_some(category, |home, category| {
                        home.child(
                            column()
                                .gap_3()
                                .child(
                                    row().flex_wrap().gap_2().children(
                                        categories
                                            .iter()
                                            .zip(&groups)
                                            .enumerate()
                                            .filter(|(index, (_, pages))| {
                                                *index == category || !pages.is_empty()
                                            })
                                            .map(|(index, (&(kind, label, _, _), _))| {
                                                let tab = Button::new(label, label)
                                                    .size(ControlSize::Sm)
                                                    .variant(if index == category {
                                                        ButtonVariant::Subtle
                                                    } else {
                                                        ButtonVariant::Ghost
                                                    })
                                                    .on_click(cx.listener(
                                                        move |view, _, _, cx| {
                                                            view.panes[slot].home_category =
                                                                Some(kind);
                                                            cx.notify();
                                                        },
                                                    ));
                                                div()
                                                    .debug_selector(move || {
                                                        format!("home-category-{label}")
                                                    })
                                                    .child(tab)
                                            }),
                                    ),
                                )
                                .child(
                                    div()
                                        .id("browse-documents")
                                        .grid()
                                        .grid_cols(columns)
                                        .gap_3()
                                        .children(
                                            groups[category]
                                                .iter()
                                                .cloned()
                                                .map(|page| self.home_card(slot, page, false, cx)),
                                        ),
                                )
                                .when(groups[category].is_empty(), |section| {
                                    section.child(div().text_color(colors.fg_muted).child(format!(
                                        "No {} in this vault.",
                                        categories[category].1.to_lowercase()
                                    )))
                                }),
                        )
                    })
                    .when(first.is_none() && category.is_none(), |home| {
                        home.child(
                            div()
                                .text_color(colors.fg_muted)
                                .child("Create a document or add a Markdown file to this folder."),
                        )
                    }),
            )
            .into_any_element()
    }

    fn home_card(
        &self,
        slot: usize,
        page: Page,
        recent: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let colors = &cx.theme().colors;
        let (path, title, kind) = match &page {
            Page::Document(path) => {
                let entry = &self.vault.as_ref().unwrap().entries[path];
                (path, entry.title.clone(), entry.kind)
            }
            Page::Wiki(path) => (path, display_name(path), Kind::Wiki),
            Page::Home => unreachable!(),
        };
        let default_folder = match &page {
            Page::Wiki(_) => "Wikis",
            _ => kind.folder(),
        };
        let folder = path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty() && *folder != Path::new(default_folder))
            .map(|folder| folder.to_string_lossy().into_owned());
        let id = format!("home-card/{}", path.display());
        row()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id.clone())
            .tab_index(0)
            .min_w_0()
            .min_h(px(68.))
            .px_3()
            .py_2()
            .gap_3()
            .rounded(px(7.))
            .border_1()
            .border_color(if recent {
                colors.accent.opacity(0.35)
            } else {
                colors.border
            })
            .bg(if recent { colors.hover } else { colors.surface })
            .hover(|style| style.bg(colors.active))
            .focus_visible(|style| style.border_color(colors.focus))
            .cursor_pointer()
            .child(icon(kind_icon(kind), colors.accent))
            .child(
                column()
                    .min_w_0()
                    .flex_1()
                    .child(
                        div()
                            .truncate()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(folder.map(|folder| {
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(colors.fg_muted)
                            .child(folder)
                    })),
            )
            .on_click(
                cx.listener(move |view, _, window, cx| {
                    view.navigate(slot, page.clone(), window, cx)
                }),
            )
    }

    pub(super) fn document_row(
        &self,
        slot: usize,
        path: &Path,
        group: &str,
        cx: &Context<Self>,
    ) -> AnyElement {
        let entry = &self.vault.as_ref().unwrap().entries[path];
        let path = path.to_owned();
        let parent = path
            .parent()
            .filter(|folder| !folder.as_os_str().is_empty())
            .map(|folder| folder.to_string_lossy().into_owned());
        self.pick_row(
            format!("{group}/{}", path.display()),
            entry.title.clone(),
            kind_icon(entry.kind),
            parent,
            cx,
        )
        .on_click(cx.listener(move |view, _, window, cx| {
            view.open_link(
                slot,
                path.clone(),
                window.modifiers().secondary(cx),
                window,
                cx,
            )
        }))
        .into_any_element()
    }

    fn pick_row(
        &self,
        id: String,
        title: String,
        glyph: IconName,
        secondary: Option<String>,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let colors = &cx.theme().colors;
        row()
            .id(SharedString::from(id))
            .px_3()
            .py_2()
            .min_h(px(34.))
            .gap_2()
            .cursor_pointer()
            .hover(|style| style.bg(colors.hover))
            .child(icon(glyph, colors.accent))
            .child(div().min_w_0().truncate().child(title))
            .child(div().flex_1().min_w_0())
            .children(secondary.map(|secondary| {
                div()
                    .min_w_0()
                    .max_w(px(176.))
                    .truncate()
                    .text_size(px(11.))
                    .text_color(colors.fg_muted)
                    .child(secondary)
            }))
    }

    fn hover_preview(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        if self.form.is_some() {
            return None;
        }
        let (slot, hover) = self
            .panes
            .iter()
            .enumerate()
            .find_map(|(slot, pane)| pane.wiki_hover.as_ref().map(|hover| (slot, hover)))?;
        let entry = self.vault.as_ref()?.entries.get(&hover.path)?;
        let path = hover.path.clone();
        let location = hover.location;
        let colors = &cx.theme().colors;
        let excerpt = entry
            .text
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty() && !line.starts_with(['#', '<', '*', '-', '>']))
            .unwrap_or_default();
        let height = if excerpt.is_empty() { px(44.) } else { px(96.) };
        let viewport = window.viewport_size();
        let left = (location.x + px(4.)).min((viewport.width - px(262.)).max(px(3.)));
        let top = if location.y + height + px(8.) < viewport.height {
            location.y + px(5.)
        } else {
            location.y - height - px(5.)
        };
        Some(
            preview_card(cx)
                .id(("wiki-preview", slot))
                .absolute()
                .left(left)
                .top(top.max(px(3.)))
                .h(height)
                .overflow_hidden()
                .cursor_pointer()
                .occlude()
                .hover(|style| style.bg(colors.surface))
                .on_hover(cx.listener(move |view, inside: &bool, _, cx| {
                    if let Some(hover) = &mut view.panes[slot].wiki_hover {
                        hover.on_card = *inside;
                    }
                    if *inside {
                        view.panes[slot].hover_close = None;
                    } else {
                        view.delay_hover_close(slot, cx);
                    }
                }))
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.clear_hover(slot);
                    view.open_link(
                        slot,
                        path.clone(),
                        window.modifiers().secondary(cx),
                        window,
                        cx,
                    );
                    cx.notify();
                }))
                .child(
                    row()
                        .justify_between()
                        .child(
                            small_label(entry.title.clone(), colors.accent)
                                .min_w_0()
                                .truncate(),
                        )
                        .child(icon(IconName::ArrowUpRight, colors.fg_muted)),
                )
                .when(!excerpt.is_empty(), |card| {
                    card.child(preview_excerpt(excerpt.to_owned()))
                })
                .into_any_element(),
        )
    }

    fn form_view(
        &self,
        slot: usize,
        form: Form,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let colors = &cx.theme().colors;
        let title = match form {
            Form::Folder => "Open a vault".to_owned(),
            Form::NewVault => "Create a vault".to_owned(),
            Form::Find => "Find a document".to_owned(),
            Form::New(kind) => format!("Create {}", kind.label().to_lowercase()),
            Form::NewWiki => "Create wiki".to_owned(),
            Form::NewCategory => "Create category".to_owned(),
            Form::NewChapter => "Create chapter".to_owned(),
            Form::Contents => "Chapters".to_owned(),
            Form::LinkOutline => "Link an outline".to_owned(),
            Form::Attach(_) => "Attach a document".to_owned(),
            Form::InsertLink => "Insert a link".to_owned(),
            Form::Settings => "Settings".to_owned(),
            Form::PlaceDocument => "Open in pane".to_owned(),
            Form::ChapterBreak => "Chapter break".to_owned(),
            Form::OutlineDelete(_) => "Remove outline section?".to_owned(),
            Form::ConvertExport => "Convert exported manuscript".to_owned(),
            _ => unreachable!("outline fields render in their rows"),
        };
        let picker = matches!(
            form,
            Form::Find | Form::Attach(_) | Form::InsertLink | Form::LinkOutline
        );
        let settings = form == Form::Settings;
        let choice = matches!(form, Form::PlaceDocument | Form::ChapterBreak);
        let body = column().px_5().py_4().gap_3();
        let body = match form {
            Form::Settings => body.child(self.settings_view(
                (f32::from(window.viewport_size().height) - 130.).max(120.),
                cx,
            )),
            Form::Contents => body.child(self.chapter_contents(slot, cx)),
            Form::ConvertExport => body.child(div().text_color(colors.fg_muted).child(
                "Replace the compiled export with links to the original chapters. The numbered export files stay on disk.",
            )),
            Form::OutlineDelete(_) => body.child(div().text_color(colors.fg_muted).child(
                "This removes the section, its notes, and its subsections from the outline. Linked document files stay in the vault.",
            )),
            Form::PlaceDocument => body.child(row().gap_2().children(
                ["Left", "Right"].into_iter().enumerate().map(|(target, label)| {
                    div().flex_1().child(
                        Button::new(("place-document", target), label)
                            .full_width()
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.place_document(target, window, cx)
                            })),
                    )
                }),
            )),
            Form::ChapterBreak => {
                let next = self.next_manuscript_chapter(slot);
                body.children(next.as_ref().map(|chapter| {
                    div().truncate().text_color(colors.fg_muted).child(format!("Next · {}", chapter.title()))
                }))
                .child(row().gap_2().children(
                    ["Next chapter", "New chapter"].into_iter().enumerate().map(|(index, label)| {
                        let create = index == 1;
                        div().flex_1().child(Button::new(("chapter-break", index), label)
                            .full_width()
                            .disabled(!create && next.is_none())
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.choose_chapter_break(slot, create, window, cx)
                            })))
                    }),
                ))
            }
            _ => body
                .when(form == Form::LinkOutline, |body| body.child(
                    div().text_color(colors.fg_muted).child("Existing chapters will be added to the outline. The outline sets the reading order.")
                ))
                .child(Input::new(&self.form_input))
                .when(picker, |body| body.child(self.picker_results(slot, form, cx))),
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .px_5()
            .bg(gpui::black().opacity(0.55))
            .occlude()
            .child(
                column()
                    .w_full()
                    .max_w(px(match form {
                        Form::PlaceDocument => 270.,
                        Form::ChapterBreak => 310.,
                        _ if picker => 550.,
                        _ => 460.,
                    }))
                    .bg(colors.overlay)
                    .rounded(px(5.))
                    .shadow_lg()
                    .child(
                        row()
                            .px_5()
                            .py_3()
                            .justify_between()
                            .border_b_1()
                            .border_color(colors.border)
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                IconButton::new("close-popup", IconName::X)
                                    .size(ControlSize::Sm)
                                    .tooltip("Close")
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.close_form(window, cx)
                                    })),
                            ),
                    )
                    .child(
                        body.children(
                            self.form_error.as_ref().map(|message| {
                                div().text_color(colors.danger).child(message.clone())
                            }),
                        ),
                    )
                    .when(
                        !settings && !picker && !choice && form != Form::Contents,
                        |popup| {
                            popup.child(
                                row()
                                    .justify_end()
                                    .gap_2()
                                    .px_5()
                                    .py_3()
                                    .border_t_1()
                                    .border_color(colors.border)
                                    .when(form == Form::Folder, |actions| {
                                        actions.child(icon_button(
                                            "browse-popup",
                                            "Browse",
                                            IconName::FolderOpen,
                                            cx,
                                            |view, window, cx| view.browse(window, cx),
                                        ))
                                    })
                                    .child(
                                        Button::new("cancel-popup", "Cancel")
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.close_form(window, cx)
                                            })),
                                    )
                                    .child(
                                        Button::new(
                                            "submit-popup",
                                            match form {
                                                Form::Folder => "Open",
                                                Form::ConvertExport => "Convert",
                                                Form::OutlineDelete(_) => "Remove",
                                                _ => "Create",
                                            },
                                        )
                                        .primary()
                                        .size(ControlSize::Sm)
                                        .on_click(
                                            cx.listener(|view, _, window, cx| {
                                                view.submit_form(window, cx)
                                            }),
                                        ),
                                    ),
                            )
                        },
                    ),
            )
            .into_any_element()
    }

    fn chapter_contents(&self, slot: usize, cx: &Context<Self>) -> impl IntoElement {
        let vault = self.vault.as_ref().unwrap();
        let chapters = vault.chapters(self.panes[slot].document().unwrap());
        let colors = &cx.theme().colors;
        column()
            .id("chapter-contents-list")
            .max_h(px(360.))
            .overflow_y_scroll()
            .when(chapters.is_empty(), |body| {
                body.child(div().text_color(colors.fg_muted).child("No chapters yet."))
            })
            .children(chapters.into_iter().enumerate().map(|(index, chapter)| {
                let label = format!("{}. {}", index + 1, chapter.title);
                match chapter.path {
                    Some(path) => {
                        let text = self.panes[slot]
                            .editors
                            .get(&path)
                            .or_else(|| self.other_editor(slot, &path))
                            .map_or(vault.entries[&path].text.as_str(), |editor| {
                                editor.input.read(cx).text()
                            });
                        let words = crate::vault::word_count(text);
                        self.pick_row(
                            format!("contents-item-{index}"),
                            label,
                            IconName::FileText,
                            Some(format!(
                                "{words} {}",
                                if words == 1 { "word" } else { "words" }
                            )),
                            cx,
                        )
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.close_form(window, cx);
                            view.start_editor(slot, path.clone(), None, window, cx);
                        }))
                        .into_any_element()
                    }
                    None => div()
                        .px_2()
                        .py_1()
                        .text_color(colors.fg_muted)
                        .child(format!("{label} (missing file)"))
                        .into_any_element(),
                }
            }))
    }

    fn picker_results(&self, slot: usize, form: Form, cx: &Context<Self>) -> impl IntoElement {
        let matches = self.link_options(slot, form, self.form_input.read(cx).text());
        let vault = self.vault.as_ref().unwrap();
        column()
            .id("popup-results")
            .max_h(px(250.))
            .overflow_y_scroll()
            .when(matches.is_empty(), |list| {
                list.child(
                    div()
                        .py_2()
                        .text_color(cx.theme().colors.fg_muted)
                        .child("No matching documents."),
                )
            })
            .children(matches.into_iter().map(|path| {
                let entry = &vault.entries[&path];
                self.pick_row(
                    format!("picker/{}", path.display()),
                    entry.title.clone(),
                    kind_icon(entry.kind),
                    Some(path.to_string_lossy().into_owned()),
                    cx,
                )
                .debug_selector({
                    let path = path.clone();
                    move || format!("picker/{}", path.display())
                })
                .on_click(cx.listener(move |view, _, window, cx| {
                    if form == Form::Find && window.modifiers().secondary(cx) {
                        view.close_form(window, cx);
                        view.open_link(slot, path.clone(), true, window, cx);
                    } else {
                        view.choose_link(slot, form, path.clone(), window, cx);
                    }
                }))
            }))
    }

    fn settings_view(&self, max_height: f32, cx: &Context<Self>) -> impl IntoElement {
        let colors = &cx.theme().colors;
        column()
            .id("appearance-settings")
            .max_h(px(max_height))
            .overflow_y_scroll()
            .pr_2()
            .gap_4()
            .child(
                row()
                    .justify_between()
                    .child(small_label("Base theme", colors.fg))
                    .child(
                        row()
                            .gap_1()
                            .children([("Dark", true), ("Light", false)].map(|(label, dark)| {
                                Button::new(label, label)
                                    .size(ControlSize::Sm)
                                    .variant(if self.appearance.is_dark() == dark {
                                        ButtonVariant::Subtle
                                    } else {
                                        ButtonVariant::Ghost
                                    })
                                    .on_click(cx.listener(move |view, _, _, cx| {
                                        match config::write_preset(&view.config_dir, dark) {
                                            Ok(appearance) => {
                                                view.form_error = None;
                                                view.update_theme(Ok(appearance), cx);
                                                cx.notify();
                                            }
                                            Err(error) => view.set_status(error, cx),
                                        }
                                    }))
                            })),
                    ),
            )
            .child(
                column()
                    .gap_2()
                    .child(small_label("Typography and layout", colors.fg_muted))
                    .child(
                        row()
                            .justify_between()
                            .gap_2()
                            .child(Preference::Font.label())
                            .child(
                                div().w(px(224.)).min_w_0().child(
                                    FontPicker::new("writing-font", &self.form_input)
                                        .selected(self.appearance.typography.writing_font.clone())
                                        .on_change(cx.listener(
                                            |view, font: &SharedString, _, cx| {
                                                view.save_preference(Preference::Font, font, cx);
                                            },
                                        )),
                                ),
                            ),
                    )
                    .children(
                        [
                            (
                                Preference::Size,
                                self.appearance.typography.writing_size,
                                12.,
                                32.,
                                1.,
                            ),
                            (
                                Preference::Leading,
                                self.appearance.typography.line_height,
                                self.appearance.typography.writing_size,
                                56.,
                                1.,
                            ),
                            (
                                Preference::Measure,
                                self.appearance.layout.writing_width,
                                340.,
                                1100.,
                                10.,
                            ),
                            (
                                Preference::Sidebar,
                                self.appearance.layout.sidebar_width,
                                160.,
                                350.,
                                5.,
                            ),
                        ]
                        .map(|(preference, value, min, max, step)| {
                            let workspace = cx.weak_entity();
                            row()
                                .justify_between()
                                .gap_2()
                                .child(preference.label())
                                .child(
                                    div().w(px(130.)).child(
                                        NumberInput::new(preference.label(), f64::from(value))
                                            .label(preference.label())
                                            .range(f64::from(min), f64::from(max))
                                            .step(step)
                                            .precision(1)
                                            .size(ControlSize::Sm)
                                            .suffix(div().child("px"))
                                            .on_commit(move |value, _, cx| {
                                                let _ = workspace.update(cx, |view, cx| {
                                                    view.save_preference(
                                                        preference,
                                                        &value.to_string(),
                                                        cx,
                                                    );
                                                });
                                            }),
                                    ),
                                )
                        }),
                    ),
            )
            .child(
                column()
                    .gap_1()
                    .child(small_label("Palette", colors.fg_muted))
                    .children(Preference::PALETTE.map(|preference| {
                        let color = self.appearance.palette_color(preference);
                        let draft = self.settings_color.filter(|(key, _)| *key == preference);
                        let shown = draft.map_or(color, |(_, color)| color);
                        let toggle = cx.weak_entity();
                        let picker = cx.weak_entity();
                        column()
                            .gap_2()
                            .child(
                                row().justify_between().child(preference.label()).child(
                                    row()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_color(colors.fg_muted)
                                                .child(hex(shown.to_rgb())),
                                        )
                                        .child(
                                            div()
                                                .debug_selector(move || {
                                                    format!(
                                                        "settings-swatch-{}",
                                                        preference.label()
                                                    )
                                                })
                                                .child(
                                                    ColorSwatch::new(
                                                        ("swatch", preference as usize),
                                                        shown,
                                                    )
                                                    .selected(draft.is_some())
                                                    .tooltip(format!(
                                                        "Pick {}",
                                                        preference.label().to_lowercase()
                                                    ))
                                                    .on_click(move |_, cx| {
                                                        let _ = toggle.update(cx, |view, cx| {
                                                            view.settings_color = if draft.is_some()
                                                            {
                                                                None
                                                            } else {
                                                                Some((preference, color))
                                                            };
                                                            view.form_error = None;
                                                            cx.notify();
                                                        });
                                                    }),
                                                ),
                                        ),
                                ),
                            )
                            .when_some(draft, |section, (_, color)| {
                                section.child(
                                    column()
                                        .gap_2()
                                        .p_3()
                                        .rounded(px(5.))
                                        .bg(colors.sunken)
                                        .child(
                                            ColorPicker::new(
                                                ("picker", preference as usize),
                                                color,
                                            )
                                            .opaque()
                                            .on_change(move |color, _, cx| {
                                                let _ = picker.update(cx, |view, cx| {
                                                    if let Some((key, draft)) =
                                                        &mut view.settings_color
                                                        && *key == preference
                                                    {
                                                        *draft = color;
                                                        cx.notify();
                                                    }
                                                });
                                            }),
                                        )
                                        .child(
                                            row()
                                                .justify_end()
                                                .gap_2()
                                                .child(
                                                    Button::new("cancel-color", "Cancel")
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(|view, _, _, cx| {
                                                            view.settings_color = None;
                                                            view.form_error = None;
                                                            cx.notify();
                                                        })),
                                                )
                                                .child(
                                                    Button::new("apply-color", "Apply")
                                                        .primary()
                                                        .size(ControlSize::Sm)
                                                        .on_click(cx.listener(
                                                            move |view, _, _, cx| {
                                                                if let Some((preference, color)) =
                                                                    view.settings_color
                                                                    && view.save_preference(
                                                                        preference,
                                                                        &hex(color.to_rgb()),
                                                                        cx,
                                                                    )
                                                                {
                                                                    view.settings_color = None;
                                                                    cx.notify();
                                                                }
                                                            },
                                                        )),
                                                ),
                                        ),
                                )
                            })
                    })),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_color(colors.fg_muted)
                            .child("Included theme files can override these preferences."),
                    )
                    .child(icon_button(
                        "config-file",
                        "Show config file",
                        IconName::FolderOpen,
                        cx,
                        |view, _, cx| cx.reveal_path(&view.config_dir.join("config.toml")),
                    )),
            )
    }
    fn save_preference(
        &mut self,
        preference: Preference,
        value: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        match config::write_preference(&self.config_dir, preference, value) {
            Ok(appearance) => {
                self.form_error = None;
                self.update_theme(Ok(appearance), cx);
                cx.notify();
                true
            }
            Err(error) => {
                self.set_status(error, cx);
                false
            }
        }
    }
}
