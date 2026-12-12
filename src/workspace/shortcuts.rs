use super::{
    Form, Workspace,
    view::{Field, button, column, icon, icon_button, row, small_label},
};
use crate::{
    actions::Action,
    config::{
        corner_radius,
        keybinds::{Keybinds, shortcut},
    },
};
use anyhow::Result;
use ely_core::{
    buttons::{Button, ButtonVariant},
    layout::ScrollArea,
    primitives::IconName,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, Div, Keystroke, ScrollHandle, Window, div, prelude::*, px};

#[derive(Default)]
pub(super) struct ShortcutSettings {
    pub active: bool,
    pub scroll: ScrollHandle,
    edit: Option<Edit>,
    error: Option<String>,
}

enum Edit {
    Record {
        action: Action,
        old: Option<String>,
        candidate: Option<String>,
    },
    Reset,
}

impl Workspace {
    pub(super) fn update_keybinds(&mut self, result: Result<Keybinds>, cx: &mut Context<Self>) {
        let error = match result {
            Ok(keys) => {
                if keys != self.keybinds {
                    self.keybinds = keys;
                    if self.shortcuts.edit.take().is_some() {
                        self.shortcuts.error =
                            Some("Shortcuts changed on disk. Choose the action again.".into());
                    }
                    cx.notify();
                }
                None
            }
            Err(error) => Some(format!("{error:#}")),
        };
        if error != self.binding_error {
            self.binding_error = error;
            cx.notify();
        }
    }

    fn set_shortcut_edit(
        &mut self,
        edit: Option<Edit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.shortcuts.edit = edit;
        self.shortcuts.error = None;
        let focus = if self.shortcuts.edit.is_some() {
            &self.focus
        } else {
            self.form_input.read(cx).focus()
        };
        window.focus(&focus.clone(), cx);
        cx.notify();
    }

