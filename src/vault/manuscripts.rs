use super::*;

pub(super) fn has_chapter_list(source: &str) -> bool {
    source.lines().any(|line| line.trim() == CHAPTER_LIST)
}

fn chapter_line<'a>(source: &'a str, chapter: &Chapter) -> &'a str {
    &source[chapter.line.clone()]
}

fn chapter_row_id<'a>(source: &'a str, chapter: &Chapter) -> Option<&'a str> {
    row_id(chapter_line(source, chapter))
}

fn with_row_id(line: &str, id: Option<&str>) -> String {
    let line = line.trim_end();
    let content = row_id(line).map_or(line, |old| {
        line.strip_suffix(&row_marker(old)).unwrap().trim_end()
    });
    id.map_or_else(
        || content.to_owned(),
        |id| format!("{content} {}", row_marker(id)),
    )
}

pub(super) fn manuscript_chapter_link(
    book: &Path,
    chapter: &Path,
    title: &str,
    row: Option<&str>,
) -> String {
    with_row_id(&full_wikilink(book, chapter, title), row)
}

fn put_lines_in_slots(
    source: &str,
    slots: &[Chapter],
    lines: impl IntoIterator<Item = String>,
) -> String {
    let mut lines = lines.into_iter();
    let mut updated = source.to_owned();
    let mut replacements: Vec<_> = slots
        .iter()
        .map(|slot| {
            let line = lines.next().unwrap();
            let original = chapter_line(source, slot);
            let ending = &original[original.trim_end_matches(['\r', '\n']).len()..];
            let line = match (chapter_list_prefix(original), chapter_list_prefix(&line)) {
                (Some(prefix), Some(replaced)) => format!("{prefix}{}", &line[replaced.len()..]),
                _ => line,
            };
            (slot.line.clone(), format!("{line}{ending}"))
        })
        .collect();
    while let Some((span, line)) = replacements.pop() {
        updated.replace_range(span, &line);
    }
    for line in lines {
        append_line(&mut updated, &line);
    }
    updated
}

impl Vault {
    pub(super) fn chapter_link(&self, book: &Path, chapter: &Path, row: Option<&str>) -> String {
        let title = &self.entries[chapter].title;
        manuscript_chapter_link(book, chapter, title, row)
    }

    pub(super) fn match_outline_row(
        &self,
        outline: &Outline,
        source: &str,
        chapter: &Path,
    ) -> Option<String> {
        let row = if let Some(row) = outline.chapter_row(chapter) {
            row
        } else {
            let title = &self.entries[chapter].title;
            let mut rows = (0..outline.rows.len())
                .filter(|&row| outline.title(row, source).eq_ignore_ascii_case(title));
            let row = rows.next()?;
            rows.next().is_none().then_some(row)?
        };
        outline.rows[row].id.clone()
    }

    pub fn materialize_chapters(&mut self, book: &Path) -> Result<()> {
        let changes = self.chapter_list_changes(book)?;
        self.save_chapter_changes(&changes)
    }

    pub(super) fn stage_chapter_list(&mut self, book: &Path) -> Result<()> {
        for change in self.chapter_list_changes(book)? {
            self.index_entry(change.path, change.after);
        }
        Ok(())
    }

