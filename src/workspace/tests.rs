use super::*;
use crate::config::Preference;
use gpui::{KeyDownEvent, Keystroke, TestAppContext, px, size};

fn right_click(app: &mut gpui::VisualTestContext, position: gpui::Point<gpui::Pixels>) {
    let modifiers = gpui::Modifiers::default();
    app.simulate_mouse_move(position, None, modifiers);
    app.simulate_event(gpui::MouseDownEvent {
        position,
        modifiers,
        button: gpui::MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    app.simulate_event(gpui::MouseUpEvent {
        position,
        modifiers,
        button: gpui::MouseButton::Right,
        click_count: 1,
    });
}

fn read_test_session(directory: &Path) -> Session {
    let mut session = Session::load(directory).unwrap();
    let device = config::device_id(directory).unwrap();
    for history in &mut session.vaults {
        history.load_portable(&device).unwrap();
    }
    session
}

#[gpui::test]
fn settings_color_picker_floats_over_palette(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(None, config.path().to_owned(), window, cx)
    });
    handle
        .update(cx, |view, window, cx| {
            view.show_form(0, Form::Settings, window, cx)
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.dispatcher.advance_clock(Duration::from_millis(120));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let swatch = app.debug_bounds("settings-swatch-Background").unwrap();
    let next_row = app.debug_bounds("settings-color-Pane background").unwrap();
    app.simulate_click(swatch.center(), gpui::Modifiers::default());
    let picker = app.debug_bounds("settings-color-popover").unwrap();
    assert_eq!(
        app.debug_bounds("settings-color-Pane background").unwrap(),
        next_row
    );
    let before = config::Appearance::load(config.path())
        .unwrap()
        .palette_color(Preference::Background);
    app.simulate_click(
        gpui::point(picker.center().x, picker.top() + px(60.)),
        gpui::Modifiers::default(),
    );
    assert!(app.debug_bounds("settings-color-popover").is_some());
    let saved = config::Appearance::load(config.path())
        .unwrap()
        .palette_color(Preference::Background);
    assert_ne!(saved, before);
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.appearance.palette_color(Preference::Background), saved);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "escape");
    assert!(app.debug_bounds("settings-color-popover").is_none());
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.form, Some((0, Form::Settings)))
        })
        .unwrap();
    app.simulate_click(gpui::point(px(30.), px(400.)), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();
}

#[gpui::test]
fn settings_corner_radius_applies_and_persists(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(None, config.path().to_owned(), window, cx)
    });
    handle
        .update(cx, |view, window, cx| {
            view.show_form(0, Form::Settings, window, cx)
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.dispatcher.advance_clock(Duration::from_millis(120));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let slider = app.debug_bounds("settings-slider-Corner radius").unwrap();
    app.simulate_click(slider.center(), gpui::Modifiers::default());
    cx.simulate_keystrokes(handle.into(), "home");
    app.update(|window, cx| {
        assert_eq!(
            config::corner_radius(cx).to_pixels(window.rem_size()),
            px(0.)
        );
    });
    let saved = Appearance::load(config.path()).unwrap();
    assert_eq!(saved.layout.corner_radius, 0.);
}

#[gpui::test]
fn bookshelf_drag_persists_without_changing_vault_recency(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let first = directory.path().join("First draft");
    let second = directory.path().join("Research");
    fs::create_dir(&first).unwrap();
    fs::create_dir(&second).unwrap();
    // Load the format used before shelves existed.
    fs::write(
        config.path().join("session.toml"),
        format!("[[vaults]]\npath = {:?}\n[[vaults]]\npath = {:?}\n", first, second),
    )
    .unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(None, config.path().to_owned(), window, cx)
    });
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let modifiers = gpui::Modifiers::default();
    let add_vault = app.debug_bounds("add-vault-tile").unwrap().center();
    app.simulate_click(add_vault, modifiers);
    let menu = app.debug_bounds("context-menu-panel").unwrap();
    assert!(menu.contains(&app.debug_bounds("context-menu/open-folder/Open folder").unwrap().center()));
    assert!(menu.contains(&app.debug_bounds("context-menu/create-vault/New vault").unwrap().center()));
    cx.simulate_keystrokes(handle.into(), "escape");
    assert!(app.debug_bounds("context-menu-panel").is_none());

    let new_shelf = app.debug_bounds("new-shelf").unwrap().center();
    app.simulate_click(new_shelf, modifiers);
    let input = app.debug_bounds("shelf-name-input").unwrap();
    let shelf = app.debug_bounds("bookshelf-1").unwrap();
    assert_eq!(input.top(), shelf.top());
    assert_eq!(read_test_session(config.path()).shelves[1].name, "New shelf");
    handle
        .update(cx, |view, _, cx| {
            let input = view.form_input.read(cx);
            assert_eq!(input.text(), "New shelf");
            assert_eq!(input.selection(), 0.."New shelf".len());
        })
        .unwrap();
    cx.simulate_input(handle.into(), "In progress");
    cx.simulate_keystrokes(handle.into(), "enter");
    let drag = |app: &mut gpui::VisualTestContext, from, to| {
        app.simulate_mouse_move(from, None, modifiers);
        app.simulate_event(gpui::MouseDownEvent {
            position: from,
            modifiers,
            button: gpui::MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        });
        app.simulate_mouse_move(to, gpui::MouseButton::Left, modifiers);
        app.simulate_event(gpui::MouseUpEvent {
            position: to,
            modifiers,
            button: gpui::MouseButton::Left,
            click_count: 1,
        });
    };
    let first_book = format!("vault/{}", first.display()).leak();
    let second_book = format!("vault/{}", second.display()).leak();
    let from = app.debug_bounds(first_book).unwrap().center();
    let to = app.debug_bounds("bookshelf-1").unwrap().center();
    drag(&mut app, from, to);
    let from = app.debug_bounds(second_book).unwrap().center();
    let to = app.debug_bounds(first_book).unwrap().center();
    drag(&mut app, from, to);

    let session = read_test_session(config.path());
    assert_eq!(session.vaults[0].path, first);
    assert_eq!(session.shelves[1].name, "In progress");
    assert_eq!(session.shelves[1].vaults, [second.clone(), first.clone()]);
    assert!(session.shelves[0].vaults.is_empty());

    let position = app.debug_bounds("shelf-title-1").unwrap().center();
    app.simulate_click(position, modifiers);
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();
    app.simulate_event(gpui::MouseDownEvent {
        position,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 2,
        first_mouse: false,
    });
    app.simulate_event(gpui::MouseUpEvent {
        position,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 2,
    });
    let input = app.debug_bounds("shelf-name-input").unwrap();
    assert!((input.center().y - position.y).abs() < px(16.));
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(view.form, Some((0, Form::RenameShelf(1))));
            assert_eq!(view.form_input.read(cx).text(), "In progress");
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Writing");
    cx.simulate_keystrokes(handle.into(), "enter");
    assert_eq!(read_test_session(config.path()).shelves[1].name, "Writing");

    let shelf_options = app.debug_bounds("shelf-options-1").unwrap().center();
    app.simulate_click(shelf_options, modifiers);
    assert!(app.debug_bounds("context-menu-panel").is_some());
    let rename = app.debug_bounds("context-menu/rename-shelf/Rename shelf").unwrap().center();
    app.simulate_click(rename, modifiers);
    assert!(app.debug_bounds("context-menu-panel").is_none());
    assert!(app.debug_bounds("shelf-name-input").is_some());
    cx.simulate_keystrokes(handle.into(), "escape");

    let options_position = app.debug_bounds(second_book).unwrap().center();
    app.simulate_mouse_move(options_position, None, modifiers);
    app.simulate_event(gpui::MouseDownEvent {
        position: options_position,
        modifiers,
        button: gpui::MouseButton::Right,
        click_count: 1,
        first_mouse: false,
    });
    app.simulate_event(gpui::MouseUpEvent {
        position: options_position,
        modifiers,
        button: gpui::MouseButton::Right,
        click_count: 1,
    });
    let menu = app.debug_bounds("context-menu-panel").unwrap();
    handle
        .update(cx, |view, _, _| {
            assert!(view.vault.is_none());
            assert!(view.form.is_none());
        })
        .unwrap();
    let blue = app.debug_bounds("cover-color-Blue").unwrap().center();
    assert!(menu.contains(&blue));
    app.simulate_click(blue, modifiers);
    assert!(app.debug_bounds("context-menu-panel").is_none());

    let second_position = app.debug_bounds(second_book).unwrap().center();
    app.simulate_click(second_position, modifiers);
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.vault.as_ref().unwrap().root, second)
        })
        .unwrap();
    let session = read_test_session(config.path());
    assert_eq!(session.vaults[0].path, second);
    assert_eq!(session.vaults[0].cover_color(), Some(0x668ac3));
    assert_eq!(session.shelves[1].vaults, [second, first]);
}

#[gpui::test]
fn dashboard_tracks_saved_words_goal_and_focused_time(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let draft = vault.create(Kind::Text, "Draft").unwrap();
    vault.save(&draft, "Imported words.".into()).unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    handle.update(cx, |_, window, _| window.activate_window()).unwrap();
    let goal = app.debug_bounds("daily-word-goal").unwrap().center();
    app.simulate_click(goal, gpui::Modifiers::default());
    cx.simulate_input(handle.into(), "50");
    cx.simulate_keystrokes(handle.into(), "enter");

    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, draft.clone(), window, cx);
            view.start_editor(0, draft, None, window, cx);
            let editor = view.panes[0].writing_input().unwrap().clone();
            editor.update(cx, |input, cx| {
                let end = input.text().len();
                input.select(end..end, cx);
            });
        })
        .unwrap();
    cx.simulate_input(handle.into(), "\n\nThree **new** words.");
    cx.dispatcher.advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    app.deactivate_window();
    cx.dispatcher.advance_clock(Duration::from_secs(20));
    cx.run_until_parked();

    let session = read_test_session(config.path());
    let activity = session.vaults[0].activity_summary();
    let today = chrono::Local::now().date_naive();
    assert_eq!(activity.daily_goal, Some(50));
    assert_eq!(activity.words_on(today), 3);
    assert_eq!(activity.streak(today), 1);
    assert_eq!(activity.focused_millis, 3_000);

    handle
        .update(cx, |view, window, cx| {
            window.activate_window();
            view.vault_home_only(window, cx);
        })
        .unwrap();
    let words_left = app.debug_bounds("daily-word-goal").unwrap().center();
    app.simulate_click(words_left, gpui::Modifiers::default());
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(view.form, Some((0, Form::DailyGoal)));
            assert_eq!(view.form_input.read(cx).text(), "50");
        })
        .unwrap();
    cx.simulate_input(handle.into(), "100");
    cx.simulate_keystrokes(handle.into(), "escape");
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();
    assert_eq!(
        read_test_session(config.path()).vaults[0]
            .activity_summary()
            .daily_goal,
        Some(50)
    );
}

#[gpui::test]
fn vault_home_browses_one_category_in_a_grid(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    vault.create(Kind::Manuscript, "First").unwrap();
    vault.create(Kind::Manuscript, "Second").unwrap();
    let wiki = vault.create_wiki("World", "").unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let first = app.debug_bounds("home-card/Manuscripts/First.md").unwrap();
    let second = app.debug_bounds("home-card/Manuscripts/Second.md").unwrap();
    assert_eq!(first.top(), second.top());
    assert!(first.right() < second.left());
    assert!(app.debug_bounds("home-card/Wikis/World").is_none());
    let wikis = app.debug_bounds("home-category-Wikis").unwrap();
    app.simulate_click(wikis.center(), gpui::Modifiers::default());
    assert!(app.debug_bounds("home-card/Manuscripts/First.md").is_none());
    let world = app.debug_bounds("home-card/Wikis/World").unwrap();
    app.simulate_click(world.center(), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert!(view.panes[0].page == Page::Wiki(wiki))
        })
        .unwrap();
}

