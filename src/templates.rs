use std::{
    borrow::Cow,
    collections::{BTreeMap, btree_map::Entry as MapEntry},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::LazyLock,
};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

use crate::vault::{Entry, Kind, visible_path};

mod style;
pub(crate) use style::{
    DEFAULT_STYLE, MarkdownStyle, RendererStyle, SectionLayout, SectionStyle, SectionTone,
};

pub(crate) const CHAPTER_LIST: &str = "<!-- twome: chapter list -->";
const TEMPLATE_MARKER: &str = "<!-- twome: template ";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TemplateKey {
    Builtin(Kind),
    Local(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DocumentView {
    Markdown { prose: bool },
    Manuscript,
    Outline,
    Wiki,
}

impl DocumentView {
    pub(crate) const fn kind(self) -> Kind {
        match self {
            Self::Markdown { .. } => Kind::Text,
            Self::Manuscript => Kind::Manuscript,
            Self::Outline => Kind::Outline,
            Self::Wiki => Kind::Wiki,
        }
    }

    pub(crate) fn live(self) -> bool {
        matches!(self, Self::Markdown { .. } | Self::Wiki)
    }
}

enum Starter {
    Builtin(fn(&str) -> String),
    Local(String),
}

pub(crate) struct Template {
    pub(crate) id: Cow<'static, str>,
    name: Cow<'static, str>,
    default_folder: Cow<'static, str>,
    pub(crate) view: DocumentView,
    pub(crate) style: RendererStyle,
    starter: Starter,
}

impl Template {
    fn builtin(
        id: &'static str,
        view: DocumentView,
        starter: fn(&str) -> String,
        style: RendererStyle,
    ) -> Self {
        let kind = view.kind();
        Self {
            id: Cow::Borrowed(id),
            name: Cow::Borrowed(kind.label()),
            default_folder: Cow::Borrowed(kind.folder()),
            view,
            style,
            starter: Starter::Builtin(starter),
        }
    }

    pub(crate) fn default_folder(&self) -> &Path {
        Path::new(self.default_folder.as_ref())
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn action_label(&self, action: &str) -> String {
        match self.starter {
            Starter::Builtin(_) => format!("{action} {}", self.name.to_lowercase()),
            Starter::Local(_) => format!("{action} {}", self.name),
        }
    }

    pub(crate) fn start(&self, title: &str) -> String {
        match &self.starter {
            Starter::Builtin(start) => start(title),
            Starter::Local(markdown) => {
                format!("{TEMPLATE_MARKER}{} -->\n# {title}\n\n{markdown}", self.id)
            }
        }
    }
}

static TEXT: LazyLock<Template> = LazyLock::new(|| {
    Template::builtin(
        "twome.text",
        DocumentView::Markdown { prose: true },
        |title| format!("# {title}\n\n"),
        RendererStyle::parse(include_str!("templates/styles/text.toml"))
            .expect("built-in text style"),
    )
});
static MANUSCRIPT: LazyLock<Template> = LazyLock::new(|| {
    Template::builtin(
        "twome.manuscript",
        DocumentView::Manuscript,
        |title| {
            format!(
                "# {title}\n\n<!-- twome: manuscript -->\n{CHAPTER_LIST}\n\noutline =\n\n## Chapters\n"
            )
        },
        RendererStyle::parse(include_str!("templates/styles/manuscript.toml"))
            .expect("built-in manuscript style"),
    )
});
static OUTLINE: LazyLock<Template> = LazyLock::new(|| {
    Template::builtin(
        "twome.outline",
        DocumentView::Outline,
        |title| format!("# {title}\n\n<!-- twome: outline -->\n\n"),
        RendererStyle::default(),
    )
});
static WIKI: LazyLock<Template> = LazyLock::new(|| {
    Template::builtin(
        "twome.wiki",
        DocumentView::Wiki,
        |title| format!("# {title}\n\n<!-- twome: wiki -->\n\n*Also known as:*\n\n## Overview\n\n"),
        RendererStyle::default(),
    )
});

pub(crate) fn builtin(kind: Kind) -> &'static Template {
    match kind {
        Kind::Text => &TEXT,
        Kind::Manuscript => &MANUSCRIPT,
        Kind::Outline => &OUTLINE,
        Kind::Wiki => &WIKI,
    }
}

#[derive(Default)]
pub(crate) struct TemplateRegistry {
    local: Vec<Template>,
}

impl TemplateRegistry {
    pub(crate) fn load(config_dir: &Path) -> (Self, Vec<String>) {
        let directory = config_dir.join("plugins");
        let mut errors = Vec::new();
        let folders = match plugin_folders(&directory, &mut errors) {
            Ok(folders) => folders,
            Err(error) => return (Self::default(), vec![format!("{error:#}")]),
        };
        let mut local = BTreeMap::new();
        for folder in folders {
            match LocalManifest::read(&folder) {
                Ok(mut template) => match local.entry(template.id.to_string()) {
                    MapEntry::Vacant(entry) => {
                        match RendererStyle::read(&folder) {
                            Ok(style) => template.style = style,
                            Err(error) => errors.push(format!("{}: {error:#}", folder.display())),
                        }
                        entry.insert(template);
                    }
                    MapEntry::Occupied(entry) => errors.push(format!(
                        "{}: duplicate template ID {}",
                        folder.display(),
                        entry.key()
                    )),
                },
                Err(error) => errors.push(format!("{}: {error:#}", folder.display())),
            }
        }
        (
            Self {
                local: local.into_values().collect(),
            },
            errors,
        )
    }

    pub(crate) fn get(&self, key: TemplateKey) -> &Template {
        match key {
            TemplateKey::Builtin(kind) => builtin(kind),
            TemplateKey::Local(index) => &self.local[index],
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (TemplateKey, &Template)> {
        [Kind::Text, Kind::Manuscript, Kind::Outline, Kind::Wiki]
            .into_iter()
            .map(|kind| (TemplateKey::Builtin(kind), builtin(kind)))
            .chain(self.local())
    }

    pub(crate) fn local(&self) -> impl Iterator<Item = (TemplateKey, &Template)> {
        self.local
            .iter()
            .enumerate()
            .map(|(index, template)| (TemplateKey::Local(index), template))
    }

    pub(crate) fn view(&self, entry: &Entry) -> DocumentView {
        self.renderer(entry).0
    }

    pub(crate) fn renderer(&self, entry: &Entry) -> (DocumentView, &RendererStyle) {
        if entry.kind == Kind::Text
            && let Some((id, _)) = binding(&entry.text)
        {
            return self
                .local
                .binary_search_by(|template| template.id.as_ref().cmp(id))
                .map_or(
                    (DocumentView::Markdown { prose: false }, &DEFAULT_STYLE),
                    |index| {
                        let template = &self.local[index];
                        (template.view, &template.style)
                    },
                );
        }
        let template = builtin(entry.kind);
        (template.view, &template.style)
    }
}

fn plugin_folders(directory: &Path, errors: &mut Vec<String>) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("Read {}", directory.display())),
    };
    let mut folders = Vec::new();
    for entry in entries {
        let result = entry.and_then(|entry| Ok((entry.path(), entry.file_type()?)));
        match result {
            Ok((path, kind)) if kind.is_dir() => folders.push(path),
            Ok(_) => {}
            Err(error) => errors.push(format!("Read {}: {error}", directory.display())),
        }
    }
    folders.sort();
    Ok(folders)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LocalManifest {
    version: u32,
    id: String,
    name: String,
    default_folder: Option<String>,
}

impl LocalManifest {
    fn read(folder: &Path) -> Result<Template> {
        let manifest =
            fs::read_to_string(folder.join("plugin.toml")).context("Read plugin.toml")?;
        let manifest: Self = toml::from_str(&manifest).context("Parse plugin.toml")?;
        ensure!(
            manifest.version == 1,
            "Unsupported plugin version {}",
            manifest.version
        );
        ensure!(
            valid_id(&manifest.id),
            "Invalid template ID {}",
            manifest.id
        );
        ensure!(
            !manifest.id.starts_with("twome."),
            "Template ID {} is reserved",
            manifest.id
        );
        let name = manifest.name.trim();
        ensure!(
            !name.is_empty() && !name.chars().any(char::is_control),
            "Enter a template name on one line"
        );
        let default_folder = manifest
            .default_folder
            .as_deref()
            .unwrap_or(Kind::Text.folder());
        let default_folder = match default_folder.trim() {
            "." => "",
            path => {
                visible_path(path).context("Invalid default_folder")?;
                path
            }
        };
        let starter = fs::read_to_string(folder.join("starter.md")).context("Read starter.md")?;
        Ok(Template {
            id: Cow::Owned(manifest.id),
            name: Cow::Owned(name.to_owned()),
            default_folder: Cow::Owned(default_folder.to_owned()),
            view: DocumentView::Markdown { prose: false },
            style: RendererStyle::default(),
            starter: Starter::Local(starter),
        })
    }
}

fn valid_id(id: &str) -> bool {
    id.split('.').all(|segment| {
        let mut bytes = segment.bytes();
        bytes.next().is_some_and(|byte| byte.is_ascii_lowercase())
            && bytes.all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
            })
    })
}

