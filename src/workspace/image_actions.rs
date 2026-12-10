use std::{
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use anyhow::{Context as _, Result, ensure};
use ely_core::{layout::ScrollArea, primitives::IconName, theme::ActiveTheme};
use ely_documents::MarkdownBlock;
use gpui::{
    AnyElement, App, ClipboardItem, Context, Div, ElementId, IntoElement, MouseButton,
    MouseDownEvent, ObjectFit, ParentElement, RenderOnce, Stateful, Styled, WeakEntity, Window,
    div, img, prelude::*, px,
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::{
    config::corner_radius,
    templates,
    vault::{Kind, explicit_relative_url, markdown_link},
};

use super::{
    Form, Workspace,
    context_menu::Action,
    markdown_images::{MarkdownPicture, image_file, remote_url},
    references::DrawImage,
    view::{column, icon_button, row},
};

#[derive(Clone)]
pub(super) struct ImagePreview {
    slot: usize,
    alt: String,
    url: String,
    base: Arc<Path>,
    file: Option<PathBuf>,
}

impl ImagePreview {
    fn original_url(&self) -> Option<String> {
        if let Some(file) = &self.file {
            let path = file.to_str()?;
            let encoded = path
                .split('/')
                .map(|part| utf8_percent_encode(part, NON_ALPHANUMERIC).to_string())
                .collect::<Vec<_>>()
                .join("/");
            return Some(format!("file://{encoded}"));
        }
        remote_url(&self.url)
    }
}

#[derive(Clone)]
enum ImageSource {
    Markdown {
        page: PathBuf,
        offset: Option<usize>,
        link: Option<String>,
    },
    Cover(PathBuf),
}

#[derive(Clone)]
pub(super) struct InlineImage {
    slot: usize,
    page: PathBuf,
    syntax: Range<usize>,
    removal: Range<usize>,
    written: String,
    alt: String,
    url: String,
    title: String,
}

impl InlineImage {
    fn at(
        source: &str,
        slot: usize,
        page: PathBuf,
        offset: usize,
        url: &str,
        alt: &str,
    ) -> Option<Self> {
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_MATH
            | Options::ENABLE_DEFINITION_LIST
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_HEADING_ATTRIBUTES;
        let mut enclosing_link = None;
        for (event, range) in Parser::new_ext(source, options).into_offset_iter() {
            if range.start > offset {
                break;
            }
            match event {
                Event::Start(Tag::Link { .. }) => enclosing_link = Some(range),
                Event::End(TagEnd::Link) => enclosing_link = None,
                Event::Start(Tag::Image {
                    dest_url, title, ..
                }) if range.start == offset && dest_url.as_ref() == url => {
                    let removal = enclosing_link
                        .filter(|link| {
                            link.start <= range.start
                                && link.end >= range.end
                                && source[link.start..range.start]
                                    .strip_prefix('[')
                                    .is_some_and(|before| before.trim().is_empty())
                                && source[range.end..link.end].trim_start().starts_with(']')
                        })
                        .unwrap_or_else(|| range.clone());
                    let line_start = source[..removal.start].rfind('\n').map_or(0, |at| at + 1);
                    let line_end = source[removal.end..]
                        .find('\n')
                        .map_or(source.len(), |at| removal.end + at + 1);
                    let removal = if source[line_start..removal.start].trim().is_empty()
                        && source[removal.end..line_end].trim().is_empty()
                    {
                        line_start..line_end
                    } else {
                        removal
                    };
                    return Some(Self {
                        slot,
                        page,
                        syntax: range,
                        written: source[removal.clone()].into(),
                        removal,
                        alt: alt.into(),
                        url: url.into(),
                        title: title.into_string(),
                    });
                }
                _ => {}
            }
        }
        None
    }

    fn validate(&self, source: &str) -> Result<()> {
        ensure!(
            source.get(self.removal.clone()) == Some(self.written.as_str()),
            "The image markup changed. Open the image menu again."
        );
        Ok(())
    }

    fn markup(&self, alt: &str, url: &str) -> String {
        let url = url
            .replace('&', "&amp;")
            .replace('\\', "\\\\")
            .replace('<', "%3C")
            .replace('>', "%3E");
        let title = if self.title.is_empty() {
            String::new()
        } else {
            let text = self
                .title
                .replace('&', "&amp;")
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            format!(" \"{text}\"")
        };
        format!("!{}", markdown_link(alt, &format!("<{url}>{title}")))
    }
}

impl Workspace {
    pub(super) fn markdown_image_controls(
        &self,
        slot: usize,
        page: &Path,
        base: Arc<Path>,
        start: Option<usize>,
        source_offset: Rc<dyn Fn(usize) -> usize>,
        cx: &Context<Self>,
    ) -> DrawImage {
        let workspace = cx.weak_entity();
        let page = page.to_owned();
        Rc::new(move |id, block, body| {
            let MarkdownBlock::Image { alt, url, link, at } = block else {
                return body;
            };
            let preview = ImagePreview {
                slot,
                alt: alt.clone(),
                url: url.clone(),
                base: base.clone(),
                file: image_file(Some(&base), url),
            };
            let source = ImageSource::Markdown {
                page: page.clone(),
                offset: start.map(|start| start + source_offset(*at)),
                link: link.clone(),
            };
            image_control(id, preview, source, body, workspace.clone()).into_any_element()
        })
    }

    pub(super) fn wiki_cover_controls(
        &self,
        slot: usize,
        page: &Path,
        file: PathBuf,
        body: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        let preview = ImagePreview {
            slot,
            alt: "Wiki cover".into(),
            url: String::new(),
            base: Arc::from(Path::new("")),
            file: Some(file),
        };
        image_control(
            ("wiki-cover", slot).into(),
            preview,
            ImageSource::Cover(page.to_owned()),
            body,
            cx.weak_entity(),
        )
        .size_full()
        .into_any_element()
    }

    fn open_image_preview(
        &mut self,
        preview: ImagePreview,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.flush_inline(cx) {
            return;
        }
        self.clear_hover(preview.slot);
        self.context_menu = None;
        self.image_preview = Some(preview);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(super) fn close_image_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(preview) = self.image_preview.take() {
            self.focus_pane(preview.slot, window, cx);
        }
    }

    pub(super) fn image_preview_view(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let preview = self.image_preview.as_ref()?;
        let colors = &cx.theme().colors;
        let label = if preview.alt.is_empty() {
            "Image".into()
        } else {
            preview.alt.clone()
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .p_6()
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(gpui::black().opacity(0.7))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|view, _, window, cx| {
                                cx.stop_propagation();
                                view.close_image_preview(window, cx);
                            }),
                        ),
                )
                .child(
                    column()
                        .debug_selector(|| "image-preview".into())
                        .relative()
                        .occlude()
                        .size_full()
                        .max_w(px(1120.))
                        .max_h(px(920.))
                        .overflow_hidden()
                        .rounded(corner_radius(cx))
                        .bg(colors.surface)
                        .shadow_lg()
                        .child(
                            row()
                                .px_3()
                                .py_2()
                                .gap_3()
                                .justify_between()
                                .border_b_1()
                                .border_color(colors.border)
                                .child(div().min_w_0().truncate().child(label))
                                .child(icon_button(
                                    "close-image-preview",
                                    "Close image preview",
                                    IconName::X,
                                    cx,
                                    |view, window, cx| view.close_image_preview(window, cx),
                                )),
                        )
                        .child(div().flex_1().min_h_0().child(PreviewBody(preview.clone()))),
                )
                .into_any_element(),
        )
    }

    fn show_image_menu(
        &mut self,
        preview: &ImagePreview,
        source: &ImageSource,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = preview.clone();
        let slot = preview.slot;
        let mut actions = vec![Action::new(
            "Open image",
            IconName::Maximize2,
            move |view, window, cx| {
                view.open_image_preview(open.clone(), window, cx);
            },
        )];
        if let Some(address) = preview.original_url() {
            actions.push(Action::new(
                "Open original",
                IconName::ArrowUpRight,
                move |view, window, cx| {
                    cx.open_url(&address);
                    view.focus_pane(slot, window, cx);
                },
            ));
        }
        if let Some(file) = &preview.file {
            let file = file.clone();
            actions.push(Action::new(
                "Show in file manager",
                IconName::FolderOpen,
                move |view, window, cx| {
                    cx.reveal_path(&file);
                    view.focus_pane(slot, window, cx);
                },
            ));
        } else if let Some(url) = remote_url(&preview.url) {
            actions.push(Action::new(
                "Copy image address",
                IconName::Copy,
                move |view, window, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                    view.focus_pane(slot, window, cx);
                },
            ));
        }
        match source {
            ImageSource::Markdown { page, offset, link } => {
                if let Some(url) = link {
                    let page = page.clone();
                    let url = url.clone();
                    let slot = preview.slot;
                    actions.push(Action::new(
                        "Follow image link",
                        IconName::ExternalLink,
                        move |view, window, cx| {
                            view.follow(slot, &page, &url, window, cx);
                        },
                    ));
                }
                if let Some(offset) = offset
                    && let Ok(text) = self.image_source(preview.slot, page, cx)
                    && let Some(image) = InlineImage::at(
                        &text,
                        preview.slot,
                        page.clone(),
                        *offset,
                        &preview.url,
                        &preview.alt,
                    )
                {
                    actions.extend(inline_image_actions(image));
                }
            }
            ImageSource::Cover(page) => {
                let replace = page.clone();
                actions.push(Action::new(
                    "Change cover",
                    IconName::Image,
                    move |view, window, cx| {
                        view.pick_wiki_cover(slot, replace.clone(), window, cx);
                    },
                ));
                let remove = page.clone();
                let expected = preview.file.clone();
                let slot = preview.slot;
                actions.push(
                    Action::new("Remove cover", IconName::Trash2, move |view, window, cx| {
                        if let Err(error) =
                            view.remove_image_cover(&remove, expected.as_deref(), cx)
                        {
                            view.set_status(error, cx);
                        }
                        view.focus_pane(slot, window, cx);
                    })
                    .danger(),
                );
            }
        }
        self.clear_hover(preview.slot);
        self.show_context_actions(event, window, actions, cx);
    }

    fn image_source(&self, slot: usize, page: &Path, cx: &App) -> Result<String> {
        if let Some(editor) = self.panes[slot]
            .editors
            .get(page)
            .or_else(|| self.other_editor(slot, page))
        {
            return Ok(editor.input.read(cx).text().into());
        }
        let vault = self.vault.as_ref().context("Open a vault first")?;
        let entry = vault.entries.get(page).context("The page is missing")?;
        Ok(if entry.kind == Kind::Wiki {
            vault.editor_text(page, &entry.text)
        } else {
            templates::without_binding(&entry.text).into()
        })
    }

    fn change_inline_image(
        &mut self,
        image: &InlineImage,
        replacement: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let mut source = self.image_source(image.slot, &image.page, cx)?;
        image.validate(&source)?;
        let range = if replacement.is_some() {
            image.syntax.clone()
        } else {
            image.removal.clone()
        };
        let text = replacement.unwrap_or_default();
        if let Some(editor) = self.panes[image.slot]
            .editors
            .get(&image.page)
            .or_else(|| self.other_editor(image.slot, &image.page))
        {
            editor.input.update(cx, |input, cx| {
                let selection = input.selection();
                let shifted = |offset: usize| {
                    if offset <= range.start {
                        offset
                    } else {
                        range.start + text.len() + offset.saturating_sub(range.end)
                    }
                };
                let selection = shifted(selection.start)..shifted(selection.end);
                input.select(range, cx);
                input.insert(text, cx);
                input.select(selection, cx);
            });
        } else {
            source.replace_range(range, text);
            self.vault
                .as_mut()
                .context("Open a vault first")?
                .save_editor_text(&image.page, source)?;
        }
        cx.notify();
        Ok(())
    }

    pub(super) fn save_image_alt(&mut self, alt: &str, cx: &mut Context<Self>) -> Result<()> {
        let image = self
            .pending_image_edit
            .clone()
            .context("Choose an image to edit")?;
        if alt != image.alt {
            self.change_inline_image(&image, Some(&image.markup(alt, &image.url)), cx)?;
        }
        Ok(())
    }

    fn replace_inline_image(
        &mut self,
        image: InlineImage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pick_image(
            "Choose a replacement image",
            window,
            cx,
            move |view, replacement, window, cx| {
                image.validate(&view.image_source(image.slot, &image.page, cx)?)?;
                let vault = view.vault.as_mut().context("Open a vault first")?;
                let asset =
                    vault.store_image(replacement.format.extension(), &replacement.bytes)?;
                let absolute = vault.root.join(&asset);
                let markup = image.markup(&image.alt, &explicit_relative_url(&image.page, &asset));
                if let Err(error) = view.change_inline_image(&image, Some(&markup), cx) {
                    let _ = std::fs::remove_file(absolute);
                    return Err(error);
                }
                if view.panes[image.slot].editors.contains_key(&image.page) {
                    view.focus_pane(image.slot, window, cx);
                }
                Ok(())
            },
        );
    }

    fn remove_image_cover(
        &mut self,
        page: &Path,
        expected: Option<&Path>,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        if let Some(slot) = self
            .panes
            .iter()
            .position(|pane| pane.editors.contains_key(page))
        {
            ensure!(
                self.save_pane(slot, cx),
                "Save pending edits before removing the cover"
            );
        }
        let vault = self.vault.as_mut().context("Open a vault first")?;
        ensure!(
            vault.wiki_cover(page).as_deref() == expected,
            "The cover changed. Open its menu again."
        );
        vault.remove_wiki_cover(page)?;
        self.sync_renamed_editor(page, cx);
        Ok(())
    }
}