#[gpui::test]
fn enter_splits_chapters_and_standalone_texts(cx: &mut TestAppContext) {
    let vault_dir = tempfile::tempdir().unwrap();
    let config_dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(vault_dir.path()).unwrap();
    let manuscript = vault.create(Kind::Manuscript, "Book").unwrap();
    let chapter = vault.create(Kind::Text, "First").unwrap();
    let following = vault.create(Kind::Text, "Last").unwrap();
    vault.save(&chapter, "before après".into()).unwrap();
    vault.save(&following, "Existing prose.".into()).unwrap();
    vault.attach(&manuscript, &chapter).unwrap();
    vault.attach(&manuscript, &following).unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(vault_dir.path().to_owned()),
            config_dir.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, manuscript.clone(), window, cx);
            view.start_editor(0, chapter.clone(), Some(7), window, cx);
        })
        .unwrap();
    let current_text = |cx: &mut TestAppContext| {
        handle
            .update(cx, |view, _, cx| {
                view.panes[0]
                    .editor()
                    .unwrap()
                    .input
                    .read(cx)
                    .text()
                    .to_owned()
            })
            .unwrap()
    };

    cx.simulate_keystrokes(handle.into(), "enter backspace");
    assert_eq!(current_text(cx), "before après");
    cx.simulate_keystrokes(handle.into(), "enter enter backspace");
    assert_eq!(current_text(cx), "before après");
    cx.simulate_input(handle.into(), "typed");
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    assert_eq!(current_text(cx), "before après");
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert_eq!(current_text(cx), "before typedaprès");
    cx.simulate_keystrokes(handle.into(), "ctrl-z enter enter ctrl-z");
    assert_eq!(current_text(cx), "before après");
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert_eq!(current_text(cx), "before \n\n***\n\naprès");
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    assert_eq!(current_text(cx), "before après");
    cx.simulate_keystrokes(handle.into(), "enter");
    assert_eq!(current_text(cx), "before \n\naprès");
    gpui::VisualTestContext::from_window(handle.into(), cx).simulate_event(KeyDownEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
        is_held: true,
        prefer_character_input: false,
    });
    assert_eq!(current_text(cx), "before \n\naprès");
    cx.simulate_keystrokes(handle.into(), "enter");
    assert_eq!(current_text(cx), "before \n\n***\n\naprès");
    cx.simulate_keystrokes(handle.into(), "enter");
    assert_eq!(current_text(cx), "before après");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.form, Some((0, Form::ChapterBreak)));
            assert_eq!(view.next_manuscript_chapter(0).unwrap().title(), "Last");
        })
        .unwrap();
    assert_eq!(
        Vault::open(vault_dir.path())
            .unwrap()
            .chapters(&manuscript)
            .len(),
        2
    );
    cx.simulate_keystrokes(handle.into(), "backspace");
    assert_eq!(current_text(cx), "before après");
    cx.simulate_keystrokes(handle.into(), "enter enter enter left");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].editor().unwrap().path, following);
            assert!(view.form.is_none());
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "backspace");
    assert_eq!(current_text(cx), "before après");
    assert!(vault_dir.path().join(&following).is_file());
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].editor().unwrap().path, following);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    cx.simulate_keystrokes(handle.into(), "enter enter enter right");
    assert_eq!(current_text(cx), "après");

    let saved = Vault::open(vault_dir.path()).unwrap();
    let paths: Vec<_> = saved
        .chapters(&manuscript)
        .into_iter()
        .filter_map(|chapter| chapter.path)
        .collect();
    assert_eq!(
        paths,
        [
            chapter.clone(),
            PathBuf::from("Texts/Chapter 2.md"),
            following
        ]
    );
    assert_eq!(saved.entries[&chapter].text, "before ");
    assert_eq!(saved.entries[&paths[1]].text, "après");
    cx.simulate_keystrokes(handle.into(), "backspace");
    assert_eq!(current_text(cx), "before après");
    assert!(!vault_dir.path().join(&paths[1]).exists());
    assert_eq!(
        Vault::open(vault_dir.path())
            .unwrap()
            .chapters(&manuscript)
            .len(),
        2
    );
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert_eq!(current_text(cx), "après");
    assert!(vault_dir.path().join(&paths[1]).is_file());
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    assert_eq!(current_text(cx), "before après");

    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, chapter.clone(), window, cx);
            view.start_editor(0, chapter.clone(), Some(7), window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "shift-end");
    cx.simulate_input(handle.into(), "tail");
    cx.simulate_keystrokes(handle.into(), "left left left left enter enter");
    assert_eq!(current_text(cx), "before \n\n***\n\ntail");
    cx.simulate_keystrokes(handle.into(), "enter");
    handle
        .update(cx, |view, _, cx| {
            assert!(!view.split);
            assert_eq!(
                view.panes[0].document(),
                Some(Path::new("Texts/First - 2.md"))
            );
            assert_eq!(
                view.panes[0].editor().unwrap().input.read(cx).text(),
                "tail"
            );
        })
        .unwrap();
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(&chapter)).unwrap(),
        "before "
    );
    cx.simulate_keystrokes(handle.into(), "backspace");
    assert_eq!(current_text(cx), "before tail");
    assert!(!vault_dir.path().join("Texts/First - 2.md").exists());
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(view.panes[0].document(), Some(chapter.as_path()));
            assert_eq!(
                view.panes[0].editor().unwrap().input.read(cx).selection(),
                7..7
            );
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert_eq!(current_text(cx), "tail");
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    assert_eq!(current_text(cx), "before tail");
}