    fn chapter_list_changes(&self, book: &Path) -> Result<Vec<ChapterChange>> {
        let entry = self
            .entries
            .get(book)
            .context("The manuscript is missing")?;
        if entry.kind != Kind::Manuscript || self.is_export(book) || has_chapter_list(&entry.text) {
            return Ok(Vec::new());
        }
        let source = &entry.text;
        let outline_change = self.outline(book).map(|path| {
            let after = Outline::read(self, &path).with_row_ids(&self.entries[&path].text);
            self.chapter_change(&path, after)
        });
        let plan = outline_change
            .as_ref()
            .map(|change| Outline::parse(self, &change.path, &change.after));
        let explicit = self.explicit_chapters(book);
        let mut lines =
            self.chapters(book)
                .iter()
                .map(|chapter| {
                    if let Some(path) = &chapter.path {
                        let id = plan.as_ref().zip(outline_change.as_ref()).and_then(
                            |(plan, change)| self.match_outline_row(plan, &change.after, path),
                        );
                        if let Some(slot) = explicit.iter().find(|item| {
                            item.path.as_ref() == Some(path) && item.title == chapter.title
                        }) {
                            return with_row_id(chapter_line(source, slot), id.as_deref());
                        }
                        return format!(
                            "- {}",
                            manuscript_chapter_link(book, path, &chapter.title, id.as_deref())
                        );
                    }
                    chapter_line(source, chapter).trim_end().to_owned()
                })
                .collect::<Vec<_>>();

        for line in &mut lines {
            if chapter_list_prefix(line).is_none() {
                *line = format!("- {line}");
            }
        }
        // Duplicate links inherited from the outline can have more old slots than effective chapters.
        lines.resize(lines.len().max(explicit.len()), String::new());
        let remaining = lines.split_off(explicit.len());
        let mut updated = put_lines_in_slots(source, &explicit, lines);
        for line in remaining {
            let link = &line[chapter_list_prefix(&line).unwrap_or("").len()..];
            insert_manuscript_link(&mut updated, link);
        }
        append_line(&mut updated, "");
        append_line(&mut updated, CHAPTER_LIST);
        let mut changes = vec![self.chapter_change(book, updated)];
        changes.extend(outline_change);
        Ok(changes)
    }

    pub(super) fn attach_manuscript_chapter(&mut self, book: &Path, chapter: &Path) -> Result<()> {
        self.materialize_chapters(book)?;
        let chapters = self.explicit_chapters(book);
        ensure!(
            chapters
                .iter()
                .all(|item| item.path.as_deref() != Some(chapter)),
            "This chapter is already in the manuscript"
        );
        let mut source = self.entries[book].text.clone();
        let mut changes = Vec::new();
        let mut linked_books = BTreeMap::new();
        let mut row = None;
        for (index, path) in self.outlines(book).into_iter().enumerate() {
            let (change, id) =
                self.attach_chapter_to_outline(&path, chapter, &self.entries[chapter].title)?;
            if index == 0
                && chapters
                    .iter()
                    .all(|item| chapter_row_id(&source, item) != Some(&id))
            {
                row = Some(id.clone());
            }
            for other in self.outline_manuscripts(&path).filter(|other| {
                other.as_path() != book
                    && !self.is_export(other)
                    && has_chapter_list(&self.entries[*other].text)
            }) {
                let primary = self.outline(other).as_deref() == Some(path.as_path());
                linked_books
                    .entry(other.clone())
                    .and_modify(|previous| {
                        if primary {
                            *previous = Some(id.clone());
                        }
                    })
                    .or_insert_with(|| primary.then(|| id.clone()));
            }
            changes.push(change);
        }
        insert_manuscript_link(
            &mut source,
            &self.chapter_link(book, chapter, row.as_deref()),
        );
        for (other, id) in linked_books {
            let chapters = self.explicit_chapters(&other);
            if chapters
                .iter()
                .any(|item| item.path.as_deref() == Some(chapter))
            {
                continue;
            }
            let mut source = self.entries[&other].text.clone();
            if id.as_deref().is_some_and(|id| {
                chapters
                    .iter()
                    .any(|item| chapter_row_id(&source, item) == Some(id))
            }) {
                continue;
            }
            insert_manuscript_link(
                &mut source,
                &self.chapter_link(&other, chapter, id.as_deref()),
            );
            changes.push(self.chapter_change(&other, source));
        }
        changes.push(self.chapter_change(book, source));
        self.save_chapter_changes(&changes)
    }

