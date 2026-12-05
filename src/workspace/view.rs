use std::{borrow::Cow, path::Path, rc::Rc};

use ely_core::{
    buttons::{Button, ButtonVariant, IconButton},
    forms::{ColorPicker, ColorSwatch, Combobox, Input, Slider, hex},
    layout::ScrollArea,
    overlays::Popover,
    primitives::{Icon, IconName},
    theme::{ActiveTheme, ControlSize, IconSize, TextSize},
};
use ely_documents::{MarkdownBlock, MarkdownReader, MarkdownRenderer, markdown_tree, mdast};
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, Hsla, IntoElement, KeyDownEvent, MouseButton,
    NavigationDirection, ParentElement, Render, SharedString, Styled, Window, anchored, div, point,
    prelude::*, px,
};

use super::{
    Form, Page, Workspace,
    documents::body_without_title,
    edge_surface::{slide_easing, slide_progress, top_edge_surface},
};
use crate::{
    config::{self, Preference},
    vault::{Kind, Vault, file_title, wiki_body, wiki_title},
};

pub(super) const TOOLBAR_HEIGHT: f32 = 46.;

pub(super) fn toolbar_panel(cx: &App) -> Div {
    column()
        .relative()
        .px_2()
        .pb_2()
        .child(top_edge_surface(cx))
}

struct ToolbarSlide {
    position: f32,
    animating: bool,
    closing: bool,
    panel: AnyElement,
}

impl IntoElement for ToolbarSlide {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl gpui::Element for ToolbarSlide {
    type RequestLayoutState = ();
    type PrepaintState = bool;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, ()) {
        (self.panel.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let offset = point(px(0.), bounds.size.height * (self.position - 1.));
        window.with_element_offset(offset, |window| self.panel.prepaint(window, cx));
        if self.closing {
            // Keep the retracting controls inert while leaving the document clickable.
            window.insert_hitbox(
                gpui::Bounds::new(bounds.origin + offset, bounds.size),
                gpui::HitboxBehavior::BlockMouse,
            );
        }
        self.animating
    }

    fn paint(
        &mut self,
        _: Option<&gpui::GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        _: gpui::Bounds<gpui::Pixels>,
        _: &mut (),
        animating: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.panel.paint(window, cx);
        if *animating {
            window.request_animation_frame();
        }
    }
}

pub(super) fn toolbar_panel_overlay() -> Div {
    div().absolute().inset_0().occlude()
}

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

pub(super) fn wiki_preview_paragraph(markdown: &str) -> Option<MarkdownBlock> {
    let tree = markdown_tree(markdown);
    let reader = MarkdownReader::joined(markdown, &tree);
    tree.children()?.iter().find_map(|node| {
        let mdast::Node::Paragraph(paragraph) = node else {
            return None;
        };
        let inline = reader.inline(&paragraph.children);
        (!inline.text.trim().is_empty()).then_some(MarkdownBlock::Paragraph(inline))
    })
}

pub(super) fn preview_excerpt(
    id: impl Into<gpui::ElementId>,
    excerpt: MarkdownBlock,
) -> MarkdownRenderer {
    MarkdownRenderer::blocks(id, Rc::from([excerpt]))
        .text_size(TextSize::Sm)
        .on_link(|_, _, _| {})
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
        let now = cx.background_executor().now();
        if self
            .closing_form
            .is_some_and(|exit| cx.reduce_motion() || slide_progress(exit.started, now) >= 1.)
        {
            self.closing_form = None;
            self.creation_fields = Default::default();
        }
        for slot in 0..if self.split { 2 } else { 1 } {
            self.sync_index_editor(slot, cx);
            self.sync_manuscript_editors(slot, window, cx);
        }
        let colors = cx.theme().colors.clone();
        let width = f32::from(window.viewport_size().width);
        let split_width = (width - 36.).max(1.);
        let minimum = 220_f32.min(split_width / 2.);
        let left_width = (split_width * self.split_fraction).clamp(minimum, split_width - minimum);
        let divider_center = px(left_width + 18.);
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
                    .or_else(|| self.closing_form.map(|exit| (exit.slot, exit.form)))
                    .filter(|(_, form)| {
                        !form.inline() && !form.wiki_inline() && *form != Form::RenameDocument
                    })
                    .map(|(slot, form)| {
                        if form == Form::PlaceDocument {
                            self.pane_chooser(divider_center, cx)
                        } else {
                            self.form_view(slot, form, window, cx)
                        }
                    }),
            )
    }
}

