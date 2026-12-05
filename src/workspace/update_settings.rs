use std::path::{Path, PathBuf};

use ely_core::{
    buttons::{Button, ButtonVariant},
    forms::Switch,
    theme::{ActiveTheme, ControlSize},
};
use gpui::{Context, Div, ParentElement, Styled, Task, prelude::*};

use super::{
    Workspace,
    view::{column, row, small_label},
};
use crate::{
    config,
    updates::{self, Update},
};

enum Status {
    Unchecked,
    Checking,
    Current,
    Available(Update, Option<String>),
    Installing,
    Installed(semver::Version),
    Failed(String),
}

pub(super) struct Updates {
    appimage: Option<PathBuf>,
    include_prereleases: bool,
    status: Status,
    task: Option<Task<()>>,
}

impl Updates {
    pub(super) fn new(config_dir: &Path) -> Self {
        Self {
            appimage: updates::executable_path()
                .ok()
                .filter(|path| updates::is_appimage(path)),
            include_prereleases: config::include_prereleases(config_dir),
            status: Status::Unchecked,
            task: None,
        }
    }

    pub(super) fn is_installing(&self) -> bool {
        matches!(self.status, Status::Installing)
    }

    fn pending_restart(&self) -> bool {
        matches!(self.status, Status::Installing | Status::Installed(_))
    }
}

impl Workspace {
    pub(super) fn check_for_update(&mut self, cx: &mut Context<Self>) {
        if self.updates.pending_restart() {
            return;
        }
        self.updates.status = Status::Checking;
        let include_prereleases = self.updates.include_prereleases;
        let task = cx.background_spawn(async move { updates::check(include_prereleases) });
        self.updates.task = Some(cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |view, cx| {
                view.updates.status = match result {
                    Ok(Some(update)) => Status::Available(update, None),
                    Ok(None) => Status::Current,
                    Err(error) => Status::Failed(format!("{error:#}")),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn set_include_prereleases(&mut self, include: bool, cx: &mut Context<Self>) {
        if self.updates.pending_restart() {
            return;
        }
        match config::write_include_prereleases(&self.config_dir, include) {
            Ok(()) => {
                self.updates.include_prereleases = include;
                self.form_error = None;
                self.check_for_update(cx);
            }
            Err(error) => self.set_status(error, cx),
        }
    }

    fn install_update(&mut self, cx: &mut Context<Self>) {
        let (Some(appimage), Status::Available(update, _)) =
            (&self.updates.appimage, &self.updates.status)
        else {
            return;
        };
        if !update.can_verify {
            return;
        }
        let appimage = appimage.clone();
        let update = update.clone();
        self.updates.status = Status::Installing;
        let task = cx.background_spawn(async move {
            let result = updates::install(&update, &appimage);
            (update, result)
        });
        self.updates.task = Some(cx.spawn(async move |view, cx| {
            let (update, result) = task.await;
            let _ = view.update(cx, |view, cx| {
                view.updates.status = match result {
                    Ok(()) => Status::Installed(update.version),
                    Err(error) => Status::Available(update, Some(format!("{error:#}"))),
                };
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn restart_after_update(&mut self, cx: &mut Context<Self>) {
        let Some(appimage) = self.updates.appimage.clone() else {
            return;
        };
        if !matches!(self.updates.status, Status::Installed(_)) || !self.prepare_to_close(cx) {
            return;
        }
        let vault = self.vault.as_ref().map(|vault| vault.root.as_path());
        match updates::restart(&appimage, vault) {
            Ok(()) => cx.quit(),
            Err(error) => self.set_status(error, cx),
        }
    }

    pub(super) fn update_notice(&self, cx: &Context<Self>) -> Option<Div> {
        let colors = &cx.theme().colors;
        let notice = match &self.updates.status {
            Status::Installing => {
                small_label("Downloading and installing update…", colors.fg_muted)
            }
            Status::Available(update, error) => {
                let can_install = self.updates.appimage.is_some() && update.can_verify;
                let url = update.url.clone();
                column()
                    .gap_1()
                    .child(
                        row()
                            .flex_wrap()
                            .gap_2()
                            .child(format!("Twome {} is available", update.version))
                            .when(can_install, |row| {
                                row.child(
                                    Button::new("install-update", "Update")
                                        .size(ControlSize::Sm)
                                        .primary()
                                        .on_click(cx.listener(|view, _, _, cx| {
                                            view.install_update(cx);
                                        })),
                                )
                            })
                            .child(
                                Button::new("view-release", "View release")
                                    .size(ControlSize::Sm)
                                    .variant(ButtonVariant::Ghost)
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                            ),
                    )
                    .when_some(error.as_ref(), |notice, error| {
                        notice.child(small_label(error.clone(), colors.danger))
                    })
            }
            Status::Installed(version) => row()
                .flex_wrap()
                .gap_2()
                .child(format!("Twome {version} installed. Restart to finish."))
                .child(
                    Button::new("restart-updated", "Restart Twome")
                        .size(ControlSize::Sm)
                        .primary()
                        .on_click(cx.listener(|view, _, _, cx| view.restart_after_update(cx))),
                ),
            _ => return None,
        };
        Some(notice)
    }

    pub(super) fn update_settings(&self, cx: &Context<Self>) -> Div {
        let colors = &cx.theme().colors;
        let workspace = cx.weak_entity();
        let status = match &self.updates.status {
            Status::Checking => Some(small_label("Checking for updates…", colors.fg_muted)),
            Status::Current => Some(small_label("No newer release found.", colors.fg_muted)),
            Status::Failed(error) => Some(small_label(error.clone(), colors.danger)),
            _ => self.update_notice(cx),
        };
        column()
            .gap_2()
            .child(small_label("Updates", colors.fg_muted))
            .child(
                row()
                    .justify_between()
                    .gap_2()
                    .child(format!("Running version {}", updates::VERSION))
                    .child(
                        Button::new("check-for-updates", "Check for updates")
                            .size(ControlSize::Sm)
                            .disabled(
                                matches!(self.updates.status, Status::Checking)
                                    || self.updates.pending_restart(),
                            )
                            .on_click(cx.listener(|view, _, _, cx| view.check_for_update(cx))),
                    ),
            )
            .child(
                Switch::new("include-prereleases", self.updates.include_prereleases)
                    .label("Include prereleases")
                    .disabled(self.updates.pending_restart())
                    .on_change(move |include, _, cx| {
                        let _ = workspace.update(cx, |view, cx| {
                            view.set_include_prereleases(include, cx);
                        });
                    }),
            )
            .children(status)
    }
}