    pub(super) fn attach_chapter_to_outline(
        &self,
        outline: &Path,
        chapter: &Path,
        title: &str,
    ) -> Result<(ChapterChange, String)> {
        let source = &self.entries[outline].text;
        let mut updated = Outline::read(self, outline).with_row_ids(source);
        let plan = Outline::parse(self, outline, &updated);
        let id = if let Some(row) = plan.chapter_row(chapter) {
            plan.rows[row].id.clone().unwrap()
        } else {
            let link = full_wikilink(outline, chapter, title);
            if let Some(row) = self
                .entries
                .contains_key(chapter)
                .then(|| self.match_outline_row(&plan, &updated, chapter))
                .flatten()
                .and_then(|id| {
                    plan.rows
                        .iter()
                        .position(|row| row.id.as_ref() == Some(&id))
                })
            {
                updated = plan.attach(&updated, row, &link)?;
                plan.rows[row].id.clone().unwrap()
            } else {
                updated = plan.add(&updated, None, &format!("{title} {link}"))?;
                let plan = Outline::parse(self, outline, &updated);
                updated = plan.with_row_ids(&updated);
                Outline::parse(self, outline, &updated)
                    .rows
                    .last()
                    .and_then(|row| row.id.clone())
                    .context("Could not add an outline row")?
            }
        };
        Ok((self.chapter_change(outline, updated), id))
    }

    pub(super) fn link_manuscript_outline(&mut self, book: &Path, outline: &Path) -> Result<()> {
        self.materialize_chapters(book)?;
        let previous = self.outline(book);
        let primary = previous.as_deref().is_none_or(|path| path == outline);
        let source = &self.entries[book].text;
        let updated_outline =
            Outline::read(self, outline).with_row_ids(&self.entries[outline].text);
        let plan = Outline::parse(self, outline, &updated_outline);
        let chapters = self.explicit_chapters(book);
        let mut matched = HashSet::new();
        let mut updated = if previous.is_none() {
            let lines = chapters.iter().map(|chapter| {
                let row = chapter
                    .path
                    .as_ref()
                    .and_then(|path| self.match_outline_row(&plan, &updated_outline, path))
                    .filter(|id| matched.insert(id.clone()));
                with_row_id(chapter_line(source, chapter), row.as_deref())
            });
            put_lines_in_slots(source, &chapters, lines)
        } else {
            source.clone()
        };
        if !self.outlines(book).iter().any(|path| path == outline) {
            let link = self.wikilink(book, outline)?;
            if let Some(range) = outline_field(&updated) {
                let separator = if updated[range.clone()].ends_with('=') {
                    " "
                } else {
                    ", "
                };
                updated.insert_str(range.end, &format!("{separator}{link}"));
            } else if section(&updated, "Outline").is_some() {
                insert_in_section(&mut updated, "Outline", &format!("- {link}"));
            } else {
                set_outline_field(&mut updated, &link);
            }
        }
        updated = self.add_outline_chapters(book, updated, &plan, primary, None);
        self.save_chapter_changes(&[
            self.chapter_change(book, updated),
            self.chapter_change(outline, updated_outline),
        ])
    }

    fn add_outline_chapters(
        &self,
        book: &Path,
        mut source: String,
        plan: &Outline,
        primary: bool,
        previous: Option<&[PathBuf]>,
    ) -> String {
        let chapters = self.explicit_chapters_in(book, &source);
        let mut existing: HashSet<_> = chapters
            .iter()
            .filter_map(|chapter| chapter.path.clone())
            .collect();
        let mut occupied: HashSet<_> = chapters
            .iter()
            .filter_map(|chapter| chapter_row_id(&source, chapter).map(str::to_owned))
            .collect();
        for row in &plan.rows {
            let id = primary.then_some(row.id.as_deref()).flatten();
            for chapter in &row.chapters {
                if previous.is_some_and(|paths| paths.contains(chapter)) {
                    continue;
                }
                let row_occupied = id.is_some_and(|id| occupied.contains(id));
                if row_occupied && previous.is_none() {
                    break;
                }
                if existing.insert(chapter.clone()) {
                    let id = id.filter(|_| !row_occupied);
                    insert_manuscript_link(&mut source, &self.chapter_link(book, chapter, id));
                    occupied.extend(id.map(str::to_owned));
                    if previous.is_none() {
                        break;
                    }
                }
            }
        }
        source
    }