impl Workspace {
    pub(super) fn slide_from_toolbar(&self, panel: impl IntoElement, cx: &App) -> Div {
        let now = cx.background_executor().now();
        let closing = self.form.is_none();
        let (progress, position) = if closing && let Some(exit) = self.closing_form {
            let progress = slide_progress(exit.started, now);
            (progress, exit.from * (1. - slide_easing(progress)))
        } else {
            let progress = if cx.reduce_motion() {
                1.
            } else {
                slide_progress(self.form_opened_at, now)
            };
            (progress, slide_easing(progress))
        };
        column()
            .w_full()
            .items_center()
            .overflow_hidden()
            .child(ToolbarSlide {
                position,
                animating: progress < 1.,
                closing,
                panel: panel.into_any_element(),
            })
    }

    fn workspace_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if key == "escape" && !modifiers.modified() && self.form.is_some() {
            self.dismiss_popup(window, cx);
        } else if key == "escape" && !modifiers.modified() && self.close_wiki_block(self.active, cx)
        {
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
            .h(px(TOOLBAR_HEIGHT))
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
            })
            .child(div().flex_1())
            .child(
                div()
                    .id("command-panel-toggle")
                    .debug_selector(|| "command-panel-toggle".into())
                    .child(
                        IconButton::new("open-command-panel", IconName::Search)
                            .size(ControlSize::Sm)
                            .tooltip("Command panel (Ctrl+Space)")
                            .on_click(cx.listener(|view, _, window, cx| {
                                view.toggle_command_panel(window, cx);
                            })),
                    ),
            )
            .when(self.vault.is_some(), |bar| {
                bar.child(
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
                                    .when(!self.session.vaults.is_empty(), |actions| {
                                        actions.child(
                                            div()
                                                .id("continue-writing")
                                                .debug_selector(|| "continue-writing".into())
                                                .child(
                                                    Button::new("continue", "Continue")
                                                        .primary()
                                                        .icon(IconName::BookOpen)
                                                        .on_click(cx.listener(
                                                            |view, _, window, cx| {
                                                                view.continue_writing(window, cx);
                                                            },
                                                        )),
                                                ),
                                        )
                                    })
                                    .child(
                                        Button::new("browse-vault", "Open folder")
                                            .variant(if self.session.vaults.is_empty() {
                                                ButtonVariant::Primary
                                            } else {
                                                ButtonVariant::Secondary
                                            })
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
                                view.open_folder(&path, window, cx);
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
            .debug_selector(move || format!("pane-frame-{slot}"))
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
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(move |view, _, window, cx| {
                    if view.form.is_none() {
                        cx.stop_propagation();
                        view.travel(slot, false, window, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(move |view, _, window, cx| {
                    if view.form.is_none() {
                        cx.stop_propagation();
                        view.travel(slot, true, window, cx);
                    }
                }),
            )
            .child(match &pane.page {
                Page::Home => column()
                    .min_h_0()
                    .flex_1()
                    .child(self.pane_header(slot, vault, cx))
                    .child(self.vault_home(slot, vault, pane_width, cx))
                    .into_any_element(),
                Page::Wiki(folder) => self.wiki(slot, folder, None, vault, pane_width, cx),
                Page::Document(path) => {
                    if let Some((folder, _)) = self.wiki_context(slot) {
                        self.wiki(slot, folder, Some(path), vault, pane_width, cx)
                    } else {
                        column()
                            .min_h_0()
                            .flex_1()
                            .child(self.pane_header(slot, vault, cx))
                            .child(self.document(slot, path, vault, cx))
                            .into_any_element()
                    }
                }
            })
            .into_any_element()
    }

    pub(super) fn pane_header(&self, slot: usize, vault: &Vault, cx: &Context<Self>) -> Div {
        let pane = &self.panes[slot];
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
                    .map(|(forward, icon, label, pages)| {
                        icon_button(
                            ("history", slot * 2 + usize::from(forward)),
                            label,
                            icon,
                            cx,
                            move |view, window, cx| view.travel(slot, forward, window, cx),
                        )
                        .disabled(pages.is_empty())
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
            )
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
                            .child(
                                row()
                                    .flex_wrap()
                                    .gap_1()
                                    .child(button(
                                        "browse-vault-files",
                                        "Files",
                                        IconName::FolderOpen,
                                        cx,
                                        move |view, window, cx| {
                                            view.show_form(slot, Form::Files, window, cx)
                                        },
                                    ))
                                    .children(categories.map(|(kind, _, label, form)| {
                                        button(
                                            label,
                                            label,
                                            kind_icon(kind),
                                            cx,
                                            move |view, window, cx| {
                                                view.show_form(slot, form, window, cx)
                                            },
                                        )
                                    })),
                            ),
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
    ) -> gpui::Stateful<Div> {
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
    }

    pub(super) fn pick_row(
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
        let vault = self.vault.as_ref()?;
        let entry = vault.entries.get(&hover.path)?;
        let path = hover.path.clone();
        let location = hover.location;
        let colors = &cx.theme().colors;
        let body = if entry.kind == Kind::Wiki {
            Cow::Owned(wiki_body(&entry.text))
        } else {
            Cow::Borrowed(entry.text.as_str())
        };
        let title = wiki_title(&body).unwrap_or_else(|| file_title(&path));
        let body = body_without_title(&body, &[&entry.title, &title]);
        let excerpt = wiki_preview_paragraph(&vault.reading_markdown(&path, body));
        let viewport = window.viewport_size();
        let card = preview_card(cx)
            .id(("wiki-preview", slot))
            .debug_selector(|| "wiki-preview-card".into())
            .max_w((viewport.width - px(12.)).max(px(1.)))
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
            .when_some(excerpt, |card, excerpt| {
                card.child(
                    div()
                        .id("wiki-preview-body")
                        .debug_selector(|| "wiki-preview-excerpt".into())
                        .max_h((viewport.height - px(64.)).max(px(1.)))
                        .overflow_y_scroll()
                        .child(preview_excerpt(("wiki-preview-markdown", slot), excerpt)),
                )
            });
        Some(
            anchored()
                .position(location + point(px(4.), px(5.)))
                .child(card)
                .into_any_element(),
        )
    }

    fn dismiss_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.form;
        match form {
            Some((_, Form::CategoryDescription)) => {
                if self.flush_inline(cx) {
                    self.close_form(window, cx);
                }
            }
            Some((slot, Form::NewFolder | Form::MoveFiles)) => {
                self.cancel_file_form(slot, window, cx)
            }
            Some((slot, Form::RelinkChapter(_) | Form::AssignOutlineRow(_))) => {
                self.show_form(slot, Form::Contents, window, cx)
            }
            _ => self.close_form(window, cx),
        }
    }

    fn pane_chooser(&self, divider_center: gpui::Pixels, cx: &Context<Self>) -> AnyElement {
        let width = px(104.);
        div()
            .absolute()
            .inset_0()
            .when(self.form.is_some(), |layer| {
                layer.child(toolbar_panel_overlay())
            })
            .child(
                div()
                    .absolute()
                    .top(px(TOOLBAR_HEIGHT))
                    .left(divider_center - width / 2.)
                    .w(width)
                    .child(
                        self.slide_from_toolbar(
                            toolbar_panel(cx)
                                .id("pane-chooser")
                                .role(gpui::Role::Dialog)
                                .aria_label("Open in pane")
                                .debug_selector(|| "pane-chooser".into())
                                .child(
                                    row().justify_center().gap_2().py_2().children(
                                        [
                                            ("Open in left pane", IconName::PanelLeft),
                                            ("Open in right pane", IconName::PanelRight),
                                        ]
                                        .into_iter()
                                        .enumerate()
                                        .map(
                                            |(target, (label, glyph))| {
                                                icon_button(
                                                    ("place-document", target),
                                                    label,
                                                    glyph,
                                                    cx,
                                                    move |view, window, cx| {
                                                        view.place_document(target, window, cx)
                                                    },
                                                )
                                            },
                                        ),
                                    ),
                                ),
                            cx,
                        ),
                    ),
            )
            .into_any_element()
    }

    fn form_view(
        &self,
        slot: usize,
        form: Form,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        if form == Form::Commands {
            return self.command_panel_view(slot, window, cx).into_any_element();
        }
        let colors = &cx.theme().colors;
        let creation = form.creation();
        let docked = form == Form::Settings || creation;
        let title = match form {
            Form::Folder => "Open a vault".to_owned(),
            Form::NewVault => "Create a vault".to_owned(),
            Form::Files => "Files".to_owned(),
            Form::NewFolder => "New folder".to_owned(),
            Form::MoveFiles => "Move to folder".to_owned(),
            Form::DuplicateManuscript => "Duplicate manuscript with chapters".to_owned(),
            Form::RelinkChapter(_) => "Replace missing chapter link".to_owned(),
            Form::AssignOutlineRow(_) => "Assign outline row".to_owned(),
            Form::New(kind) => format!("Create {}", kind.label().to_lowercase()),
            Form::NewWiki => "Create wiki".to_owned(),
            Form::NewCategory => "Create category".to_owned(),
            Form::NewChapter => "Create chapter".to_owned(),
            Form::Contents => "Chapters".to_owned(),
            Form::LinkOutline => "Link an outline".to_owned(),
            Form::Attach(_) => "Attach a document".to_owned(),
            Form::InsertLink => "Insert a link".to_owned(),
            Form::Settings => "Settings".to_owned(),
            Form::ChapterBreak => "Chapter break".to_owned(),
            Form::OutlineDelete(_) => "Remove outline section?".to_owned(),
            Form::ConvertExport => "Convert exported manuscript".to_owned(),
            _ => unreachable!("outline fields render in their rows"),
        };
        let picker = matches!(
            form,
            Form::Attach(_) | Form::InsertLink | Form::LinkOutline | Form::RelinkChapter(_)
        );
        let settings = form == Form::Settings;
        let choice = matches!(
            form,
            Form::ChapterBreak | Form::Files | Form::AssignOutlineRow(_)
        );
        let body = column().px_5().py_4().gap_3();
        let body = match form {
            Form::Settings => body.child(self.settings_view(
                (f32::from(window.viewport_size().height) - 130.).max(120.),
                cx,
            )),
            Form::Contents => body.child(self.chapter_contents(slot, cx)),
            Form::Files => body.child(self.file_browser(slot, cx)),
            Form::AssignOutlineRow(chapter) => body.child(self.outline_row_choices(slot, chapter, cx)),
            Form::MoveFiles => body.child(Input::new(&self.form_input)).child(self.folder_choices(cx)),
            Form::ConvertExport => body.child(div().text_color(colors.fg_muted).child(
                "Replace the compiled export with links to the original chapters. The numbered export files stay on disk.",
            )),
            Form::OutlineDelete(_) => body.child(div().text_color(colors.fg_muted).child(
                "This removes the section, its notes, and its subsections from the outline. Linked document files stay in the vault.",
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
            Form::New(_) | Form::NewChapter | Form::NewWiki | Form::NewCategory => {
                let initial_label = match form {
                    Form::New(Kind::Manuscript) => "Outline (optional)",
                    Form::New(Kind::Outline) => "Starting sections (optional)",
                    Form::NewWiki | Form::NewCategory => "Description (optional)",
                    _ => "Starting text (optional)",
                };
                body.child(column().gap_1().child("Name").child(Input::new(&self.form_input)))
                    .children(self.creation_fields.destination.as_ref().map(|field| {
                        column().gap_1().child("Folder inside the vault").child(Input::new(field))
                    }))
                    .children(self.creation_fields.initial.as_ref().map(|field| {
                        column().gap_1().child(initial_label).child(Input::new(field))
                    }))
            }
            _ => body
                .when(form == Form::LinkOutline, |body| body.child(
                    div().text_color(colors.fg_muted).child("Chapters with matching outline rows will be associated with those rows.")
                ))
                .child(Input::new(&self.form_input))
                .when(picker, |body| body.child(self.picker_results(slot, form, cx))),
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .px_5()
            .when_else(
                docked,
                |layer| {
                    layer
                        .items_start()
                        .pt(px(TOOLBAR_HEIGHT))
                        .when(self.form.is_some(), |layer| {
                            layer.child(toolbar_panel_overlay().on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|view, _, window, cx| {
                                    window.prevent_default();
                                    cx.stop_propagation();
                                    view.dismiss_popup(window, cx);
                                }),
                            ))
                        })
                },
                |layer| {
                    layer
                        .items_center()
                        .bg(gpui::black().opacity(0.55))
                        .occlude()
                },
            )
            .child({
                let panel = if docked {
                    toolbar_panel(cx).occlude()
                } else {
                    column().bg(colors.overlay).rounded(px(5.)).shadow_lg()
                }
                .w_full()
                .max_w(px(match form {
                    Form::Settings => 530.,
                    Form::ChapterBreak => 310.,
                    Form::Files => 690.,
                    _ if picker => 550.,
                    _ => 460.,
                }))
                .child(
                    row()
                        .px_5()
                        .py_3()
                        .justify_between()
                        .when(!docked, |header| {
                            header.border_b_1().border_color(colors.border)
                        })
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            row()
                                .gap_2()
                                .when(settings, |actions| {
                                    actions.child(button(
                                        "config-file",
                                        "Show config",
                                        IconName::FolderOpen,
                                        cx,
                                        |view, _, cx| {
                                            cx.reveal_path(&view.config_dir.join("config.toml"))
                                        },
                                    ))
                                })
                                .child(
                                    IconButton::new("close-popup", IconName::X)
                                        .size(ControlSize::Sm)
                                        .tooltip("Close")
                                        .on_click(cx.listener(|view, _, window, cx| {
                                            view.dismiss_popup(window, cx)
                                        })),
                                ),
                        ),
                )
                .child(
                    body.children(
                        self.form_error
                            .as_ref()
                            .map(|message| div().text_color(colors.danger).child(message.clone())),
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
                                .when(!creation, |footer| {
                                    footer.border_t_1().border_color(colors.border)
                                })
                                .when(form == Form::Folder, |actions| {
                                    actions.child(icon_button(
                                        "browse-popup",
                                        "Browse",
                                        IconName::FolderOpen,
                                        cx,
                                        |view, window, cx| view.browse(window, cx),
                                    ))
                                })
                                .when(!creation, |footer| {
                                    footer.child(
                                        Button::new("cancel-popup", "Cancel")
                                            .size(ControlSize::Sm)
                                            .on_click(cx.listener(|view, _, window, cx| {
                                                view.dismiss_popup(window, cx)
                                            })),
                                    )
                                })
                                .child(
                                    Button::new(
                                        "submit-popup",
                                        match form {
                                            Form::Folder => "Open",
                                            Form::ConvertExport => "Convert",
                                            Form::MoveFiles => "Move",
                                            Form::DuplicateManuscript => "Duplicate",
                                            Form::OutlineDelete(_) => "Remove",
                                            _ => "Create",
                                        },
                                    )
                                    .primary()
                                    .size(ControlSize::Sm)
                                    .on_click(cx.listener(
                                        |view, _, window, cx| view.submit_form(window, cx),
                                    )),
                                ),
                        )
                    },
                );
                if docked {
                    self.slide_from_toolbar(panel, cx)
                } else {
                    panel
                }
            })
            .into_any_element()
    }

    fn chapter_contents(&self, slot: usize, cx: &Context<Self>) -> impl IntoElement {
        let vault = self.vault.as_ref().unwrap();
        let book = self.panes[slot].document().unwrap();
        let chapters = vault.chapters(book);
        let editable = !vault.is_export(book);
        let has_outline = editable && vault.outline(book).is_some();
        let count = chapters.len();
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
                let item = match chapter.path {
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
                    None => self
                        .pick_row(
                            format!("contents-missing-{index}"),
                            label,
                            IconName::Link,
                            Some("Missing file · Replace link".to_owned()),
                            cx,
                        )
                        .on_click(cx.listener(move |view, _, window, cx| {
                            view.show_form(slot, Form::RelinkChapter(index), window, cx);
                        }))
                        .into_any_element(),
                };
                row()
                    .gap_1()
                    .child(div().min_w_0().flex_1().child(item))
                    .when(has_outline, |row| {
                        row.child(
                            IconButton::new(("assign-outline-row", index), IconName::Link)
                                .size(ControlSize::Sm)
                                .tooltip("Assign outline row")
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.show_form(slot, Form::AssignOutlineRow(index), window, cx);
                                })),
                        )
                    })
                    .when(editable && count > 1, |row| {
                        row.child(
                            IconButton::new(("chapter-up", index), IconName::ArrowUp)
                                .size(ControlSize::Sm)
                                .tooltip("Move chapter up")
                                .disabled(index == 0)
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.reorder_chapter(
                                        slot,
                                        index,
                                        index.saturating_sub(1),
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            IconButton::new(("chapter-down", index), IconName::ArrowDown)
                                .size(ControlSize::Sm)
                                .tooltip("Move chapter down")
                                .disabled(index + 1 == count)
                                .on_click(cx.listener(move |view, _, window, cx| {
                                    view.reorder_chapter(slot, index, index + 1, window, cx);
                                })),
                        )
                    })
            }))
    }

    fn outline_row_choices(
        &self,
        slot: usize,
        chapter: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let vault = self.vault.as_ref().unwrap();
        let rows = self.panes[slot]
            .document()
            .and_then(|book| vault.outline(book))
            .map(|path| {
                let outline = crate::outline::Outline::read(vault, &path);
                let source = &vault.entries[&path].text;
                outline
                    .numbering()
                    .into_iter()
                    .enumerate()
                    .map(|(index, number)| {
                        let mut title = outline.title(index, source);
                        if title.is_empty()
                            && let Some(path) = outline.rows[index].chapters.first()
                        {
                            title = vault.entries[path].title.clone();
                        }
                        (Some(index), format!("{number}. {title}"))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        column()
            .id("assign-outline-rows")
            .max_h(px(320.))
            .overflow_y_scroll()
            .children(
                std::iter::once((None, "Clear outline row".to_owned()))
                    .chain(rows)
                    .map(|(index, title)| {
                        self.pick_row(
                            format!("assign-row/{index:?}"),
                            title,
                            IconName::List,
                            None,
                            cx,
                        )
                        .on_click(cx.listener(
                            move |view, _, window, cx| {
                                if !view.flush(cx) {
                                    return;
                                }
                                let book = view.panes[slot].document().unwrap().to_owned();
                                match view
                                    .vault
                                    .as_mut()
                                    .unwrap()
                                    .assign_outline_row(&book, chapter, index)
                                {
                                    Ok(()) => view.show_form(slot, Form::Contents, window, cx),
                                    Err(error) => view.set_status(error, cx),
                                }
                            },
                        ))
                    }),
            )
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
                    view.choose_link(slot, form, path.clone(), window, cx);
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
                                    column()
                                        .gap_2()
                                        .child(
                                            Combobox::new(
                                                "writing-font",
                                                &self.form_input,
                                                self.font_choices.iter().cloned(),
                                            )
                                            .selected(
                                                self.appearance.typography.writing_font.clone(),
                                            )
                                            .on_change(cx.listener(
                                                |view, font: &SharedString, _, cx| {
                                                    view.save_preference(
                                                        Preference::Font,
                                                        font,
                                                        cx,
                                                    );
                                                },
                                            )),
                                        )
                                        .child(
                                            div()
                                                .font_family(
                                                    self.appearance.typography.writing_font.clone(),
                                                )
                                                .text_size(cx.theme().text_size(TextSize::Lg))
                                                .text_color(colors.fg_muted)
                                                .child(ely_core::i18n::text(
                                                    cx,
                                                    "theme.size.sample",
                                                    &[],
                                                )),
                                        ),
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
                                    row()
                                        .gap_3()
                                        .child(
                                            div().w(px(122.)).child(
                                                Slider::new(preference.label(), f64::from(value))
                                                    .label(preference.label())
                                                    .range(f64::from(min), f64::from(max))
                                                    .step(step)
                                                    .on_change(move |value, _, cx| {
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
                                        .child(
                                            div()
                                                .w(px(66.))
                                                .text_right()
                                                .text_color(colors.fg_muted)
                                                .child(format!("{value} px")),
                                        ),
                                )
                        }),
                    ),
            )
            .child(
                column()
                    .gap_1()
                    .child(small_label("Palette", colors.fg_muted))
                    .children(
                        Preference::PALETTE.map(|preference| self.palette_setting(preference, cx)),
                    ),
            )
            .child(
                div()
                    .text_color(colors.fg_muted)
                    .child("Included theme files can override these preferences."),
            )
    }
    fn palette_setting(&self, preference: Preference, cx: &Context<Self>) -> Div {
        let color = self.appearance.palette_color(preference);
        let workspace = cx.weak_entity();
        row()
            .justify_between()
            .debug_selector(move || format!("settings-color-{}", preference.label()))
            .child(preference.label())
            .child(
                row()
                    .gap_2()
                    .child(
                        div()
                            .text_color(cx.theme().colors.fg_muted)
                            .child(hex(color.to_rgb())),
                    )
                    .child(Popover::with_opener(
                        ("palette-setting", preference as usize),
                        move |toggle| {
                            div()
                                .debug_selector(move || {
                                    format!("settings-swatch-{}", preference.label())
                                })
                                .child(
                                    ColorSwatch::new("swatch", color)
                                        .tooltip(format!(
                                            "Pick {}",
                                            preference.label().to_lowercase()
                                        ))
                                        .on_click(move |window, cx| toggle(window, cx)),
                                )
                        },
                        move |_, _, cx| {
                            column()
                                .debug_selector(|| "settings-color-popover".into())
                                .w(px(260.))
                                .gap_3()
                                .child(small_label(preference.label(), cx.theme().colors.fg))
                                .child(ColorPicker::new("picker", color).opaque().on_change(
                                    move |color, _, cx| {
                                        let value = hex(color.to_rgb());
                                        let _ = workspace.update(cx, |view, cx| {
                                            if value
                                                != hex(view
                                                    .appearance
                                                    .palette_color(preference)
                                                    .to_rgb())
                                            {
                                                view.save_preference(preference, &value, cx);
                                            }
                                        });
                                    },
                                ))
                        },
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