#[gpui::test]
fn manuscript_chapter_break_uses_outline_rows_instead_of_their_attachments(
    cx: &mut TestAppContext,
) {
    let vault_dir = tempfile::tempdir().unwrap();
    let config_dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(vault_dir.path()).unwrap();
    let book = vault.create(Kind::Manuscript, "Book").unwrap();
    let plan = vault.create(Kind::Outline, "Plan").unwrap();
    let draft = vault.create(Kind::Text, "Third").unwrap();
    let duplicate = vault.create(Kind::Text, "Chapter 4").unwrap();
    let later = vault.create(Kind::Text, "Later").unwrap();
    let source = "- Arc\n  - Third\n    Note\n    - → Third (text file)\n    - [[Chapter 4]]\n  - Planned\n- Next arc\n  - Later [[Later]]\n- Final arc\n  - Across arcs\n";
    vault.save(&plan, source.into()).unwrap();
    vault.save(&draft, "before after".into()).unwrap();
    vault.attach(&book, &plan).unwrap();
    vault.import_outline_chapters(&book).unwrap();
    let source = vault.entries[&plan].text.clone();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(vault_dir.path().to_owned()),
            config_dir.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, book.clone(), window, cx);
            view.start_editor(0, later.clone(), None, window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "backspace");
    handle
        .update(cx, |view, _, _| {
            assert!(
                !view
                    .vault
                    .as_ref()
                    .unwrap()
                    .chapters(&book)
                    .iter()
                    .any(|chapter| chapter.path.as_ref() == Some(&later))
            );
        })
        .unwrap();
    assert!(vault_dir.path().join(&later).is_file());
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(&plan)).unwrap(),
        source
    );
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert!(
        !Vault::open(vault_dir.path())
            .unwrap()
            .chapters(&book)
            .iter()
            .any(|chapter| chapter.path.as_ref() == Some(&later))
    );
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(&plan)).unwrap(),
        source
    );
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    handle
        .update(cx, |view, window, cx| {
            view.start_editor(0, draft.clone(), Some(7), window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "enter enter enter");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.next_manuscript_chapter(0).unwrap().title(), "Planned");
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "left");
    let planned = PathBuf::from("Texts/Planned.md");
    assert!(vault_dir.path().join(&planned).is_file());
    cx.simulate_keystrokes(handle.into(), "backspace");
    assert!(!vault_dir.path().join(&planned).exists());
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(&plan)).unwrap(),
        source
    );
    cx.simulate_keystrokes(handle.into(), "enter enter enter left");
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[0].editor().unwrap().path, planned);
            assert_eq!(
                view.panes[0].editors[&draft].input.read(cx).text(),
                "before after"
            );
            assert_eq!(
                view.vault
                    .as_ref()
                    .unwrap()
                    .next_chapter(&book, &planned)
                    .unwrap()
                    .title(),
                "Later"
            );
            view.start_editor(0, draft.clone(), Some(7), window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "enter enter enter right");
    let saved = Vault::open(vault_dir.path()).unwrap();
    let outline = Outline::read(&saved, &plan);
    let new = PathBuf::from("Texts/Chapter 2.md");
    let row = outline.chapter_row(&draft).unwrap();
    assert_eq!(outline.rows[row].chapters, [draft.clone(), duplicate]);
    assert!(outline.chapter_row(&new).is_some());
    assert!(outline.chapter_row(&planned).is_some());
    assert_eq!(
        saved.next_chapter(&book, &later).unwrap().title(),
        "Across arcs"
    );
    assert_eq!(saved.entries[&draft].text, "before ");
    assert_eq!(saved.entries[&new].text, "after");
    cx.simulate_keystrokes(handle.into(), "backspace");
    let restored = Vault::open(vault_dir.path()).unwrap();
    assert!(!restored.entries.contains_key(&new));
    assert_eq!(restored.entries[&draft].text, "before after");
    let restored_outline = Outline::read(&restored, &plan);
    assert!(restored_outline.chapter_row(&new).is_none());
    assert!(restored_outline.chapter_row(&planned).is_some());
    cx.simulate_keystrokes(handle.into(), "enter enter enter right");
    fs::write(vault_dir.path().join(&new), "Edited elsewhere").unwrap();
    cx.simulate_keystrokes(handle.into(), "backspace");
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(&new)).unwrap(),
        "Edited elsewhere"
    );

    handle
        .update(cx, |view, window, cx| {
            view.refresh(window, cx);
            view.show_document_rename(0, new.clone(), "Chapter 2", window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "A better name");
    cx.simulate_keystrokes(handle.into(), "enter");
    let renamed = Vault::open(vault_dir.path()).unwrap();
    assert_eq!(
        renamed
            .chapters(&book)
            .into_iter()
            .find(|chapter| chapter.path.as_ref() == Some(&new))
            .unwrap()
            .title,
        "A better name"
    );
}

#[gpui::test]
fn double_clicking_document_titles_renames_every_markdown_kind(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let documents = [
        (Kind::Text, "Draft", "Revision"),
        (Kind::Manuscript, "Book", "Final Book"),
        (Kind::Outline, "Plan", "Final Plan"),
        (Kind::Wiki, "Wize", "New Wize"),
    ]
    .map(|(kind, title, renamed)| (kind, vault.create(kind, title).unwrap(), title, renamed));
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1000.), px(680.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    for (_, path, title, renamed) in &documents {
        handle
            .update(cx, |view, window, cx| {
                view.open_document(0, path.clone(), window, cx);
            })
            .unwrap();
        let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
        let position = app.debug_bounds("document-title").unwrap().center();
        let modifiers = gpui::Modifiers::default();
        app.simulate_click(position, modifiers);
        handle
            .update(cx, |view, _, _| assert!(view.form.is_none()))
            .unwrap();
        app.simulate_event(gpui::MouseDownEvent {
            position,
            modifiers,
            button: gpui::MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        app.simulate_event(gpui::MouseUpEvent {
            position,
            modifiers,
            button: gpui::MouseButton::Left,
            click_count: 2,
        });
        handle
            .update(cx, |view, _, cx| {
                assert_eq!(view.form, Some((0, Form::RenameDocument)));
                assert_eq!(view.form_input.read(cx).text(), *title);
                let input = view.form_input.read(cx).bounds().unwrap();
                assert!((input.center().x - position.x).abs() <= px(2.));
                assert!(input.size.width < px(160.));
            })
            .unwrap();
        cx.simulate_input(handle.into(), renamed);
        cx.simulate_keystrokes(handle.into(), "enter");
        handle
            .update(cx, |view, _, _| assert!(view.form.is_none()))
            .unwrap();
    }

    let reopened = Vault::open(directory.path()).unwrap();
    for (kind, path, _, renamed) in documents {
        let entry = &reopened.entries[&path];
        assert_eq!(entry.kind, kind);
        assert_eq!(entry.title, renamed);
        assert!(directory.path().join(path).is_file());
    }
}

#[gpui::test]
fn adding_an_outline_keeps_drafts_and_renames_sync_across_views(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let book = vault.create(Kind::Manuscript, "Book").unwrap();
    let first = vault.create(Kind::Text, "First").unwrap();
    let second = vault.create(Kind::Text, "Second").unwrap();
    let third = vault.create(Kind::Text, "Third").unwrap();
    let plan = vault.create(Kind::Outline, "Plan").unwrap();
    vault
        .save(
            &plan,
            "- Second\n  Keep this note.\n- First [[First]]\n".into(),
        )
        .unwrap();
    for chapter in [&first, &second, &third] {
        vault.attach(&book, chapter).unwrap();
    }
    assert!(vault.outline(&book).is_none());
    assert_eq!(vault.chapters(&book).len(), 3);

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, book.clone(), window, cx);
            view.show_form(0, Form::Contents, window, cx);
            assert_eq!(view.form, Some((0, Form::Contents)));
            view.show_form(0, Form::LinkOutline, window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Plan");
    cx.simulate_keystrokes(handle.into(), "enter");
    handle
        .update(cx, |view, window, cx| {
            let vault = view.vault.as_ref().unwrap();
            assert_eq!(vault.outline(&book), Some(plan.clone()));
            assert_eq!(vault.outline_chapters(&plan), std::slice::from_ref(&first));
            assert!(vault.entries[&plan].text.contains("  Keep this note."));
            assert_eq!(vault.chapters(&book)[0].path.as_ref(), Some(&first));
            view.toggle_split(window, cx);
            view.open_document(1, first.clone(), window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Draft still open.");
    handle
        .update(cx, |view, window, cx| {
            view.show_document_rename(1, first.clone(), "First", window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Crossing");
    cx.simulate_keystrokes(handle.into(), "enter");
    handle
        .update(cx, |view, window, cx| {
            let vault = view.vault.as_ref().unwrap();
            assert_eq!(vault.entries[&first].title, "Crossing");
            assert!(vault.entries[&first].text.contains("Draft still open."));
            assert!(vault.entries[&plan].text.contains("- Crossing [[First]]"));
            assert_eq!(vault.chapters(&book)[0].title, "Crossing");
            view.show_document_rename(0, first.clone(), "Crossing", window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Harbour");
    cx.simulate_keystrokes(handle.into(), "enter");
    let vault = Vault::open(directory.path()).unwrap();
    assert_eq!(vault.entries[&first].title, "Harbour");
    assert!(vault.entries[&plan].text.contains("- Harbour [[First]]"));
    assert_eq!(vault.resolve(&plan, "First", true), Some(first.clone()));
    let standalone = vault.entries[&book]
        .text
        .replace("outline = [[Plan]]", "outline =");
    fs::write(directory.path().join(&book), standalone).unwrap();
    let vault = Vault::open(directory.path()).unwrap();
    assert_eq!(
        vault
            .chapters(&book)
            .into_iter()
            .map(|chapter| chapter.path.unwrap())
            .collect::<Vec<_>>(),
        [first, second, third]
    );
    assert_eq!(vault.chapters(&book)[0].title, "Harbour");
}

#[gpui::test]
fn manuscript_chapters_keep_their_edits_when_focus_and_panes_change(cx: &mut TestAppContext) {
    let vault_dir = tempfile::tempdir().unwrap();
    let config_dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(vault_dir.path()).unwrap();
    let book = vault.create(Kind::Manuscript, "Book").unwrap();
    let outline = vault.create(Kind::Outline, "Plan").unwrap();
    let first = vault.create(Kind::Text, "First").unwrap();
    let second = vault.create(Kind::Text, "Second").unwrap();
    for chapter in [&first, &second] {
        vault.save(chapter, String::new()).unwrap();
        vault.attach(&outline, chapter).unwrap();
    }
    vault.attach(&book, &outline).unwrap();
    vault.import_outline_chapters(&book).unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(vault_dir.path().to_owned()),
            config_dir.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, book.clone(), window, cx);
            assert_eq!(view.panes[0].editors.len(), 2);
        })
        .unwrap();
    let focus = |path: &Path, cx: &mut TestAppContext| {
        handle
            .update(cx, |view, window, cx| {
                let focus = view.panes[0].editors[path].input.read(cx).focus().clone();
                window.focus(&focus, cx);
            })
            .unwrap();
    };
    focus(&first, cx);
    cx.simulate_input(handle.into(), "First **draft**");
    let assert_bold = |cx: &mut TestAppContext| {
        handle
            .update(cx, |view, _, cx| {
                let chapter = view.panes[0].editors[&first].input.read(cx);
                assert!(chapter.highlights(cx).iter().any(|(range, style)| {
                    &chapter.text()[range.clone()] == "draft"
                        && style.weight == Some(gpui::FontWeight::BOLD)
                        && style.color.a > 0.
                }));
            })
            .unwrap();
    };
    assert_bold(cx);
    focus(&second, cx);
    assert_bold(cx);
    cx.simulate_input(handle.into(), "Second draft");
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[0].editor().unwrap().path, second);
            let input = view.panes[0].editors[&second].input.clone();
            view.toggle_split(window, cx);
            view.open_document(1, second.clone(), window, cx);
            assert!(view.panes[1].editor().unwrap().input == input);
            assert!(view.dirty(0, cx));
            assert!(view.dirty(1, cx));
        })
        .unwrap();
    cx.simulate_input(handle.into(), " continues");
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let edge = app.debug_bounds("manuscript-panel-edge-left-0").unwrap();
    app.simulate_mouse_move(edge.center(), None, gpui::Modifiers::default());
    cx.dispatcher.advance_clock(Duration::from_millis(120));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let chapter = app.debug_bounds("jump-to-manuscript-chapter-0-1").unwrap();
    app.simulate_click(chapter.center(), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].editor().unwrap().path, second);
            assert!(view.panes[1].editor().is_none());
        })
        .unwrap();
    let body = app.debug_bounds("click-to-edit").unwrap();
    app.simulate_click(body.center(), gpui::Modifiers::default());
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[1].editor().unwrap().path, second);
            assert!(view.flush(cx));
            view.open_document(1, outline.clone(), window, cx);
            view.start_editor(1, outline.clone(), None, window, cx);
            view.create_chapter(0, "Third", window, cx);
        })
        .unwrap();
    cx.run_until_parked();
    handle
        .update(cx, |view, _, cx| {
            let outline = view.panes[1].editor().unwrap().input.read(cx).text();
            assert!(outline.contains("Third.md"));
            assert_eq!(view.panes[0].editors.len(), 3);
            let vault = view.vault.as_ref().unwrap();
            assert_eq!(vault.chapters(&book)[2].title, "Third");
        })
        .unwrap();
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(first)).unwrap(),
        "First **draft**"
    );
    assert_eq!(
        fs::read_to_string(vault_dir.path().join(second)).unwrap(),
        "Second draft continues"
    );
}