    pub(super) fn cancel_shortcut_edit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(self.form, Some((_, Form::Settings))) || self.shortcuts.edit.is_none() {
            return false;
        }
        self.set_shortcut_edit(None, window, cx);
        true
    }

    fn save_shortcut(&mut self, remove: bool, window: &mut Window, cx: &mut Context<Self>) {
        let updated = match &self.shortcuts.edit {
            Some(Edit::Reset) => Keybinds::default(),
            Some(Edit::Record {
                action,
                old,
                candidate,
            }) => {
                let new = if remove {
                    None
                } else {
                    let Some(key) = candidate else {
                        return;
                    };
                    if self.keybinds.get(key) == Some(action) {
                        return;
                    }
                    Some((key.clone(), action.clone()))
                };
                self.keybinds.edit(old.as_deref(), new)
            }
            None => return,
        };
        match self.keybinds.save(&self.config_dir, &updated) {
            Ok(()) => {
                self.keybinds = updated;
                self.binding_error = None;
                self.set_shortcut_edit(None, window, cx);
            }
            Err(error) => {
                self.shortcuts.error = Some(format!("{error:#}"));
                cx.notify();
            }
        }
    }

    // Recording must run before the palette, application shortcuts and Ely input bindings.
    pub(super) fn record_shortcut(
        &mut self,
        key: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !matches!(self.form, Some((_, Form::Settings))) || self.shortcuts.edit.is_none() {
            return false;
        }
        let m = key.modifiers;
        if !m.control && !m.alt && !m.platform && !m.function {
            match key.key.as_str() {
                "escape" | "tab" => return false,
                "enter" if !m.shift && self.focus.is_focused(window) => {
                    self.save_shortcut(false, window, cx);
                    return true;
                }
                "enter" | "space" if !self.focus.is_focused(window) => return false,
                _ => {}
            }
        }
        if let Some(Edit::Record { candidate, .. }) = &mut self.shortcuts.edit {
            match shortcut(key) {
                Ok(key) => {
                    *candidate = Some(key);
                    self.shortcuts.error = None;
                }
                Err(error) => {
                    *candidate = None;
                    self.shortcuts.error = Some(error.to_string());
                }
            }
            cx.notify();
        }
        true
    }

    pub(super) fn settings_tabs(&self, cx: &Context<Self>) -> Div {
        row().gap_1().children(
            [
                (
                    "settings-appearance",
                    "Appearance",
                    IconName::Settings,
                    false,
                ),
                ("settings-shortcuts", "Shortcuts", IconName::Keyboard, true),
            ]
            .map(|(id, label, glyph, active)| {
                div().debug_selector(move || id.into()).child(
                    Button::new(id, label)
                        .icon(glyph)
                        .size(ControlSize::Md)
                        .variant(if self.shortcuts.active == active {
                            ButtonVariant::Subtle
                        } else {
                            ButtonVariant::Ghost
                        })
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if view.shortcuts.active == active {
                                return;
                            }
                            view.settings_picker = None;
                            view.shortcuts = ShortcutSettings {
                                active,
                                ..Default::default()
                            };
                            view.form_input.update(cx, |field, cx| {
                                field.set_text("", cx);
                                field.set_placeholder(
                                    if active {
                                        "Search actions or shortcuts"
                                    } else {
                                        "Search fonts"
                                    },
                                    cx,
                                );
                            });
                            let focus = if active {
                                view.form_input.read(cx).focus().clone()
                            } else {
                                view.focus.clone()
                            };
                            window.focus(&focus, cx);
                            cx.notify();
                        })),
                )
            }),
        )
    }

    fn shortcut_controls(&self, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let Some(edit) = &self.shortcuts.edit else {
            return row()
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .child(Field::new(&self.form_input).clearable()),
                )
                .child(
                    div()
                        .debug_selector(|| "reset-shortcuts".into())
                        .child(button(
                            "reset-shortcuts",
                            "Reset all",
                            IconName::RotateCcw,
                            cx,
                            |view, window, cx| {
                                view.set_shortcut_edit(Some(Edit::Reset), window, cx);
                            },
                        )),
                );
        };
        let (title, subtitle, button_label, remove, enabled) = match edit {
            Edit::Reset => (
                "Reset all shortcuts?".into(),
                "Your custom shortcuts will be removed.".into(),
                "Reset all",
                false,
                true,
            ),
            Edit::Record {
                action,
                old,
                candidate,
            } => {
                let owner = candidate.as_deref().and_then(|key| self.keybinds.get(key));
                let title = self.action_label(action);
                let subtitle = match (candidate, owner) {
                    (Some(key), Some(current)) if current == action => {
                        format!("{key} is already assigned here")
                    }
                    (Some(key), Some(current)) => {
                        format!("{key} is assigned to {}", self.action_label(current))
                    }
                    (Some(key), None) => key.clone(),
                    (None, _) => old.as_ref().map_or_else(
                        || "Press a shortcut".into(),
                        |key| format!("Press a shortcut to replace {key}"),
                    ),
                };
                (
                    title,
                    subtitle,
                    if owner.is_some() && owner != Some(action) {
                        "Reassign"
                    } else {
                        "Save"
                    },
                    old.is_some(),
                    candidate.is_some() && owner != Some(action),
                )
            }
        };
        row()
            .gap_1()
            .p_2()
            .bg(colors.surface)
            .rounded(corner_radius(cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(small_label(title, colors.fg))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(colors.fg_muted)
                            .child(subtitle),
                    ),
            )
            .when(remove, |bar| {
                bar.child(
                    div()
                        .debug_selector(|| "remove-shortcut".into())
                        .child(button(
                            "remove-shortcut",
                            "Remove",
                            IconName::Trash2,
                            cx,
                            |view, window, cx| view.save_shortcut(true, window, cx),
                        )),
                )
            })
            .child(
                Button::new("cancel-shortcut", "Cancel")
                    .size(ControlSize::Sm)
                    .variant(ButtonVariant::Ghost)
                    .on_click(
                        cx.listener(|view, _, window, cx| view.set_shortcut_edit(None, window, cx)),
                    ),
            )
            .child(
                div().debug_selector(|| "save-shortcut".into()).child(
                    Button::new("save-shortcut", button_label)
                        .variant(ButtonVariant::Primary)
                        .size(ControlSize::Sm)
                        .disabled(!enabled)
                        .on_click(
                            cx.listener(|view, _, window, cx| {
                                view.save_shortcut(false, window, cx)
                            }),
                        ),
                ),
            )
    }

    pub(super) fn shortcuts_view(&self, max_height: f32, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let query = self.form_input.read(cx).text().trim().to_lowercase();
        let mut group = None;
        let mut rows = column().pr_3().pb_2().gap_1();
        for action in self.actions() {
            let label = self.action_label(&action);
            let name = action.name();
            let keys = self.keybinds.for_action(&action);
            if !label.to_lowercase().contains(&query)
                && !name.contains(&query)
                && !action.group().to_lowercase().contains(&query)
                && !self
                    .keybinds
                    .for_action(&action)
                    .any(|key| key.to_lowercase().contains(&query))
            {
                continue;
            }
            if group != Some(action.group()) {
                rows = rows.child(
                    div()
                        .pt_2()
                        .pb_1()
                        .child(small_label(action.group(), colors.accent)),
                );
                group = Some(action.group());
            }
            let mut bindings = row().flex_wrap().justify_end().gap_1().min_w_0().flex_1();
            for key in keys {
                let key = key.to_owned();
                let id = format!("shortcut/{key}");
                let target = action.clone();
                bindings = bindings.child(
                    div().debug_selector(move || id.clone()).child(
                        Button::new(format!("shortcut/{key}"), key.clone())
                            .variant(ButtonVariant::Subtle)
                            .size(ControlSize::Sm)
                            .on_click(cx.listener(move |view, _, window, cx| {
                                view.set_shortcut_edit(
                                    Some(Edit::Record {
                                        action: target.clone(),
                                        old: Some(key.clone()),
                                        candidate: None,
                                    }),
                                    window,
                                    cx,
                                )
                            })),
                    ),
                );
            }
            let id = format!("add-shortcut/{name}");
            let selected = matches!(
                &self.shortcuts.edit,
                Some(Edit::Record { action: editing, .. }) if *editing == action
            );
            rows = rows.child(
                row()
                    .gap_2()
                    .py_1()
                    .px_1()
                    .rounded(corner_radius(cx))
                    .when(selected, |row| row.bg(colors.active))
                    .hover(|style| style.bg(colors.hover))
                    .child(icon(action.icon(), colors.fg_muted))
                    .child(
                        div()
                            .max_w(px(185.))
                            .min_w_0()
                            .text_size(px(13.))
                            .child(label.clone()),
                    )
                    .child(bindings)
                    .child(div().debug_selector(move || id.clone()).child(icon_button(
                        format!("add-shortcut/{name}"),
                        format!("Add shortcut for {label}"),
                        IconName::Plus,
                        cx,
                        move |view, window, cx| {
                            view.set_shortcut_edit(
                                Some(Edit::Record {
                                    action: action.clone(),
                                    old: None,
                                    candidate: None,
                                }),
                                window,
                                cx,
                            )
                        },
                    ))),
            );
        }
        if group.is_none() {
            rows = rows.child(
                div()
                    .py_4()
                    .text_color(colors.fg_muted)
                    .child("No matching actions or shortcuts"),
            );
        }
        let error = self
            .shortcuts
            .error
            .as_ref()
            .or(self.binding_error.as_ref());
        let controls = if self.shortcuts.edit.is_some() {
            90.
        } else {
            48.
        };
        let height = (max_height - controls - if error.is_some() { 40. } else { 0. }).max(72.);
        column()
            .gap_2()
            .child(self.shortcut_controls(cx))
            .when_some(error, |body, message| {
                body.child(
                    div()
                        .text_size(px(12.))
                        .text_color(colors.danger)
                        .child(message.clone()),
                )
            })
            .child(
                ScrollArea::new("shortcut-actions")
                    .track_scroll(&self.shortcuts.scroll)
                    .vertical()
                    .shadows()
                    .max_h(px(height))
                    .child(rows),
            )
    }
}