pub(crate) fn binding(source: &str) -> Option<(&str, usize)> {
    let line = source.split_inclusive('\n').next()?;
    let id = line
        .trim_end()
        .strip_prefix(TEMPLATE_MARKER)?
        .strip_suffix(" -->")?;
    valid_id(id).then_some((id, line.len()))
}

pub(crate) fn prefix_len(source: &str) -> usize {
    binding(source).map_or(0, |(_, end)| end)
}

pub(crate) fn without_binding(source: &str) -> &str {
    &source[prefix_len(source)..]
}

// Keep the binding outside the editor buffer, including when a chapter is split.
pub(crate) fn restore_binding(source: &str, body: &mut String) -> usize {
    let prefix = &source[..prefix_len(source)];
    let separator = !prefix.is_empty() && !prefix.ends_with('\n');
    if separator {
        body.insert(0, '\n');
    }
    body.insert_str(0, prefix);
    prefix.len() + usize::from(separator)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_style_keeps_the_plugin_available_and_can_be_reloaded() {
        let config = tempfile::tempdir().unwrap();
        let folder = config.path().join("plugins/character-sheet");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("plugin.toml"),
            include_str!("../examples/plugins/character-sheet/plugin.toml"),
        )
        .unwrap();
        fs::write(folder.join("starter.md"), "## Overview\n").unwrap();
        let style_path = folder.join("style.toml");
        fs::write(&style_path, "width = -200").unwrap();

        let (registry, errors) = TemplateRegistry::load(config.path());
        let style = &registry.get(TemplateKey::Local(0)).style;
        assert!(style.width.is_none());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("style.toml") && errors[0].contains("positive"));

        fs::write(
            &style_path,
            include_str!("../examples/plugins/character-sheet/style.toml"),
        )
        .unwrap();
        let (registry, errors) = TemplateRegistry::load(config.path());
        let style = &registry.get(TemplateKey::Local(0)).style;
        assert!(errors.is_empty());
        assert_eq!(style.width, Some(740.));
        assert!(
            style
                .markdown(&DEFAULT_STYLE)
                .section("Overview")
                .is_some_and(|section| section.layout == SectionLayout::Fields)
        );
    }

    #[test]
    fn local_plugins_load_independently_and_cannot_replace_builtins() {
        let config = tempfile::tempdir().unwrap();
        let manifest =
            |id, version, name| format!("version = {version}\nid = \"{id}\"\nname = \"{name}\"\n");
        for (folder, contents) in [
            ("a-valid", manifest("local.example", 1, "Example")),
            ("b-duplicate", manifest("local.example", 1, "Duplicate")),
            ("c-reserved", manifest("twome.text", 1, "Override")),
            ("d-version", manifest("local.future", 2, "Future")),
            ("e-malformed", "bad TOML".to_owned()),
            (
                "f-path",
                format!(
                    "{}default_folder = \"../outside\"\n",
                    manifest("local.path", 1, "Path")
                ),
            ),
        ] {
            let folder = config.path().join("plugins").join(folder);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("plugin.toml"), contents).unwrap();
            fs::write(folder.join("starter.md"), "## Body\n").unwrap();
        }

        let (registry, errors) = TemplateRegistry::load(config.path());
        assert_eq!(registry.iter().count(), 5);
        assert_eq!(
            registry.get(TemplateKey::Builtin(Kind::Text)).id,
            "twome.text"
        );
        let plugin = registry.get(TemplateKey::Local(0));
        assert_eq!(plugin.name, "Example");
        assert_eq!(plugin.default_folder(), Path::new("Texts"));
        assert_eq!(
            plugin.start("Note"),
            "<!-- twome: template local.example -->\n# Note\n\n## Body\n"
        );
        assert_eq!(errors.len(), 5);
        for expected in [
            "duplicate template ID",
            "is reserved",
            "Unsupported plugin version",
            "Parse plugin.toml",
            "Invalid default_folder",
        ] {
            assert!(
                errors.iter().any(|error| error.contains(expected)),
                "{errors:#?}"
            );
        }
    }
}