#[gpui::test]
fn panes_open_in_edit_mode_and_keep_their_own_changes(cx: &mut TestAppContext) {
    let vault_dir = tempfile::tempdir().unwrap();
    let another_vault = tempfile::tempdir().unwrap();
    let config_dir = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(vault_dir.path()).unwrap();
    let left = vault.create(Kind::Text, "Draft").unwrap();
    let right = vault.create(Kind::Text, "Notes").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(vault_dir.path().to_owned()),
            config_dir.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            assert!(view.panes[0].page == Page::Home);
            view.open_document(0, left.clone(), window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "First draft");
    handle
        .update(cx, |view, window, cx| {
            view.toggle_split(window, cx);
            view.open_document(1, right.clone(), window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Research");
    handle
        .update(cx, |view, window, cx| {
            view.open_document(1, left.clone(), window, cx);
            assert_eq!(view.active, 0);
            assert_eq!(view.panes[1].document(), Some(right.as_path()));
            view.close_pane(0, window, cx);
            assert!(!view.split);
            assert_eq!(view.panes[0].document(), Some(right.as_path()));
        })
        .unwrap();
    cx.simulate_input(handle.into(), " notes");
    handle
        .update(cx, |view, window, cx| {
            view.toggle_split(window, cx);
            view.open_document(1, left.clone(), window, cx);
            view.vault_home_only(window, cx);
            assert!(!view.split);
            for pane in &view.panes {
                assert!(pane.page == Page::Home);
                assert!(pane.history.is_empty() && pane.forward.is_empty());
                assert!(pane.editors.is_empty());
            }
            view.open_folder(another_vault.path(), window, cx);
            view.close_vault(window, cx);
            assert!(view.vault.is_none());
        })
        .unwrap();
    assert!(
        fs::read_to_string(vault_dir.path().join(left))
            .unwrap()
            .ends_with("First draft")
    );
    assert!(
        fs::read_to_string(vault_dir.path().join(right))
            .unwrap()
            .ends_with("Research notes")
    );
    let session = read_test_session(config_dir.path());
    assert_eq!(session.vaults.len(), 2);
    assert_eq!(session.vaults[1].recent_documents().len(), 2);
}

#[test]
fn outline_changes_preserve_nested_sections_and_attachments() {
    let directory = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let path = vault.create(Kind::Outline, "Plan").unwrap();
    let chapter = vault.create(Kind::Text, "Boar Hunt").unwrap();
    let body =
        "- Opening\n  Set the scene.\n  - The hunt\n    - → Boar Hunt (text file)\n- Ending\n";
    vault.save(&path, body.into()).unwrap();
    let outline = Outline::read(&vault, &path);
    assert_eq!(outline.rows.len(), 3);
    assert_eq!(outline.rows[1].parent, Some(0));
    assert_eq!(outline.rows[1].chapters, [chapter]);
    assert_eq!(outline.note(0, body), "Set the scene.");

    let updated = outline.add(body, Some(0), "On the road").unwrap();
    assert!(updated.contains("    - → Boar Hunt (text file)\n  - On the road\n- Ending"));
    vault.save(&path, updated.clone()).unwrap();
    let outline = Outline::read(&vault, &path);
    let updated = outline
        .set_note(&updated, 2, "The beginning of the journey.")
        .unwrap();
    assert!(updated.contains("  - On the road\n    The beginning of the journey.\n- Ending"));
}

#[gpui::test]
fn outline_shortcuts_create_inline_siblings_and_open_notes(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let outline = vault.create(Kind::Outline, "Story").unwrap();
    let path = directory.path().join(&outline);
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1000.), px(680.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, outline, window, cx);
            view.show_form(0, Form::OutlineAdd(None), window, cx);
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Opening");
    cx.simulate_keystrokes(handle.into(), "shift-enter");
    cx.simulate_input(handle.into(), "New scene");
    let control = cx.read(|cx| {
        if cx.platform_info().is_mac() {
            "cmd-enter"
        } else {
            "ctrl-enter"
        }
    });
    cx.simulate_keystrokes(handle.into(), control);
    cx.simulate_input(handle.into(), "Sketch the setting");
    cx.simulate_keystrokes(handle.into(), "shift-enter");
    cx.simulate_input(handle.into(), "Introduce the guide");
    cx.simulate_keystrokes(handle.into(), "enter");
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("- Opening\n- New scene\n  Sketch the setting\n  Introduce the guide\n")
    );
    let long_note = "An outline note should wrap to the available page width. ".repeat(12);
    handle
        .update(cx, |view, window, cx| {
            view.show_form(0, Form::OutlineNote(1), window, cx);
            view.form_input
                .update(cx, |input, cx| input.set_text(&long_note, cx));
        })
        .unwrap();
    cx.run_until_parked();
    handle
        .update(cx, |view, _, cx| {
            let lines = view
                .form_input
                .read(cx)
                .bounds_for_range(0..long_note.len());
            assert!(lines.last().unwrap().top() > lines[0].top());
        })
        .unwrap();
}

#[test]
fn outline_drag_moves_a_branch_with_its_notes_and_children() {
    let directory = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let path = vault.create(Kind::Outline, "Plan").unwrap();
    let text = "- Opening\n  Note.\n  - Scene\n- Ending\n";
    vault.save(&path, text.into()).unwrap();
    let outline = Outline::read(&vault, &path);
    assert_eq!(
        outline.move_row(text, 0, 2).unwrap(),
        "- Ending\n- Opening\n  Note.\n  - Scene\n"
    );
    assert!(outline.move_row(text, 0, 1).is_err());
}

#[gpui::test]
fn live_markdown_hides_delimiters_outside_the_active_line(cx: &mut TestAppContext) {
    cx.update(ely_core::init_for_tests);
    cx.read(|cx| {
        let source = "# Heading\nA **bold** word\nÉcrit";
        let last_line = source.find("Écrit").unwrap();
        let hidden = |selection| {
            super::live::EditorMarkdown::default()
                .highlights(source, selection, true, cx)
                .into_iter()
                .filter(|(_, highlight)| highlight.color.a == 0.0)
                .map(|(range, _)| &source[range])
                .collect::<Vec<_>>()
        };
        assert_eq!(
            hidden(Some((last_line + 1, last_line + 1))),
            ["#", "**", "**"]
        );
        let bold_line = source.find("bold").unwrap();
        assert_eq!(hidden(Some((bold_line, bold_line))), ["#"]);
        let text = "**bold** and [[Copper|coins]]";
        let styles = super::live::source_highlights(text, cx);
        assert!(styles.iter().any(|(range, style)| {
            &text[range.clone()] == "bold" && style.weight == Some(gpui::FontWeight::BOLD)
        }));
        assert!(
            !styles
                .iter()
                .any(|(range, _)| &text[range.clone()] == "coins")
        );
    });
}

#[gpui::test]
fn links_open_beside_and_the_split_divider_drags(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let draft = vault.create(Kind::Text, "Draft").unwrap();
    let target = vault.create(Kind::Text, "Target").unwrap();
    let wiki = vault.create_wiki("World", "").unwrap();
    let label = "[A link]";
    vault.save(&draft, format!("{label}(Target.md)")).unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, draft.clone(), window, cx);
            view.start_editor(0, draft.clone(), None, window, cx);
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let link = handle
        .update(cx, |view, _, cx| {
            let input = view.panes[0].editor().unwrap().input.read(cx);
            input.bounds_for_range(0..label.len())[0].center()
        })
        .unwrap();
    app.simulate_click(
        link,
        gpui::Modifiers {
            control: true,
            ..Default::default()
        },
    );
    handle
        .update(cx, |view, _, _| {
            assert!(view.split);
            assert_eq!(view.panes[0].document(), Some(draft.as_path()));
            assert_eq!(view.panes[1].document(), Some(target.as_path()));
        })
        .unwrap();

    let divider = app.debug_bounds("split-divider").unwrap().center();
    let modifiers = gpui::Modifiers::default();
    app.simulate_event(gpui::MouseDownEvent {
        position: divider,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    let moved = divider + gpui::point(px(100.), px(0.));
    app.simulate_mouse_move(moved, gpui::MouseButton::Left, modifiers);
    assert_eq!(
        app.debug_bounds("split-divider").unwrap().center().x,
        moved.x
    );
    app.simulate_event(gpui::MouseUpEvent {
        position: moved,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 1,
    });
    std::fs::write(
        config.path().join("theme.toml"),
        "[appearance.layout]\ncorner_radius = 3.0\n",
    )
    .unwrap();
    handle
        .update(cx, |view, window, cx| {
            assert!(view.split_resize.is_none());
            view.update_theme(Appearance::load(config.path()), cx);
            view.navigate(1, Page::Wiki(wiki.clone()), window, cx);
            view.panes[1].wiki_hidden = Some(false);
        })
        .unwrap();
    let sidebar = app.debug_bounds("wiki-sidebar").unwrap();
    let wiki_divider = app.debug_bounds("wiki-sidebar-divider").unwrap();
    let radius = px(3.);
    assert_eq!(wiki_divider.center().x, sidebar.left() + radius);
    let pane = app.debug_bounds("pane-frame-1").unwrap();
    assert_eq!(sidebar.top(), pane.top());
    assert_eq!(sidebar.bottom(), pane.bottom());
    handle
        .update(cx, |view, window, cx| {
            view.swap_panes(window, cx);
            assert_eq!(view.active, 0);
            assert!(view.panes[0].page == Page::Wiki(wiki));
            assert_eq!(view.panes[1].document(), Some(draft.as_path()));
        })
        .unwrap();
    assert_eq!(
        app.debug_bounds("split-divider").unwrap().center().x,
        moved.x
    );
    let sidebar = app.debug_bounds("wiki-sidebar").unwrap();
    let wiki_divider = app.debug_bounds("wiki-sidebar-divider").unwrap();
    assert_eq!(wiki_divider.center().x, sidebar.right() - radius);
    let pane = app.debug_bounds("pane-frame-0").unwrap();
    assert_eq!(sidebar.top(), pane.top());
    assert_eq!(sidebar.bottom(), pane.bottom());
}

#[gpui::test]
fn command_panel_opens_files_and_preserves_pane_history(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let draft = vault.create(Kind::Text, "Draft").unwrap();
    let wiki = vault.create(Kind::Wiki, "A place").unwrap();
    let outline = vault.create(Kind::Outline, "Plan").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, draft.clone(), window, cx);
            assert!(!view.split);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let toolbar_bottom = px(super::view::TOOLBAR_HEIGHT);
    let clock = cx.dispatcher.clone();
    let advance_frame = |app: &mut gpui::VisualTestContext, ms| {
        clock.advance_clock(Duration::from_millis(ms));
        app.update(|window, cx| window.simulate_next_frame(cx));
    };
    let start = app.debug_bounds("command-panel").unwrap().top();
    advance_frame(&mut app, 45);
    let middle = app.debug_bounds("command-panel").unwrap().top();
    assert!(start < middle && middle < toolbar_bottom);
    advance_frame(&mut app, 75);
    assert_eq!(
        app.debug_bounds("command-panel").unwrap().top(),
        toolbar_bottom
    );
    let result = app.debug_bounds("command-file/Wiki/A place.md").unwrap();
    app.simulate_click(
        result.center(),
        gpui::Modifiers {
            control: true,
            ..Default::default()
        },
    );
    handle
        .update(cx, |view, window, cx| {
            assert!(view.split && view.form.is_none());
            assert_eq!(view.panes[0].document(), Some(draft.as_path()));
            assert_eq!(view.panes[1].document(), Some(wiki.as_path()));
            view.close_pane(1, window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), "a place");
    cx.simulate_keystrokes(handle.into(), "enter");
    let pane = app.debug_bounds("pane-frame-0").unwrap();
    for (direction, expected) in [
        (gpui::NavigationDirection::Back, &draft),
        (gpui::NavigationDirection::Forward, &wiki),
        (gpui::NavigationDirection::Back, &draft),
    ] {
        app.simulate_event(gpui::MouseDownEvent {
            position: pane.center(),
            modifiers: gpui::Modifiers::default(),
            button: gpui::MouseButton::Navigate(direction),
            click_count: 1,
            first_mouse: false,
        });
        handle
            .update(cx, |view, _, _| {
                assert!(view.form.is_none() && !view.split);
                assert_eq!(view.panes[0].document(), Some(expected.as_path()));
            })
            .unwrap();
    }
    handle
        .update(cx, |view, window, cx| {
            view.toggle_split(window, cx);
            view.split_fraction = 0.63;
            assert!(view.split);
            view.open_document(1, wiki.clone(), window, cx);
            assert_eq!(view.panes[0].document(), Some(draft.as_path()));
            assert_eq!(view.panes[1].document(), Some(wiki.as_path()));
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), "otlns/pln");
    cx.simulate_keystrokes(handle.into(), "enter");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.form, Some((1, Form::PlaceDocument)))
        })
        .unwrap();
    assert!(app.debug_bounds("pane-chooser").unwrap().top() < toolbar_bottom);
    advance_frame(&mut app, 120);
    assert_eq!(
        app.debug_bounds("pane-chooser").unwrap().top(),
        toolbar_bottom
    );
    assert_eq!(
        app.debug_bounds("pane-chooser").unwrap().center().x,
        app.debug_bounds("split-divider").unwrap().center().x,
    );
    cx.simulate_keystrokes(handle.into(), "left");
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[0].document(), Some(outline.as_path()));
            assert_eq!(view.panes[1].document(), Some(wiki.as_path()));
            view.close_pane(1, window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), "drft");
    cx.simulate_keystrokes(handle.into(), "ctrl-enter");
    handle
        .update(cx, |view, _, _| {
            assert!(view.split);
            assert_eq!(view.panes[0].document(), Some(outline.as_path()));
            assert_eq!(view.panes[1].document(), Some(draft.as_path()));
            assert!(view.form.is_none());
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), "a place");
    advance_frame(&mut app, 120);
    let beside = app
        .debug_bounds("command-file/Wiki/A place.md/open-beside")
        .unwrap();
    app.simulate_click(beside.center(), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert!(view.split && view.form.is_none());
            assert_eq!(view.panes[0].document(), Some(wiki.as_path()));
            assert_eq!(view.panes[1].document(), Some(draft.as_path()));
        })
        .unwrap();
}

#[gpui::test]
fn command_panel_filters_and_runs_commands_with_mouse_and_keyboard(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    vault.create(Kind::Text, "New manuscript").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });

    cx.simulate_keystrokes(handle.into(), "ctrl-space ctrl-space");
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();

    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), "> new");
    cx.simulate_keystrokes(handle.into(), "down down up enter");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.form, Some((0, Form::New(Kind::Text))))
        })
        .unwrap();

    cx.simulate_keystrokes(handle.into(), "escape");
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let search = app.debug_bounds("command-panel-toggle").unwrap();
    app.simulate_click(search.center(), gpui::Modifiers::default());
    cx.simulate_input(handle.into(), "new manuscript");
    assert!(
        app.debug_bounds("command-file/Texts/New manuscript.md")
            .is_some()
    );
    cx.dispatcher.advance_clock(Duration::from_millis(120));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let filter = app.debug_bounds("command-filter").unwrap();
    app.simulate_click(filter.center(), gpui::Modifiers::default());
    assert!(
        app.debug_bounds("command-file/Texts/New manuscript.md")
            .is_none()
    );
    let command = app.debug_bounds("command/New manuscript").unwrap();
    app.simulate_click(command.center(), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.form, Some((0, Form::New(Kind::Manuscript))))
        })
        .unwrap();

    cx.simulate_keystrokes(handle.into(), "escape ctrl-space");
    cx.simulate_input(handle.into(), "no such result");
    cx.simulate_keystrokes(handle.into(), "down enter");
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.form, Some((0, Form::Commands)))
        })
        .unwrap();
    cx.dispatcher.advance_clock(Duration::from_millis(120));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let open = app.debug_bounds("command-panel").unwrap().top();
    cx.simulate_keystrokes(handle.into(), "escape");
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();
    cx.dispatcher.advance_clock(Duration::from_millis(55));
    app.update(|window, cx| window.simulate_next_frame(cx));
    assert!(app.debug_bounds("command-panel").unwrap().top() < open);
    cx.dispatcher.advance_clock(Duration::from_millis(65));
    app.update(|window, cx| window.simulate_next_frame(cx));
    assert!(app.debug_bounds("command-panel").is_none());

    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), "> return to library");
    cx.simulate_keystrokes(handle.into(), "enter ctrl-space");
    cx.simulate_input(handle.into(), "sttngs");
    cx.simulate_keystrokes(handle.into(), "enter");
    handle
        .update(cx, |view, _, _| {
            assert!(view.vault.is_none());
            assert_eq!(view.form, Some((0, Form::Settings)));
        })
        .unwrap();
}