    pub fn import_outline_chapters(&mut self, book: &Path) -> Result<()> {
        let outlines = self.outlines(book);
        ensure!(!outlines.is_empty(), "Link an outline first");
        for outline in outlines {
            self.link_manuscript_outline(book, &outline)?;
        }
        Ok(())
    }

    pub fn save_outline(&mut self, path: &Path, text: String) -> Result<()> {
        let mut changes = Vec::new();
        let before = self.outline_chapters(path);
        let plan = Outline::parse(self, path, &text);
        let books: Vec<_> = self
            .outline_manuscripts(path)
            .filter(|book| !self.is_export(book) && has_chapter_list(&self.entries[*book].text))
            .cloned()
            .collect();
        let text = if !books.is_empty()
            && plan
                .rows
                .iter()
                .flat_map(|row| &row.chapters)
                .any(|chapter| !before.contains(chapter))
        {
            let text = plan.with_row_ids(&text);
            let plan = Outline::parse(self, path, &text);
            for book in books {
                let updated = self.add_outline_chapters(
                    &book,
                    self.entries[&book].text.clone(),
                    &plan,
                    self.outline(&book).as_deref() == Some(path),
                    Some(&before),
                );
                changes.push(self.chapter_change(&book, updated));
            }
            text
        } else {
            text
        };
        changes.push(self.chapter_change(path, text));
        self.save_chapter_changes(&changes)
    }

    pub fn assign_outline_row(
        &mut self,
        book: &Path,
        chapter: usize,
        row: Option<usize>,
    ) -> Result<()> {
        self.materialize_chapters(book)?;
        let outline = self.outline(book).context("Link an outline first")?;
        let source = &self.entries[book].text;
        let chapters = self.explicit_chapters(book);
        let chapter = chapters.get(chapter).context("The chapter list changed")?;
        let updated_outline =
            Outline::read(self, &outline).with_row_ids(&self.entries[&outline].text);
        let structure = Outline::parse(self, &outline, &updated_outline);
        let id = row
            .map(|row| {
                structure
                    .rows
                    .get(row)
                    .and_then(|row| row.id.as_deref())
                    .context("The outline row changed")
            })
            .transpose()?;
        ensure!(
            id.is_none()
                || chapters
                    .iter()
                    .all(|other| other.line == chapter.line || chapter_row_id(source, other) != id),
            "Another chapter in this manuscript already uses that row"
        );
        let line = chapter_line(source, chapter);
        let mut updated = source.clone();
        updated.replace_range(
            chapter.line.start..chapter.line.start + line.trim_end().len(),
            &with_row_id(line, id),
        );
        self.save_chapter_changes(&[
            self.chapter_change(book, updated),
            self.chapter_change(&outline, updated_outline),
        ])
    }

    pub fn apply_outline_order(&mut self, book: &Path) -> Result<()> {
        self.materialize_chapters(book)?;
        let outline = self.outline(book).context("Link an outline first")?;
        let source = &self.entries[book].text;
        let plan = Outline::read(self, &outline);
        let chapters = self.explicit_chapters(book);
        let mut lines: Vec<_> = chapters
            .iter()
            .map(|chapter| {
                let id = chapter_row_id(source, chapter);
                let order = id.and_then(|id| {
                    plan.rows
                        .iter()
                        .position(|row| row.id.as_deref() == Some(id))
                });
                (
                    order,
                    chapter_line(source, chapter)
                        .trim_end_matches(['\r', '\n'])
                        .to_owned(),
                )
            })
            .collect();

        // Keep drafts without a matched outline row in their current slots.
        let mut matched: Vec<_> = lines
            .iter()
            .filter_map(|(order, line)| Some(((*order)?, line.clone())))
            .collect();
        ensure!(
            !matched.is_empty(),
            "No manuscript chapters match outline rows"
        );
        matched.sort_by_key(|(order, _)| *order);
        let mut ordered = matched.into_iter();
        for (order, line) in &mut lines {
            if order.is_some() {
                *line = ordered.next().unwrap().1;
            }
        }
        let updated =
            put_lines_in_slots(source, &chapters, lines.into_iter().map(|(_, line)| line));
        self.save(book, updated)
    }

