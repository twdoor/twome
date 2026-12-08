use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

pub(crate) static DEFAULT_STYLE: RendererStyle = RendererStyle {
    width: None,
    drop_cap: None,
    scene_break: None,
    sections: BTreeMap::new(),
};

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RendererStyle {
    pub(crate) width: Option<f32>,
    drop_cap: Option<bool>,
    scene_break: Option<String>,
    sections: BTreeMap<String, SectionStyle>,
}

impl RendererStyle {
    pub(super) fn read(folder: &Path) -> Result<Self> {
        let source = match fs::read_to_string(folder.join("style.toml")) {
            Ok(source) => source,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).context("Read style.toml"),
        };
        Self::parse(&source).context("Read style.toml")
    }

    pub(super) fn parse(source: &str) -> Result<Self> {
        let style: Self = toml::from_str(source)?;
        if let Some(width) = style.width {
            ensure!(
                width.is_finite() && width > 0.,
                "width must be a positive number"
            );
        }
        if let Some(rule) = &style.scene_break {
            ensure!(
                !rule.chars().any(char::is_control),
                "scene_break must be on one line"
            );
        }
        for heading in style.sections.keys() {
            ensure!(
                !heading.is_empty()
                    && heading.trim() == heading
                    && !heading.chars().any(char::is_control),
                "section names must match the text of a Markdown heading"
            );
        }
        Ok(style)
    }

    pub(crate) fn markdown<'a>(&'a self, defaults: &'a Self) -> MarkdownStyle<'a> {
        MarkdownStyle {
            drop_cap: self.drop_cap.or(defaults.drop_cap).unwrap_or_default(),
            scene_break: self
                .scene_break
                .as_deref()
                .or(defaults.scene_break.as_deref())
                .filter(|rule| !rule.is_empty()),
            sections: &self.sections,
            default_sections: &defaults.sections,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct MarkdownStyle<'a> {
    pub(crate) drop_cap: bool,
    pub(crate) scene_break: Option<&'a str>,
    sections: &'a BTreeMap<String, SectionStyle>,
    default_sections: &'a BTreeMap<String, SectionStyle>,
}

impl MarkdownStyle<'_> {
    pub(crate) fn section(&self, heading: &str) -> Option<SectionStyle> {
        self.sections
            .get(heading)
            .or_else(|| self.default_sections.get(heading))
            .copied()
    }
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct SectionStyle {
    pub(crate) layout: SectionLayout,
    pub(crate) tone: SectionTone,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SectionLayout {
    #[default]
    Card,
    Fields,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum SectionTone {
    #[default]
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}