#[gpui::test]
fn clicking_outside_an_outline_title_cancels_the_edit(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let outline = vault.create(Kind::Outline, "Story").unwrap();
    let original = "- Morning [[Scene]]\n";
    let path = directory.path().join(&outline);
    vault.create(Kind::Text, "Scene").unwrap();
    vault.save(&outline, original.into()).unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1000.), px(680.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, outline, window, cx);
            view.show_form(0, Form::OutlineTitle(0), window, cx);
            assert_eq!(view.form_input.read(cx).text(), "Morning");
        })
        .unwrap();
    cx.simulate_input(handle.into(), " at dawn");
    gpui::VisualTestContext::from_window(handle.into(), cx)
        .simulate_click(gpui::point(px(860.), px(610.)), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), original);
}

#[test]
fn imported_and_inserted_scene_breaks_share_the_same_markdown_rule() {
    let source = "A scene.\n\n---\n\nAnother scene.\n\n***\n\n```\n---\n```\n";
    let spans: Vec<_> = live::scene_breaks(source)
        .map(|span| &source[span])
        .collect();
    assert_eq!(spans, ["---", "***"]);
}

#[gpui::test]
fn wiki_hover_card_stays_open_under_the_pointer_and_follows_the_link(cx: &mut TestAppContext) {
    use ely_core::theme::ActiveTheme;

    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    fs::write(
        config.path().join("theme.toml"),
        "[appearance.colors]\nsurface = \"#292138\"\ntext_primary = \"#f5e7ff\"\n\
         [appearance.typography]\nwriting_font = \"Maple Mono NL\"\ninterface_font = \"Inter\"\n",
    )
    .unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let draft = vault.create(Kind::Text, "Draft").unwrap();
    let wiki = vault.create(Kind::Wiki, "Town").unwrap();
    vault
        .save(
            &wiki,
            format!(
                "# Town\n\n## Overview\n\n> An old saying.\n\n**A town** on the river. {}\n\nThe second paragraph.\n",
                "A town on the river. ".repeat(18)
            ),
        )
        .unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1000.), px(680.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            let colors = &cx.theme().colors;
            assert_eq!(cx.theme().font_family.as_ref(), "Maple Mono NL");
            assert_eq!(colors.tooltip_bg, gpui::rgb(0x292138).into());
            assert_eq!(colors.tooltip_fg, gpui::rgb(0xf5e7ff).into());
            view.open_document(0, draft.clone(), window, cx);
            view.panes[0].wiki_hover = Some(WikiHover {
                source: gpui::ElementId::View(view.panes[0].editor().unwrap().input.entity_id()),
                path: wiki.clone(),
                range: 0..4,
                location: gpui::point(px(950.), px(620.)),
                on_card: false,
            });
            view.delay_hover_close(0, cx);
            cx.notify();
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let excerpt = app.debug_bounds("wiki-preview-excerpt").unwrap();
    let card = app.debug_bounds("wiki-preview-card").unwrap();
    assert!(excerpt.size.height > px(96.));
    assert!(card.right() <= px(1000.) && card.bottom() <= px(680.));
    let position = excerpt.center();
    app.simulate_mouse_move(position, None, gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert!(view.panes[0].wiki_hover.as_ref().unwrap().on_card);
            assert!(view.panes[0].hover_close.is_none());
        })
        .unwrap();
    app.simulate_click(position, gpui::Modifiers::default());
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[0].document(), Some(wiki.as_path()));
            assert!(!view.split);
            view.travel(0, false, window, cx);
            assert_eq!(view.panes[0].document(), Some(draft.as_path()));
        })
        .unwrap();
}

#[test]
fn wiki_hover_excerpt_uses_only_the_first_prose_paragraph() {
    use ely_documents::{MarkdownBlock, Style};

    let bold = "é".repeat(240);
    let source = format!(
        "## Overview\n\n> An epigraph\n\n- A list\n\n**{bold}** and *emphasis* with `code`.\n\nA second paragraph."
    );
    let Some(MarkdownBlock::Paragraph(excerpt)) = super::view::wiki_preview_paragraph(&source)
    else {
        panic!("expected the formatted paragraph");
    };
    assert_eq!(excerpt.text, format!("{bold} and emphasis with code."));
    for (text, style) in [
        (&*bold, Style::Strong),
        ("emphasis", Style::Emphasis),
        ("code", Style::Code),
    ] {
        assert!(
            excerpt
                .styles
                .iter()
                .any(|(range, found)| { *found == style && &excerpt.text[range.clone()] == text })
        );
    }
}

#[gpui::test]
fn outline_enter_inserts_a_sibling_and_alt_enter_inserts_a_child(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let outline = vault.create(Kind::Outline, "Plan").unwrap();
    vault
        .save(&outline, "- Opening\n- Ending\n".into())
        .unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1000.), px(680.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, outline.clone(), window, cx);
            view.show_form(0, Form::OutlineTitle(0), window, cx);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "enter");
    cx.simulate_input(handle.into(), "Middle");
    cx.simulate_keystrokes(handle.into(), "alt-enter");
    cx.simulate_input(handle.into(), "A scene");
    cx.simulate_keystrokes(handle.into(), "enter");
    assert_eq!(
        fs::read_to_string(directory.path().join(outline)).unwrap(),
        "- Opening\n- Middle\n  - A scene\n- Ending\n"
    );
}

#[test]
fn outline_numbering_and_removal_preserve_other_sections_and_linked_files() {
    let directory = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let path = vault.create(Kind::Outline, "Plan").unwrap();
    let scene = vault.create(Kind::Text, "Scene").unwrap();
    let source = "- Part One\n  - Opening [[Scene]]\n    - Beat\n  - Middle\n    - Another beat\n- Part Two\n  - Ending\n";
    vault.save(&path, source.into()).unwrap();
    let outline = Outline::read(&vault, &path);
    assert_eq!(
        outline.numbering(),
        ["I", "1", "1.1", "2", "2.1", "II", "1"]
    );
    let updated = outline.remove(source, 1).unwrap();
    assert_eq!(
        updated,
        "- Part One\n  - Middle\n    - Another beat\n- Part Two\n  - Ending\n"
    );
    vault.save(&path, updated).unwrap();
    assert!(directory.path().join(scene).is_file());
    assert_eq!(
        Outline::read(&vault, &path).numbering(),
        ["I", "1", "1.1", "II", "1"]
    );
}

#[gpui::test]
fn opening_an_outline_under_the_pointer_renders_the_hover_actions(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let outline = vault.create(Kind::Outline, "Plan").unwrap();
    vault
        .save(
            &outline,
            "- First section\n  - A scene\n- Next section\n".into(),
        )
        .unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1000.), px(680.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, outline.clone(), window, cx)
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let row = app.debug_bounds("outline-row-0").unwrap();
    handle
        .update(cx, |view, window, cx| {
            view.navigate(0, Page::Home, window, cx)
        })
        .unwrap();
    app.simulate_mouse_move(row.center(), None, gpui::Modifiers::default());
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, outline.clone(), window, cx)
        })
        .unwrap();
    app.simulate_mouse_move(
        row.center() + gpui::point(px(1.), px(0.)),
        None,
        gpui::Modifiers::default(),
    );
    handle
        .update(cx, |view, _, _| {
            assert!(view.panes[0].outline_hover.is_some())
        })
        .unwrap();
    app.simulate_mouse_move(
        gpui::point(px(420.), px(450.)),
        None,
        gpui::Modifiers::default(),
    );
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].document(), Some(outline.as_path()));
            assert!(view.panes[0].outline_hover.is_none());
        })
        .unwrap();
}

#[gpui::test]
fn wiki_sidebar_fuzzy_matches_categories_titles_aliases_and_tags(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let root = vault.create_wiki("Sangea", "").unwrap();
    let category = vault.create_wiki_category(&root, "Characters", "").unwrap();
    let entry = vault
        .create_in(Kind::Wiki, &category, "Captain Mira")
        .unwrap();
    vault.create_in(Kind::Wiki, &root, "Weather").unwrap();
    vault.set_metadata(&entry, true, "Star Sailor").unwrap();
    vault.set_metadata(&entry, false, "night-watch").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.navigate(0, Page::Wiki(root), window, cx);
            view.panes[0].wiki_closed.insert(category.clone());
            cx.notify();
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let category_row = "category/Wikis/Sangea/Characters";
    let entry_row = "entry/Wikis/Sangea/Characters/Captain Mira.md";
    let unrelated_row = "entry/Wikis/Sangea/Weather.md";
    for (query, show_entry) in [
        ("chrctrs", false),
        ("cpt mr", true),
        ("str slr", true),
        ("#nghtwtch", true),
    ] {
        handle
            .update(cx, |view, _, cx| {
                view.wiki_search[0].update(cx, |input, cx| input.set_text(query, cx));
            })
            .unwrap();
        assert!(app.debug_bounds(category_row).is_some(), "{query}");
        assert_eq!(app.debug_bounds(entry_row).is_some(), show_entry, "{query}");
        assert!(app.debug_bounds(unrelated_row).is_none(), "{query}");
    }
    let category_location = app.debug_bounds(category_row).unwrap().center();
    right_click(&mut app, category_location);
    let new_entry = app.debug_bounds("context-menu/action/New entry here").unwrap().center();
    app.simulate_click(new_entry, gpui::Modifiers::default());
    handle
        .update(cx, |view, _, cx| {
            assert!(view.panes[0].page == Page::Wiki(category.clone()));
            assert_eq!(view.form, Some((0, Form::New(Kind::Wiki))));
            assert_eq!(
                view.creation_fields.destination.as_ref().unwrap().read(cx).text(),
                category.to_string_lossy(),
            );
        })
        .unwrap();
}

