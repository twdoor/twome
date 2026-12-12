use std::time::Duration;

use gpui::{Context, Task, Window};

use super::{Workspace, edge_surface::Reveal};
use crate::templates::DocumentView;

#[derive(Default)]
pub(super) struct WritingTools {
    pub writing: bool,
    pub opacity: f32,
    shown: bool,
    fade: Reveal,
    idle: Option<Task<()>>,
}

impl Workspace {
    fn is_writing(&self) -> bool {
        let Some(vault) = &self.vault else {
            return false;
        };
        let mut writing = false;
        for pane in self.visible_panes() {
            let Some(entry) = pane.document().and_then(|path| vault.entries.get(path)) else {
                return false;
            };
            match self.templates.view(entry) {
                DocumentView::Manuscript | DocumentView::Markdown { .. } => writing = true,
                DocumentView::Outline => {}
                DocumentView::Wiki => return false,
            }
        }
        writing
    }

    pub(super) fn prepare_writing_tools(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let writing = self.is_writing();
        if self.tools.writing != writing {
            self.tools = WritingTools {
                writing,
                shown: true,
                opacity: 1.,
                ..Default::default()
            };
            self.tools.fade.open = true;
            self.sidebar.drawer = false;
            self.sidebar.reveal = Default::default();
            if writing {
                self.delay_hiding_tools(Duration::from_millis(1800), cx);
            }
        }
        let pinned = self.sidebar.drawer
            || (self.form.is_some() && self.chapter_form().is_none())
            || self.closing_form.is_some()
            || self
                .panes
                .iter()
                .any(|pane| pane.panel == Some(super::documents::SidePanel::Connections));
        self.tools.opacity =
            self.tools
                .fade
                .animate(!writing || pinned || self.tools.shown, window, cx);
    }

    pub(super) fn set_tools_visible(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.tools.idle = None;
        if self.tools.shown != shown {
            self.tools.shown = shown;
            cx.notify();
        }
    }

    pub(super) fn delay_hiding_tools(&mut self, delay: Duration, cx: &Context<Self>) {
        self.tools.idle = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update(cx, |view, cx| view.set_tools_visible(false, cx));
        }));
    }

    pub(super) fn toggle_writing_tools(&mut self, cx: &mut Context<Self>) {
        self.set_tools_visible(!self.tools.shown, cx);
    }

    pub(super) fn return_to_writing(&mut self, cx: &mut Context<Self>) {
        if self.tools.writing && self.form.is_none() {
            self.sidebar.drawer = false;
            for pane in &mut self.panes {
                pane.panel = None;
                pane.manuscript_panel.dismiss(None, cx);
            }
            self.set_tools_visible(false, cx);
            cx.notify();
        }
    }
}