fn inline_image_actions(image: InlineImage) -> [Action; 3] {
    let edit = image.clone();
    let replace = image.clone();
    [
        Action::new(
            "Edit alt text",
            IconName::PenLine,
            move |view, window, cx| {
                view.show_form(edit.slot, Form::ImageAlt, window, cx);
                if view.form == Some((edit.slot, Form::ImageAlt)) {
                    view.pending_image_edit = Some(edit.clone());
                    view.form_input.update(cx, |input, cx| {
                        input.set_text(edit.alt.clone(), cx);
                        input.select(0..edit.alt.len(), cx);
                    });
                }
            },
        ),
        Action::new("Replace image", IconName::Image, move |view, window, cx| {
            view.replace_inline_image(replace.clone(), window, cx);
        }),
        Action::new("Remove image", IconName::Trash2, move |view, window, cx| {
            if let Err(error) = view.change_inline_image(&image, None, cx) {
                view.set_status(error, cx);
            }
            view.focus_pane(image.slot, window, cx);
        })
        .danger(),
    ]
}

fn image_control(
    id: ElementId,
    preview: ImagePreview,
    source: ImageSource,
    body: impl IntoElement,
    workspace: WeakEntity<Workspace>,
) -> Stateful<Div> {
    let menu_image = preview.clone();
    let menu_source = source.clone();
    let menu_workspace = workspace.clone();
    div()
        .id(id)
        .debug_selector(|| "image-control".into())
        .self_start()
        .max_w_full()
        .role(gpui::Role::Button)
        .aria_label(if preview.alt.is_empty() {
            "Open image".to_owned()
        } else {
            format!("Open image: {}", preview.alt)
        })
        .tab_index(0)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            let _ = menu_workspace.update(cx, |view, cx| {
                view.show_image_menu(&menu_image, &menu_source, event, window, cx);
            });
        })
        .on_click(move |event, window, cx| {
            cx.stop_propagation();
            let _ = workspace.update(cx, |view, cx| {
                if event.modifiers().secondary(cx)
                    && let ImageSource::Markdown {
                        page,
                        link: Some(url),
                        ..
                    } = &source
                {
                    view.follow(preview.slot, page, url, window, cx);
                } else {
                    view.open_image_preview(preview.clone(), window, cx);
                }
            });
        })
        .child(body)
}

#[derive(IntoElement)]
struct PreviewBody(ImagePreview);

impl RenderOnce for PreviewBody {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let preview = self.0;
        if let Some(file) = preview.file {
            let fallback = preview.alt.clone();
            return img(file)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .rounded(corner_radius(cx))
                .with_fallback(move || {
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(if fallback.is_empty() {
                            "Could not open image".into()
                        } else {
                            format!("Could not open image · {fallback}")
                        })
                        .into_any_element()
                })
                .into_any_element();
        }
        let picture = MarkdownPicture {
            id: "image-preview-picture".into(),
            alt: preview.alt,
            url: preview.url,
            base: Some(preview.base),
            radius: corner_radius(cx).into(),
        };
        ScrollArea::new("image-preview-scroll")
            .vertical()
            .size_full()
            .child(column().items_center().w_full().child(picture))
            .into_any_element()
    }
}