#[gpui::test]
fn wiki_category_defaults_and_infobox_stay_connected_to_markdown(cx: &mut TestAppContext) {
    use crate::vault::wiki_facts;

    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let root = vault.create_wiki("Sangea", "").unwrap();
    let category = vault.create_wiki_category(&root, "Characters", "").unwrap();
    let species = vault.create_in(Kind::Wiki, &root, "Demikin").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.navigate(0, Page::Wiki(category.clone()), window, cx);
        })
        .unwrap();

    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let description = app
        .debug_bounds("wiki-editable-CategoryDescription")
        .unwrap()
        .center();
    app.simulate_click(description, gpui::Modifiers::default());
    assert!(app.debug_bounds("wiki-inline-field").is_some());
    cx.simulate_input(handle.into(), "People in the story.");
    cx.simulate_keystrokes(handle.into(), "enter");
    cx.simulate_input(handle.into(), "Includes major and minor characters.");
    cx.simulate_keystrokes(handle.into(), "enter enter");
    cx.simulate_input(handle.into(), "A second paragraph.");
    assert!(app.debug_bounds("wiki-inline-field").is_some());
    assert_eq!(
        Vault::open(directory.path())
            .unwrap()
            .wiki_category(&category)
            .unwrap()
            .description,
        "People in the story.\nIncludes major and minor characters.\n\nA second paragraph."
    );
    handle
        .update(cx, |view, window, cx| {
            view.navigate(0, Page::Wiki(root.clone()), window, cx);
        })
        .unwrap();
    let summary = app.debug_bounds("wiki-category-description").unwrap();
    assert!(summary.size.height > px(0.));
    assert!(summary.size.height < px(51.));
    app.simulate_click(summary.center(), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert!(view.panes[0].page == Page::Wiki(category.clone()));
        })
        .unwrap();
    let saved_description = app
        .debug_bounds("wiki-editable-CategoryDescription")
        .unwrap();
    app.simulate_click(saved_description.center(), gpui::Modifiers::default());
    assert!(app.debug_bounds("wiki-inline-field").is_some());
    cx.simulate_keystrokes(handle.into(), "escape");
    let edit = |cx: &mut TestAppContext, form, value: &str| {
        handle
            .update(cx, |view, window, cx| view.show_form(0, form, window, cx))
            .unwrap();
        let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
        assert!(app.debug_bounds("wiki-inline-field").is_some(), "{form:?}");
        let current = handle
            .update(cx, |view, _, cx| view.form_input.read(cx).text().to_owned())
            .unwrap();
        cx.simulate_keystrokes(handle.into(), "ctrl-z");
        handle
            .update(cx, |view, _, cx| {
                assert_eq!(view.form_input.read(cx).text(), current);
            })
            .unwrap();
        cx.simulate_input(handle.into(), value);
        cx.simulate_keystrokes(handle.into(), "enter");
        handle
            .update(cx, |view, _, _| assert!(view.form.is_none()))
            .unwrap();
    };
    for name in ["Age", "Race"] {
        edit(cx, Form::CategoryFact, name);
    }
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let divider = app.debug_bounds("wiki-sidebar-divider").unwrap().center();
    let modifiers = gpui::Modifiers::default();
    app.simulate_event(gpui::MouseDownEvent {
        position: divider,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    let expanded = divider + gpui::point(px(65.), px(0.));
    app.simulate_mouse_move(expanded, gpui::MouseButton::Left, modifiers);
    app.simulate_event(gpui::MouseUpEvent {
        position: expanded,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 1,
    });
    assert!(app.debug_bounds("wiki-sidebar-divider").unwrap().center().x > divider.x);

    let entry = category.join("Wize.md");
    handle
        .update(cx, |view, window, cx| {
            view.create_document(0, Kind::Wiki, "Wize", window, cx);
            let facts = wiki_facts(&view.vault.as_ref().unwrap().entries[&entry].text);
            assert_eq!(
                facts
                    .iter()
                    .map(|fact| (fact.name, fact.value))
                    .collect::<Vec<_>>(),
                [("Age", ""), ("Race", "")]
            );
        })
        .unwrap();
    edit(cx, Form::WikiAlias(None), "Little Vesper");
    edit(cx, Form::WikiAlias(Some(0)), "Vesper");
    edit(cx, Form::WikiFact(Some(1)), "A Demikin traveler");
    edit(cx, Form::WikiFact(None), "Affiliation: None");
    edit(cx, Form::WikiTags, "character");
    handle
        .update(cx, |view, _, cx| {
            let body = view.panes[0].editor().unwrap().input.read(cx).text();
            assert!(!body.contains("Also known as"));
            assert!(!body.contains("Tags:"));
            assert!(!body.contains("Affiliation"));
            assert!(!body.contains("Demikin"));
            let field = view.panes[0].editor().unwrap().input.clone();
            field.update(cx, |input, cx| {
                let at = input.text().len();
                input.select(at..at, cx);
                input.insert("Young traveler.", cx);
            });
            assert!(view.save_pane(0, cx));
        })
        .unwrap();

    let mut reopened = Vault::open(directory.path()).unwrap();
    assert_eq!(
        reopened.wiki_category(&category).unwrap().description,
        "People in the story.\nIncludes major and minor characters.\n\nA second paragraph."
    );
    assert_eq!(reopened.aliases(&entry).collect::<Vec<_>>(), ["Vesper"]);
    assert_eq!(reopened.saved_tags(&entry), ["character"]);
    let facts = wiki_facts(&reopened.entries[&entry].text);
    assert_eq!(
        facts.iter().map(|fact| fact.name).collect::<Vec<_>>(),
        ["Age", "Race", "Affiliation"]
    );
    assert_eq!(
        reopened.wiki_fact_target(&entry, facts[1].value),
        Some(species)
    );
    assert!(reopened.entries[&entry].text.contains("Young traveler."));
    reopened.set_wiki_fact(&entry, Some(0), None).unwrap();
    assert_eq!(wiki_facts(&reopened.entries[&entry].text).len(), 2);
    assert_eq!(
        reopened.wiki_category(&category).unwrap().facts,
        ["Age", "Race"]
    );
    assert_eq!(
        wiki_facts("# Imported\n\n- **Age:** 17\n\nBody")[0].value,
        "17"
    );
}

#[gpui::test]
fn history_and_continue_restore_a_manuscript_chapter_and_caret(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let book = vault.create(Kind::Manuscript, "Book").unwrap();
    let first = vault.create(Kind::Text, "First").unwrap();
    let second = vault.create(Kind::Text, "Second").unwrap();
    let draft = vault.create(Kind::Text, "Draft").unwrap();
    let text = format!(
        "{}Landing.",
        "Several lines above the caret.\n\n".repeat(45)
    );
    let caret = text.find("Landing").unwrap() + 4;
    vault.save(&second, text).unwrap();
    vault.attach(&book, &first).unwrap();
    vault.attach(&book, &second).unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    let assert_position = |view: &Workspace, cx: &gpui::App| {
        assert_eq!(view.panes[0].document(), Some(book.as_path()));
        let editor = view.panes[0].editor().unwrap();
        assert_eq!(editor.path, second);
        assert_eq!(editor.input.read(cx).cursor(), caret);
    };
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, book.clone(), window, cx);
            view.start_editor(0, second.clone(), Some(caret), window, cx);
            view.open_document(0, draft.clone(), window, cx);
            view.travel(0, false, window, cx);
            assert_position(view, cx);
            view.travel(0, true, window, cx);
            view.open_document(0, book.clone(), window, cx);
            assert_position(view, cx);
            view.open_document(0, second.clone(), window, cx);
            assert_eq!(
                view.panes[0].editor().unwrap().input.read(cx).cursor(),
                caret
            );
            view.open_document(0, book.clone(), window, cx);
            assert_position(view, cx);
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    assert!(app.simulate_close());

    let resumed = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(None, config.path().to_owned(), window, cx)
    });
    let mut app = gpui::VisualTestContext::from_window(resumed.into(), cx);
    let button = app.debug_bounds("continue-writing").unwrap();
    app.simulate_click(button.center(), gpui::Modifiers::default());
    let assert_centered = |cx: &mut TestAppContext| {
        resumed
            .update(cx, |_, window, cx| window.simulate_next_frame(cx))
            .unwrap();
        cx.run_until_parked();
        resumed
            .update(cx, |view, _, cx| {
                let pane = &view.panes[0];
                let caret = pane
                    .editor()
                    .unwrap()
                    .input
                    .read(cx)
                    .caret_bounds()
                    .unwrap();
                let center = pane.scroll.bounds().center().y;
                assert!(
                    (caret.center().y - center).abs() <= px(2.),
                    "caret at {:?}, viewport center at {center:?}",
                    caret.center().y
                );
            })
            .unwrap();
    };
    assert_centered(cx);
    resumed
        .update(cx, |view, window, cx| {
            assert_position(view, cx);
            view.open_document(0, draft.clone(), window, cx);
        })
        .unwrap();
    assert_centered(cx);
}

#[gpui::test]
fn wiki_renders_inactive_markdown_blocks_and_edits_in_place(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let page = vault.create(Kind::Wiki, "Copper").unwrap();
    let target = vault.create(Kind::Wiki, "Currency").unwrap();
    let paragraph = "**Copper**\nis used in [[Currency|coins]].";
    vault.save(&page, format!("# Copper\n\n## Minting\n\n{paragraph}\n\nSecond paragraph.")).unwrap();
    let rendered = vault.reading_markdown(&page, "**Copper** is used in [[Currency|coins]].");
    assert!(rendered.contains("**Copper**"));
    let url = rendered
        .split_once("[coins](")
        .unwrap()
        .1
        .split_once(')')
        .unwrap()
        .0;
    assert_eq!(
        crate::vault::internal_path(url).as_deref(),
        Some(target.as_path())
    );

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, page.clone(), window, cx)
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let original_heading = app.debug_bounds("markdown-heading-level-2").unwrap();
    config::write_preference(config.path(), Preference::Leading, "43").unwrap();
    config::write_preference(config.path(), Preference::Size, "25").unwrap();
    handle
        .update(cx, |view, _, cx| {
            view.update_theme(Appearance::load(config.path()), cx);
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let formatted_reference = app.debug_bounds("formatted-reference-block").unwrap();
    let reference_dots = |cx: &mut TestAppContext, area: gpui::Bounds<gpui::Pixels>| {
        use ely_core::theme::ActiveTheme;
        handle
            .update(cx, |_, window, cx| {
                let color = gpui::Background::from(cx.theme().colors.fg_muted);
                let scale = window.scale_factor();
                let area = area.scale(scale);
                window
                    .painted_quads()
                    .into_iter()
                    .filter(|quad| {
                        quad.background == color
                            && quad.bounds.size.height == px(1.).scale(scale)
                            && quad.bounds.size.width == px(1.).scale(scale)
                            && area.contains(&quad.bounds.origin)
                    })
                    .map(|quad| {
                        gpui::point(
                            px(quad.bounds.origin.x.0 / scale),
                            px(quad.bounds.origin.y.0 / scale),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap()
    };
    let preview_dots = reference_dots(cx, formatted_reference);
    assert!(preview_dots.len() > 3);
    assert!(
        preview_dots
            .windows(2)
            .any(|dots| dots[1].x - dots[0].x == px(3.))
    );
    app.simulate_click(
        gpui::point(
            formatted_reference.left() + px(1.),
            formatted_reference.center().y,
        ),
        gpui::Modifiers::default(),
    );
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[0].writing_input().unwrap().read(cx).cursor(), 2);
            view.open_document(0, target.clone(), window, cx);
            view.travel(0, false, window, cx);
            assert_eq!(view.panes[0].writing_input().unwrap().read(cx).cursor(), 2);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "escape");
    let heading = app.debug_bounds("markdown-heading-level-2").unwrap();
    assert!(heading.size.height > original_heading.size.height);
    app.simulate_click(heading.center(), gpui::Modifiers::default());
    let editing_heading = app.debug_bounds("wiki-source-block").unwrap();
    assert!((heading.size.height - editing_heading.size.height).abs() <= px(1.));
    handle
        .update(cx, |view, _, cx| {
            view.panes[0].writing_input().unwrap().update(cx, |input, cx| {
                input.select(0..0, cx);
                input.insert("#", cx);
            });
        })
        .unwrap();
    let smaller_heading = app.debug_bounds("wiki-source-block").unwrap();
    assert!(smaller_heading.size.height < editing_heading.size.height);
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    cx.simulate_keystrokes(handle.into(), "escape");
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let block = app.debug_bounds("wiki-rendered-block").unwrap();
    assert_eq!(block.size.height, px(40.));
    assert!(app.debug_bounds("wiki-source-block").is_none());
    app.simulate_click(block.center(), gpui::Modifiers::default());
    let editing_block = app.debug_bounds("wiki-source-block").unwrap();
    assert!((block.size.height - editing_block.size.height).abs() <= px(1.));
    assert!(app.debug_bounds("wiki-rendered-block").is_some());

    handle
        .update(cx, |view, _, cx| {
            view.panes[0]
                .wiki_block
                .as_ref()
                .unwrap()
                .input
                .update(cx, |input, cx| {
                    input.insert(" **Edited**", cx);
                });
        })
        .unwrap();
    let assert_body = |cx: &mut TestAppContext, edited, open| {
        handle
            .update(cx, |view, _, cx| {
                let pane = &view.panes[0];
                assert_eq!(
                    pane.editor()
                        .unwrap()
                        .input
                        .read(cx)
                        .text()
                        .contains("**Edited**"),
                    edited
                );
                assert_eq!(pane.wiki_block.is_some(), open);
                if open {
                    assert_eq!(
                        pane.wiki_block
                            .as_ref()
                            .unwrap()
                            .input
                            .read(cx)
                            .text()
                            .contains("**Edited**"),
                        edited
                    );
                }
            })
            .unwrap();
    };
    assert_body(cx, true, true);
    cx.simulate_keystrokes(handle.into(), "ctrl-z");
    assert_body(cx, false, true);
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert_body(cx, true, true);
    cx.simulate_keystrokes(handle.into(), "ctrl-s escape ctrl-z ctrl-s");
    assert_body(cx, false, false);
    assert!(
        !fs::read_to_string(directory.path().join(&page))
            .unwrap()
            .contains("**Edited**")
    );
    let mention_location = handle
        .update(cx, |view, window, cx| {
            let source = view.panes[0].editor().unwrap().input.read(cx).text();
            let start = source.find(paragraph).unwrap();
            view.edit_wiki_block(0, start..start + paragraph.len(), false, None, window, cx);
            let field = &view.panes[0].wiki_block.as_ref().unwrap().input;
            field.clone()
        })
        .unwrap();
    let position = handle
        .update(cx, |_, _, cx| {
            let field = mention_location.read(cx);
            let start = field.text().find("coins").unwrap();
            field.bounds_for_range(start..start + "coins".len())[0].center()
        })
        .unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let source_block = app.debug_bounds("wiki-source-block").unwrap();
    let editor_dots = reference_dots(cx, source_block);
    assert!(editor_dots.len() > 3);
    assert!(
        editor_dots
            .windows(2)
            .any(|dots| dots[1].x - dots[0].x == px(3.))
    );
    app.simulate_mouse_move(position, None, gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].wiki_hover.as_ref().unwrap().path, target);
        })
        .unwrap();
    cx.simulate_keystrokes(handle.into(), "ctrl-shift-z");
    assert_body(cx, true, false);
    handle
        .update(cx, |view, _, cx| {
            assert!(view.panes[0].wiki_block.is_none());
            assert!(view.save_pane(0, cx));
        })
        .unwrap();
    let saved = fs::read_to_string(directory.path().join(&page)).unwrap();
    assert!(saved.contains(paragraph));
    assert!(saved.contains("Second paragraph. **Edited**"));
    let link_position = preview_dots[0] - gpui::point(px(0.), px(6.));
    app.simulate_mouse_move(link_position, None, gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert!(view.panes[0].wiki_block.is_none());
            assert_eq!(view.panes[0].wiki_hover.as_ref().unwrap().path, target);
        })
        .unwrap();
    app.simulate_click(
        link_position,
        gpui::Modifiers {
            control: true,
            ..Default::default()
        },
    );
    handle
        .update(cx, |view, window, cx| {
            assert_eq!(view.panes[0].document(), Some(page.as_path()));
            assert_eq!(view.panes[1].document(), Some(target.as_path()));
            view.close_pane(1, window, cx);
        })
        .unwrap();
    app.simulate_click(link_position, gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].document(), Some(target.as_path()));
        })
        .unwrap();
}

