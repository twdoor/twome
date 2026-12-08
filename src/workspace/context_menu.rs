use ely_core::{primitives::IconName, theme::ActiveTheme};
use gpui::{
    AnyElement, App, Div, IntoElement, MouseDownEvent, Pixels, Point, Stateful, Window, anchored,
    div, prelude::*, px,
};

use crate::config::corner_radius;

use super::view::{column, icon, row};

pub(super) fn panel(
    position: Point<Pixels>,
    body: impl IntoElement,
    dismiss: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let colors = &cx.theme().colors;
    div()
        .absolute()
        .inset_0()
        .child(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_any_mouse_down(dismiss),
        )
        .child(
            anchored()
                .position(position)
                .snap_to_window_with_margin(px(8.))
                .child(
                    column()
                        .debug_selector(|| "context-menu-panel".into())
                        .w(px(224.))
                        .p_2()
                        .rounded(corner_radius(cx))
                        .bg(colors.surface)
                        .shadow_lg()
                        .occlude()
                        .child(body),
                ),
        )
        .into_any_element()
}

pub(super) fn item(id: &'static str, label: String, glyph: IconName, cx: &App) -> Stateful<Div> {
    styled_item(id, label, glyph, false, cx)
}

fn styled_item(
    id: &'static str,
    label: String,
    glyph: IconName,
    danger: bool,
    cx: &App,
) -> Stateful<Div> {
    let colors = &cx.theme().colors;
    let selector = format!("context-menu/{id}/{label}");
    row()
        .id(gpui::SharedString::from(format!("{id}/{label}")))
        .debug_selector(move || selector.clone())
        .role(gpui::Role::Button)
        .tab_index(0)
        .px_2()
        .min_h(px(29.))
        .gap_2()
        .rounded(corner_radius(cx))
        .cursor_pointer()
        .hover(|style| style.bg(colors.hover))
        .focus_visible(|style| style.bg(colors.active))
        .when(danger, |row| row.text_color(colors.danger))
        .child(icon(
            glyph,
            if danger {
                colors.danger
            } else {
                colors.fg_muted
            },
        ))
        .child(div().truncate().child(label))
}

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{ClipboardItem, Context};

use super::{Form, Page, Workspace, library::LibraryMenu};
use crate::vault::Kind;

pub(super) struct OpenMenu {
    pub position: Point<Pixels>,
    pub content: Content,
}

pub(super) enum Content {
    Library(LibraryMenu),
    Actions(Vec<Action>),
}

type RunAction = dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

pub(super) struct Action {
    label: &'static str,
    glyph: IconName,
    run: Rc<RunAction>,
    danger: bool,
}

impl Action {
    pub fn new(
        label: &'static str,
        glyph: IconName,
        run: impl Fn(&mut Workspace, &mut Window, &mut Context<Workspace>) + 'static,
    ) -> Self {
        Self {
            label,
            glyph,
            run: Rc::new(run),
            danger: false,
        }
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
}

impl Workspace {
    pub(super) fn show_context_actions(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        actions: Vec<Action>,
        cx: &mut Context<Self>,
    ) {
        if actions.is_empty() {
            return;
        }
        window.focus(&self.focus, cx);
        self.context_menu = Some(OpenMenu {
            position: event.position,
            content: Content::Actions(actions),
        });
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn context_menu_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let menu = self.context_menu.as_ref()?;
        let body = match &menu.content {
            Content::Library(menu) => self.library_menu_body(menu, cx)?,
            Content::Actions(actions) => column().children(actions.iter().map(|action| {
                let run = action.run.clone();
                styled_item(
                    "action",
                    action.label.into(),
                    action.glyph,
                    action.danger,
                    cx,
                )
                .on_click(cx.listener(move |view, _, window, cx| {
                    view.context_menu = None;
                    run(view, window, cx);
                    cx.notify();
                }))
            })),
        };
        Some(panel(
            menu.position,
            body,
            cx.listener(|view, _, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
                view.context_menu = None;
                cx.notify();
            }),
            cx,
        ))
    }

    pub(super) fn document_context_actions(&self, slot: usize, path: &Path) -> Vec<Action> {
        let open = path.to_owned();
        let beside = open.clone();
        let rename = open.clone();
        let mut actions = vec![
            Action::new("Open", IconName::FileText, move |view, window, cx| {
                view.open_context_document(slot, &open, false, window, cx);
            }),
            Action::new(
                "Open beside",
                IconName::Columns2,
                move |view, window, cx| {
                    view.open_context_document(slot, &beside, true, window, cx);
                },
            ),
        ];
        actions.push(Action::new(
            "Rename title",
            IconName::PenLine,
            move |view, window, cx| {
                let Some(title) = view
                    .vault
                    .as_ref()
                    .and_then(|vault| vault.entries.get(&rename))
                    .map(|entry| entry.title.clone())
                else {
                    return;
                };
                view.open_context_document(slot, &rename, false, window, cx);
                let slot = view.active;
                if view.panes[slot].document() == Some(rename.as_path()) {
                    view.show_document_rename(slot, rename.clone(), &title, window, cx);
                }
            },
        ));
        actions.extend(self.path_context_actions(path));
        let delete = path.to_owned();
        actions.push(
            Action::new("Delete file", IconName::Trash2, move |view, window, cx| {
                view.confirm_delete_item(slot, &delete, false, window, cx);
            })
            .danger(),
        );
        actions
    }

    fn open_context_document(
        &mut self,
        slot: usize,
        path: &Path,
        beside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form == Some((slot, Form::Files)) {
            self.close_form(window, cx);
        }
        self.open_link(slot, path.to_owned(), beside, window, cx);
    }

    pub(super) fn wiki_context_actions(slot: usize, folder: &Path) -> Vec<Action> {
        [
            ("Open category", IconName::FolderOpen, None),
            (
                "New entry here",
                IconName::FilePlus,
                Some(Form::new_document(Kind::Wiki)),
            ),
            (
                "New category here",
                IconName::FolderPlus,
                Some(Form::NewCategory),
            ),
            (
                "Edit description",
                IconName::PenLine,
                Some(Form::CategoryDescription),
            ),
        ]
        .into_iter()
        .map(|(label, glyph, form)| {
            let folder = folder.to_owned();
            Action::new(label, glyph, move |view, window, cx| {
                let target = Page::Wiki(folder.clone());
                view.navigate(slot, target.clone(), window, cx);
                if let Some(form) = form
                    && view.panes[slot].page == target
                {
                    view.show_form(slot, form, window, cx);
                }
            })
        })
        .chain(std::iter::once(Self::delete_folder_action(slot, folder)))
        .collect()
    }

    pub(super) fn delete_folder_action(slot: usize, path: &Path) -> Action {
        let path = path.to_owned();
        Action::new(
            "Delete folder",
            IconName::Trash2,
            move |view, window, cx| {
                view.confirm_delete_item(slot, &path, true, window, cx);
            },
        )
        .danger()
    }

    pub(super) fn path_context_actions(&self, path: &Path) -> impl Iterator<Item = Action> + use<> {
        let relative = if path.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            path.to_string_lossy().into_owned()
        };
        let absolute: Option<PathBuf> = self.vault.as_ref().map(|vault| vault.root.join(path));
        [
            Action::new("Copy vault path", IconName::Copy, move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(relative.clone()));
            }),
            Action::new(
                "Show in file manager",
                IconName::FolderOpen,
                move |_, _, cx| {
                    if let Some(path) = &absolute {
                        cx.reveal_path(path);
                    }
                },
            ),
        ]
        .into_iter()
    }
}