    pub fn move_chapter(&mut self, book: &Path, from: usize, to: usize) -> Result<()> {
        self.materialize_chapters(book)?;
        ensure!(
            !self.is_export(book),
            "Convert the manuscript to chapter links first"
        );
        let source = &self.entries[book].text;
        let chapters = self.explicit_chapters(book);
        ensure!(
            from < chapters.len() && to < chapters.len(),
            "The chapter list changed"
        );
        let mut lines: Vec<_> = chapters
            .iter()
            .map(|chapter| {
                chapter_line(source, chapter)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned()
            })
            .collect();
        let line = lines.remove(from);
        lines.insert(to, line);
        let updated = put_lines_in_slots(source, &chapters, lines);
        self.save(book, updated)
    }

    pub fn relink_chapter(&mut self, book: &Path, index: usize, chapter: &Path) -> Result<()> {
        self.materialize_chapters(book)?;
        ensure!(
            !self.is_export(book),
            "Convert the manuscript to chapter links first"
        );
        ensure!(
            self.entries
                .get(chapter)
                .is_some_and(|entry| entry.kind == Kind::Text),
            "Choose a text file"
        );
        let source = &self.entries[book].text;
        let chapters = self.explicit_chapters(book);
        ensure!(
            chapters
                .iter()
                .all(|item| item.path.as_deref() != Some(chapter)),
            "This chapter is already in the manuscript"
        );
        let slot = chapters
            .get(index)
            .filter(|item| item.path.is_none())
            .context("The chapter list changed")?;
        let link = written_links(chapter_line(source, slot))
            .into_iter()
            .next()
            .context("The chapter link changed")?;
        let mut updated = source.clone();
        updated.replace_range(
            slot.line.start + link.span.start..slot.line.start + link.span.end,
            &full_wikilink(book, chapter, &self.entries[chapter].title),
        );
        self.save(book, updated)
    }

    pub(super) fn next_listed_chapter(
        &self,
        book: &Path,
        chapters: &[Chapter],
        index: usize,
    ) -> Option<NextChapter> {
        let following = chapters[index + 1..]
            .iter()
            .find(|chapter| chapter.path.is_some());
        if let Some(path) = self.outline(book) {
            let plan = Outline::read(self, &path);
            let source = &self.entries[book].text;
            let row_number = |chapter| {
                chapter_row_id(source, chapter)
                    .and_then(|id| {
                        plan.rows
                            .iter()
                            .position(|row| row.id.as_deref() == Some(id))
                    })
                    .or_else(|| plan.chapter_row(chapter.path.as_deref()?))
            };
            if let Some(current) = row_number(&chapters[index]) {
                let end = following.map_or(Some(plan.rows.len()), row_number);
                if let Some(end) = end {
                    let occupied: HashSet<_> = chapters.iter().filter_map(row_number).collect();
                    for row in current + 1..end {
                        let candidate = &plan.rows[row];
                        let has_children = plan
                            .rows
                            .get(row + 1)
                            .is_some_and(|child| child.parent == Some(row));
                        if candidate.depth == plan.rows[current].depth
                            && !has_children
                            && !occupied.contains(&row)
                        {
                            let attachment = candidate
                                .chapters
                                .iter()
                                .find(|path| {
                                    !chapters
                                        .iter()
                                        .any(|chapter| chapter.path.as_ref() == Some(*path))
                                })
                                .cloned();
                            if attachment.is_none() && !candidate.chapters.is_empty() {
                                continue;
                            }
                            let mut title = plan.title(row, &self.entries[&path].text);
                            if title.is_empty()
                                && let Some(chapter) = &attachment
                            {
                                title.clone_from(&self.entries[chapter].title);
                            }
                            if !title.is_empty() {
                                return Some(NextChapter::Planned {
                                    outline: path,
                                    row,
                                    title,
                                    attachment,
                                });
                            }
                        }
                    }
                }
            }
        }
        let chapter = following?;
        Some(NextChapter::Linked {
            path: chapter.path.clone()?,
            title: chapter.title.clone(),
        })
    }
}