#[gpui::test]
fn files_browser_moves_a_selection_and_preserves_the_open_editor(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let first = vault.create(Kind::Text, "Crossing").unwrap();
    let second = vault.create(Kind::Text, "Harbour").unwrap();
    vault.save(&first, "First draft".into()).unwrap();
    vault.save(&second, "[[./Crossing.md]]".into()).unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, first.clone(), window, cx);
            view.start_editor(0, first.clone(), Some(5), window, cx);
        })
        .unwrap();

    cx.simulate_keystrokes(handle.into(), "ctrl-space");
    cx.simulate_input(handle.into(), ">new folder");
    cx.simulate_keystrokes(handle.into(), "enter");
    cx.simulate_input(handle.into(), "Sangu");
    cx.simulate_keystrokes(handle.into(), "enter ctrl-space");
    cx.simulate_input(handle.into(), ">browse files");
    cx.simulate_keystrokes(handle.into(), "enter");

    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.dispatcher.advance_clock(Duration::from_millis(180));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let panel = app.debug_bounds("vault-files-panel").unwrap();
    assert_eq!(panel.top(), px(view::TOOLBAR_HEIGHT));
    let texts = app.debug_bounds("folder/Texts").unwrap().center();
    right_click(&mut app, texts);
    let open = app.debug_bounds("context-menu/action/Open folder").unwrap().center();
    app.simulate_click(open, gpui::Modifiers::default());
    let crossing = app.debug_bounds("browse/Texts/Crossing.md").unwrap().center();
    let harbour = app.debug_bounds("browse/Texts/Harbour.md").unwrap().center();
    app.simulate_click(crossing, gpui::Modifiers::default());
    app.simulate_click(harbour, gpui::Modifiers { shift: true, ..Default::default() });
    right_click(&mut app, crossing);
    let move_files = app.debug_bounds("context-menu/action/Move to folder").unwrap().center();
    app.simulate_click(move_files, gpui::Modifiers::default());
    drop(app);
    cx.simulate_keystrokes(handle.into(), "ctrl-a");
    cx.simulate_input(handle.into(), "Sangu");
    cx.simulate_keystrokes(handle.into(), "enter escape");

    let new = PathBuf::from("Sangu/Crossing.md");
    handle
        .update(cx, |view, _, cx| {
            assert_eq!(view.panes[0].document(), Some(new.as_path()));
            let editor = view.panes[0].editor().unwrap();
            assert_eq!(editor.path, new);
            assert_eq!(editor.input.read(cx).cursor(), 5);
            assert!(view.form.is_none());
        })
        .unwrap();
    cx.simulate_input(handle.into(), " revised");
    cx.simulate_keystrokes(handle.into(), "ctrl-s");
    let vault = Vault::open(directory.path()).unwrap();
    assert_eq!(vault.entries[&new].text, "First revised draft");
    assert_eq!(
        vault.resolve(Path::new("Sangu/Harbour.md"), "./Crossing.md", true),
        Some(new.clone())
    );
    let session = read_test_session(config.path());
    assert!(session.vaults[0].recent_documents().contains(&new));
    assert!(!session.vaults[0].recent_documents().contains(&first));
}

#[gpui::test]
fn deleting_an_open_file_requires_confirmation_and_keeps_a_recoverable_copy(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let path = vault.create(Kind::Text, "Crossing").unwrap();
    vault.save(&path, "My draft.".into()).unwrap();
    let art = vault.create_folder("Texts/Art").unwrap();
    fs::write(directory.path().join(&art).join("map.png"), b"image bytes").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()), config.path().to_owned(), window, cx,
        )
    });
    handle.update(cx, |view, window, cx| {
        view.open_document(0, path.clone(), window, cx);
        view.show_form(0, Form::Files, window, cx);
    }).unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let modifiers = gpui::Modifiers::default();
    cx.dispatcher.advance_clock(Duration::from_millis(180));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let folder = app.debug_bounds("folder/Texts").unwrap().center();
    app.simulate_click(folder, modifiers);
    for cancel in [true, false] {
        let file = app.debug_bounds("browse/Texts/Crossing.md").unwrap().center();
        right_click(&mut app, file);
        let delete = app.debug_bounds("context-menu/action/Delete file").unwrap().center();
        app.simulate_click(delete, modifiers);
        assert!(directory.path().join(&path).exists());
        handle.update(cx, |view, window, cx| {
            assert_eq!(view.form, Some((0, Form::DeleteVaultItem { from_files: true, folder: false })));
            if !cancel {
                view.submit_form(window, cx);
            }
        }).unwrap();
        if cancel {
            cx.simulate_keystrokes(handle.into(), "escape");
            cx.dispatcher.advance_clock(Duration::from_millis(180));
            app.update(|window, cx| window.simulate_next_frame(cx));
        }
    }
    assert!(!directory.path().join(&path).exists());
    let trash = fs::read_dir(directory.path().join(".twome/trash")).unwrap()
        .next().unwrap().unwrap().path();
    assert_eq!(fs::read_to_string(trash.join(&path)).unwrap(), "My draft.");
    handle.update(cx, |view, _, _| {
        assert_eq!(view.form, Some((0, Form::Files)));
        assert!(view.panes[0].page == Page::Home);
        assert!(!view.vault.as_ref().unwrap().entries.contains_key(&path));
    }).unwrap();

    cx.dispatcher.advance_clock(Duration::from_millis(180));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let location = app.debug_bounds("folder/Texts/Art").unwrap().center();
    right_click(&mut app, location);
    let delete = app.debug_bounds("context-menu/action/Delete folder").unwrap().center();
    app.simulate_click(delete, modifiers);
    let asset = art.join("map.png");
    assert!(directory.path().join(&asset).exists());
    handle.update(cx, |view, window, cx| {
        assert_eq!(view.form, Some((0, Form::DeleteVaultItem { from_files: true, folder: true })));
        view.submit_form(window, cx);
        assert!(!view.vault.as_ref().unwrap().folders.contains(&art));
    }).unwrap();
    assert!(!directory.path().join(&art).exists());
    let recovered = fs::read_dir(directory.path().join(".twome/trash")).unwrap()
        .flatten().find_map(|entry| fs::read(entry.path().join(&asset)).ok())
        .unwrap();
    assert_eq!(recovered, b"image bytes");
}

#[gpui::test]
fn dragging_files_opens_folders_and_moves_the_selection(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let first = vault.create(Kind::Text, "Crossing").unwrap();
    let second = vault.create(Kind::Text, "Harbour").unwrap();
    vault.create_folder("Drafts/Book").unwrap();
    vault.save(&second, "[[./Crossing.md]]".into()).unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()), config.path().to_owned(), window, cx,
        )
    });
    handle.update(cx, |view, window, cx| view.show_form(0, Form::Files, window, cx)).unwrap();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    cx.dispatcher.advance_clock(Duration::from_millis(180));
    app.update(|window, cx| window.simulate_next_frame(cx));
    let modifiers = gpui::Modifiers::default();
    let folder = app.debug_bounds("folder/Texts").unwrap().center();
    app.simulate_click(folder, modifiers);
    let crossing = app.debug_bounds("browse/Texts/Crossing.md").unwrap().center();
    let harbour = app.debug_bounds("browse/Texts/Harbour.md").unwrap().center();
    let ctrl = gpui::Modifiers { control: true, ..Default::default() };
    app.simulate_click(crossing, ctrl);
    app.simulate_click(harbour, ctrl);

    let parent = app.debug_bounds("files-parent").unwrap();
    let list = app.debug_bounds("vault-files-list").unwrap();
    assert_eq!(parent.size.width, list.size.width);
    assert!(parent.bottom() <= list.top());

    let source = app.debug_bounds("browse/Texts/Crossing.md").unwrap().center();
    let left = gpui::MouseButton::Left;
    app.simulate_mouse_move(source, None, modifiers);
    app.simulate_event(gpui::MouseDownEvent {
        position: source, modifiers, button: left, click_count: 1, first_mouse: false,
    });
    app.simulate_mouse_move(gpui::point(source.x + px(16.), source.y), left, modifiers);

    for (target, folder) in [("files-parent", ""), ("folder/Drafts", "Drafts"), ("folder/Drafts/Book", "Drafts/Book")] {
        let location = app.debug_bounds(target).unwrap().center();
        app.simulate_mouse_move(location, left, modifiers);
        cx.dispatcher.advance_clock(Duration::from_millis(700));
        app.update(|window, cx| window.simulate_next_frame(cx));
        handle.update(cx, |view, _, _| {
            assert_eq!(view.file_browser.folder, Path::new(folder));
            assert_eq!(view.form, Some((0, Form::Files)));
        }).unwrap();
    }
    assert!(directory.path().join(&first).exists());
    let destination = app.debug_bounds("vault-files-list").unwrap().center();
    app.simulate_mouse_move(destination, left, modifiers);
    app.simulate_event(gpui::MouseUpEvent {
        position: destination, modifiers, button: left, click_count: 1,
    });
    assert!(!directory.path().join(first).exists());
    assert!(!directory.path().join(second).exists());
    let vault = Vault::open(directory.path()).unwrap();
    assert_eq!(
        vault.resolve(Path::new("Drafts/Book/Harbour.md"), "./Crossing.md", true),
        Some(PathBuf::from("Drafts/Book/Crossing.md")),
    );
    handle.update(cx, |view, _, _| assert_eq!(view.form, Some((0, Form::Files)))).unwrap();
}

#[gpui::test]
fn manuscript_panel_opens_on_hover_and_reorders_chapters(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let book = vault.create(Kind::Manuscript, "Book").unwrap();
    let first = vault.create(Kind::Text, "Crossing").unwrap();
    let second = vault.create(Kind::Text, "Harbour").unwrap();
    vault
        .save(&first, "Long first chapter.\n\n".repeat(90))
        .unwrap();
    vault.attach(&book, &first).unwrap();
    vault.attach(&book, &second).unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    let (scroll, surface) = handle
        .update(cx, |view, window, cx| {
            view.open_document(0, book.clone(), window, cx);
            (
                view.panes[0].scroll.clone(),
                view.manuscript_surfaces[0].clone(),
            )
        })
        .unwrap();

    let clock = cx.dispatcher.clone();
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let advance_frame = |app: &mut gpui::VisualTestContext, ms| {
        clock.advance_clock(Duration::from_millis(ms));
        app.update(|window, cx| window.simulate_next_frame(cx));
    };
    let modifiers = gpui::Modifiers::default();
    assert!(app.debug_bounds("manuscript-panel-0").is_none());
    let hover = app
        .debug_bounds("manuscript-panel-edge-right-0")
        .unwrap()
        .center();
    app.simulate_mouse_move(hover, None, modifiers);
    let start = app.debug_bounds("manuscript-panel-0").unwrap();
    advance_frame(&mut app, 20);
    let _ = app.debug_bounds("manuscript-panel-0");
    advance_frame(&mut app, 25);
    let middle = app.debug_bounds("manuscript-panel-0").unwrap();
    let renders = app.update(|_, cx| surface.read(cx).renders);
    advance_frame(&mut app, 22);
    let _ = app.debug_bounds("manuscript-panel-0");
    assert_eq!(app.update(|_, cx| surface.read(cx).renders), renders);
    advance_frame(&mut app, 53);
    let end = app.debug_bounds("manuscript-panel-0").unwrap();
    assert!(start.left() > middle.left() && middle.left() > end.left());
    app.simulate_mouse_move(gpui::point(px(275.), px(140.)), None, modifiers);
    advance_frame(&mut app, 45);
    let closing = app.debug_bounds("manuscript-panel-0").unwrap();
    assert!(closing.left() > end.left() && closing.left() < start.left());
    advance_frame(&mut app, 75);
    assert!(app.debug_bounds("manuscript-panel-0").is_none());
    let left = app
        .debug_bounds("manuscript-panel-edge-left-0")
        .unwrap()
        .center();
    app.simulate_mouse_move(left, None, modifiers);
    let left_start = app.debug_bounds("manuscript-panel-0").unwrap();
    advance_frame(&mut app, 120);
    let left_end = app.debug_bounds("manuscript-panel-0").unwrap();
    assert!(left_start.left() < left_end.left());
    assert!(left_end.right() < end.left());
    assert!(app.debug_bounds("chapter-marker-0-0").is_none());
    app.simulate_mouse_move(gpui::point(px(500.), left.y), None, modifiers);
    advance_frame(&mut app, 120);
    assert!(app.debug_bounds("manuscript-panel-0").is_none());
    app.simulate_mouse_move(left, None, modifiers);
    advance_frame(&mut app, 120);
    app.simulate_mouse_move(hover, None, modifiers);
    advance_frame(&mut app, 120);
    assert_eq!(
        app.debug_bounds("manuscript-panel-0").unwrap().left(),
        end.left()
    );
    app.simulate_mouse_move(gpui::point(px(500.), px(140.)), None, modifiers);
    advance_frame(&mut app, 120);
    let writing = gpui::point(px(300.), px(300.));
    app.simulate_mouse_move(writing, None, modifiers);
    app.simulate_event(gpui::ScrollEvent {
        position: writing,
        delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), -px(420.))),
        ..Default::default()
    });
    let precise = scroll.offset().y;
    assert!(precise < -px(100.));
    app.simulate_event(gpui::ScrollEvent {
        position: writing,
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -3.)),
        ..Default::default()
    });
    assert_eq!(scroll.offset().y, precise);
    advance_frame(&mut app, 60);
    let easing = scroll.offset().y;
    assert!(easing < precise);
    advance_frame(&mut app, 70);
    assert!(
        scroll.offset().y < easing,
        "precise={precise:?}, easing={easing:?}, final={:?}",
        scroll.offset().y
    );
    app.simulate_mouse_move(hover, None, modifiers);
    advance_frame(&mut app, 120);

    let grip = app
        .debug_bounds("manuscript-chapter-grip-0-1")
        .unwrap()
        .center();
    let target = app
        .debug_bounds("manuscript-panel-chapter-0-0")
        .unwrap()
        .center();
    app.simulate_mouse_move(grip, None, modifiers);
    app.simulate_event(gpui::MouseDownEvent {
        position: grip,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 1,
        first_mouse: false,
    });
    app.simulate_mouse_move(target, gpui::MouseButton::Left, modifiers);
    app.simulate_event(gpui::MouseUpEvent {
        position: target,
        modifiers,
        button: gpui::MouseButton::Left,
        click_count: 1,
    });
    let jump = app
        .debug_bounds("jump-to-manuscript-chapter-0-1")
        .unwrap()
        .center();
    app.simulate_click(jump, modifiers);

    handle
        .update(cx, |view, _, _| {
            assert_eq!(view.panes[0].editor().unwrap().path, first);
        })
        .unwrap();
    let reopened = Vault::open(directory.path()).unwrap();
    let chapters: Vec<_> = reopened
        .chapters(&book)
        .into_iter()
        .map(|chapter| chapter.path.unwrap())
        .collect();
    assert_eq!(chapters, [second, first]);
}

#[gpui::test]
fn creation_panels_use_folder_and_initial_content(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let outline = vault.create(Kind::Outline, "Plan").unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    handle
        .update(cx, |view, window, cx| {
            view.show_form(0, Form::New(Kind::Text), window, cx)
        })
        .unwrap();
    cx.simulate_input(handle.into(), "Discard this draft");
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    app.simulate_click(gpui::point(px(30.), px(400.)), gpui::Modifiers::default());
    handle
        .update(cx, |view, _, _| assert!(view.form.is_none()))
        .unwrap();
    assert!(
        !directory
            .path()
            .join("Texts/Discard this draft.md")
            .exists()
    );

    let manuscript = PathBuf::from("Project/Book.md");
    let chapter = PathBuf::from("Project/Drafts/Crossing.md");
    for (form, title, folder, initial) in [
        (
            Form::New(Kind::Manuscript),
            "Book",
            "Project",
            "Outlines/Plan.md",
        ),
        (
            Form::NewChapter,
            "Crossing",
            "Project/Drafts",
            "First paragraph.",
        ),
    ] {
        handle
            .update(cx, |view, window, cx| {
                view.show_form(0, form, window, cx);
                view.creation_fields
                    .destination
                    .as_ref()
                    .unwrap()
                    .update(cx, |field, cx| field.set_text(folder, cx));
                view.creation_fields
                    .initial
                    .as_ref()
                    .unwrap()
                    .update(cx, |field, cx| field.set_text(initial, cx));
            })
            .unwrap();
        cx.simulate_input(handle.into(), title);
        cx.simulate_keystrokes(handle.into(), "enter");
        handle
            .update(cx, |view, _, _| assert!(view.form.is_none()))
            .unwrap();
    }
    let vault = Vault::open(directory.path()).unwrap();
    assert_eq!(vault.outline(&manuscript), Some(outline));
    assert_eq!(vault.chapters(&manuscript)[0].path.as_ref(), Some(&chapter));
    assert!(vault.entries[&chapter].text.contains("First paragraph."));
}

#[gpui::test]
fn text_and_category_render_markdown_and_manuscript_shows_drop_cap(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let text = vault.create(Kind::Text, "Opening").unwrap();
    let source = "It began at dawn.\n\n# Heading\n## Heading\n### Heading\n#### Heading\n##### Heading\n###### Heading\n\n- First\n- Second\n\n3. Third\n";
    vault.save(&text, source.into()).unwrap();
    let book = vault.create(Kind::Manuscript, "Draft").unwrap();
    vault.attach(&book, &text).unwrap();
    let wiki = vault.create_wiki("World", source).unwrap();
    vault
        .create_initialized(
            Kind::Wiki,
            &wiki,
            "Village",
            "The first paragraph.\n\nLater prose.",
        )
        .unwrap();

    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, text, window, cx)
        })
        .unwrap();
    let assert_heading_levels = |app: &mut gpui::VisualTestContext| {
        let heights = [
            "markdown-heading-level-1",
            "markdown-heading-level-2",
            "markdown-heading-level-3",
            "markdown-heading-level-4",
            "markdown-heading-level-5",
            "markdown-heading-level-6",
        ]
        .map(|selector| app.debug_bounds(selector).unwrap().size.height);
        assert!(
            heights.windows(2).all(|pair| pair[0] > pair[1]),
            "{heights:?}"
        );
    };
    assert_heading_levels(&mut app);
    assert!(app.debug_bounds("markdown-bullet-0").is_some());

    handle
        .update(cx, |view, window, cx| {
            view.navigate(0, Page::Wiki(wiki), window, cx)
        })
        .unwrap();
    assert_heading_levels(&mut app);
    assert!(app.debug_bounds("markdown-bullet-0").is_some());
    assert!(app.debug_bounds("wiki-entry-excerpt").is_some());

    handle
        .update(cx, |view, window, cx| {
            view.open_document(0, book, window, cx)
        })
        .unwrap();
    assert!(app.debug_bounds("chapter-drop-cap").is_some());
}

#[gpui::test]
fn wiki_description_joins_soft_lines_and_preserves_explicit_breaks(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    let mut vault = Vault::open(directory.path()).unwrap();
    let root = vault
        .create_wiki("World", "First line. Second line.")
        .unwrap();
    let soft = vault
        .create_wiki_category(&root, "Soft", "First line.\nSecond line.")
        .unwrap();
    let hard = vault
        .create_wiki_category(&root, "Hard", "First line.  \nSecond line.")
        .unwrap();
    let paragraphs = vault
        .create_wiki_category(&root, "Paragraphs", "First line.\n\nSecond line.")
        .unwrap();
    cx.update(ely_core::init_for_tests);
    let handle = cx.open_window(size(px(1240.), px(810.)), |window, cx| {
        Workspace::with_config_dir(
            Some(directory.path().to_owned()),
            config.path().to_owned(),
            window,
            cx,
        )
    });
    let mut app = gpui::VisualTestContext::from_window(handle.into(), cx);
    let height = |folder, cx: &mut TestAppContext, app: &mut gpui::VisualTestContext| {
        handle
            .update(cx, |view, window, cx| {
                view.navigate(0, Page::Wiki(folder), window, cx)
            })
            .unwrap();
        app.debug_bounds("wiki-editable-CategoryDescription")
            .unwrap()
            .size
            .height
    };
    let single_line = height(root, cx, &mut app);
    assert_eq!(height(soft, cx, &mut app), single_line);
    assert_eq!(height(hard, cx, &mut app), single_line * 2.);
    assert!(height(paragraphs, cx, &mut app) > single_line * 2.);
}
