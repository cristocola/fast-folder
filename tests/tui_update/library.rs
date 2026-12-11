//! The dashboard: opening, discovery, the table, search and sort, the palette,
//! patches and the detail pane.

use crate::harness::*;

#[test]
fn opening_asks_for_the_summary_and_one_discovery() {
    let mut app = empty_fixture(80, 24);
    assert_eq!(
        app.start(),
        vec![Effect::LoadSummary, Effect::Discover { generation: 1 }]
    );
    assert!(!app.library.loaded);
}

/// A destructive verb runs on the project its dialog named, or on nothing.
///
/// A discovery landing under an open dialog re-filters the list, and
/// `clamped_selection` moves the cursor when the named row is no longer in the
/// snapshot, so the dialog carries its target by path: a target that is gone
/// is a refusal, never a neighbour.
#[test]
fn a_delete_whose_project_left_the_library_does_not_delete_a_neighbour() {
    let mut app = fixture(4, 100, 30);
    let named = app
        .library
        .selected()
        .expect("a row under the cursor")
        .clone();

    press(&mut app, Key::ch('D'));
    assert!(
        matches!(app.modals.top(), Some(Modal::TextPrompt(_))),
        "the delete prompt is up"
    );

    // The library moves on underneath: the named project is no longer in the
    // snapshot, which is what a discovery landing under an open dialog does
    // when the row it named has been deleted or moved elsewhere.
    app.library
        .snapshot
        .retain(|project| project.path != named.path);
    let query = app.search.query.clone();
    app.library.recompute(&query, &mut app.fuzzy);
    assert!(
        app.library.selected().is_some_and(|p| p.path != named.path),
        "the cursor has moved to a different project, which is the hazard"
    );

    // Typing the word and pressing Enter must not delete whatever the cursor
    // has landed on instead.
    for c in "delete".chars() {
        press(&mut app, Key::ch(c));
    }
    let effects = press(&mut app, Key::plain(KeyCode::Enter));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::StartJob { .. } | Effect::CheckInUse { .. })),
        "nothing may be deleted, nor asked about, once the named project is gone: {effects:?}"
    );
}

#[test]
fn a_stale_discovery_is_dropped_and_the_current_one_installs() {
    let mut app = empty_fixture(80, 24);
    let _ = app.start();
    let stale = update(
        &mut app,
        Msg::Discovered {
            generation: 7,
            projects: sample_projects(3),
        },
    );
    assert!(stale.is_empty());
    assert!(
        !app.library.loaded,
        "an answer to a request never sent is ignored"
    );

    let effects = update(
        &mut app,
        Msg::Discovered {
            generation: 1,
            projects: sample_projects(3),
        },
    );
    assert!(app.library.loaded);
    assert_eq!(app.library.len(), 3);
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::RequestSizes(paths) if paths.len() == 3)),
        "the visible rows are measured once the list is known: {effects:?}"
    );
}

#[test]
fn recent_installs_the_rows_without_a_discovery() {
    let mut app = App::new(
        Entry::Recent {
            preset: Preset {
                template: Some("general".to_string()),
                ..Default::default()
            },
            initial: sample_projects(6),
        },
        Theme::mono(),
        (80, 24),
    );
    let effects = app.start();
    assert!(app.library.loaded);
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::Discover { .. })),
        "the rows were handed in already: {effects:?}"
    );
    assert!(effects.contains(&Effect::LoadSummary));
    assert!(
        names(&app)
            .iter()
            .all(|n| n.contains("Client_Onboarding") || n.contains("Spring")),
        "the preset filters the rows: {:?}",
        names(&app)
    );
}

/// **A list stops at its ends**: a cursor that comes round from the bottom to
/// the top with nothing to say why reads as the cursor escaping. Every list
/// shares `nav::step`, so this holds for all of them.
#[test]
fn arrows_and_page_keys_stop_at_the_ends() {
    let mut app = fixture(12, 80, 24);
    assert_eq!(app.library.selected, Some(0));
    press(&mut app, Key::plain(KeyCode::Up));
    assert_eq!(app.library.selected, Some(0), "up from the top stays put");
    press(&mut app, Key::ch('G'));
    press(&mut app, Key::ch('j'));
    assert_eq!(
        app.library.selected,
        Some(11),
        "down from the bottom stays put"
    );
    press(&mut app, Key::ch('g'));
    press(&mut app, Key::plain(KeyCode::PageDown));
    assert_eq!(
        app.library.selected,
        Some(11),
        "a page down clamps at the end"
    );
    press(&mut app, Key::plain(KeyCode::PageUp));
    assert_eq!(app.library.selected, Some(0));
    press(&mut app, Key::ch('G'));
    assert_eq!(app.library.selected, Some(11));
    press(&mut app, Key::ch('g'));
    assert_eq!(app.library.selected, Some(0));
}

#[test]
fn the_selected_row_is_measured_first() {
    let mut app = fixture(12, 80, 24);
    let effects = press(&mut app, Key::ch('j'));
    let wanted = effects
        .iter()
        .find_map(|e| match e {
            Effect::RequestSizes(paths) => Some(paths.clone()),
            _ => None,
        })
        .expect("moving the selection re-prioritises the scanner");
    assert_eq!(wanted[0], app.library.selected().unwrap().path);
    assert_eq!(wanted.len(), 12, "every visible row is wanted");
}

#[test]
fn sizes_landing_leave_the_selection_alone() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('j'));
    press(&mut app, Key::ch('j'));
    let before = selected_name(&app);
    let path = app.library.row(0).unwrap().path.clone();
    let effects = update(
        &mut app,
        Msg::Sizes(vec![(path.clone(), Some(facts(4096)))]),
    );
    assert!(effects.is_empty());
    assert_eq!(selected_name(&app), before);
    assert_eq!(app.library.sizes.get(&path), Some(&Some(facts(4096))));
}

#[test]
fn the_search_bar_matches_inside_a_name_and_esc_clears_then_leaves() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('/'));
    assert!(app.search.editing);
    type_text(&mut app, "lulaby");
    assert!(!app.library.is_empty());
    assert!(
        names(&app).iter().all(|n| n.contains("Lullaby_Remix")),
        "a word with a dropped letter still finds the name, and nothing else: {:?}",
        names(&app)
    );
    assert!(
        app.library
            .match_info(0)
            .is_some_and(|i| !i.name_hits.is_empty()),
        "the hit characters are known, for highlighting"
    );

    // Letters picked from across the name — and across the id, the template
    // and the tags — are not a match.
    press(&mut app, Key::ctrl('u'));
    type_text(&mut app, "lulrmx");
    assert!(app.library.is_empty(), "{:?}", names(&app));
    press(&mut app, Key::ctrl('u'));
    type_text(&mut app, "cdraft");
    assert!(
        app.library.is_empty(),
        "a word cannot match half in one field and half in another: {:?}",
        names(&app)
    );
    press(&mut app, Key::ctrl('u'));
    type_text(&mut app, "lulla");
    assert!(
        names(&app).iter().all(|n| n.contains("Lullaby_Remix")),
        "a substring finds the name: {:?}",
        names(&app)
    );

    press(&mut app, Key::plain(KeyCode::Esc));
    assert!(app.search.editing, "the first Esc clears the query");
    assert!(app.search.input.is_empty());
    assert_eq!(app.library.len(), 12);
    press(&mut app, Key::plain(KeyCode::Esc));
    assert!(!app.search.editing, "the second Esc leaves the bar");
}

#[test]
fn a_structured_predicate_filters_from_the_row_and_a_variable_asks_for_metadata() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('/'));
    let effects = type_text(&mut app, "tag:draft");
    assert!(
        app.library.len() == 8 && !effects.iter().any(|e| matches!(e, Effect::LoadMeta(_))),
        "tags live on the row, so no file is read: {} rows, {effects:?}",
        app.library.len()
    );

    press(&mut app, Key::ctrl('u'));
    let effects = type_text(&mut app, "artist=Aria*");
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::LoadMeta(paths) if paths.len() == 12)),
        "a template variable needs the metadata of every row: {effects:?}"
    );
    assert!(
        app.library.is_empty(),
        "nothing matches until the metadata answers"
    );
}

#[test]
fn sort_cycles_and_relevance_follows_a_fuzzy_query() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('s'));
    assert!(app.status.text.contains("oldest"));
    assert!(names(&app)[0].contains("2026-08-17"));
    press(&mut app, Key::ch('s'));
    assert!(app.status.text.contains("name"));

    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('/'));
    type_text(&mut app, "shoot");
    assert_eq!(
        app.library.effective_sort(&app.search.query).label(),
        "relevance",
        "a bare word sorts by how well it matched"
    );
}

#[test]
fn f_filters_by_the_selected_template_and_big_f_clears() {
    let mut app = fixture(12, 80, 24);
    let slug = app.library.selected().unwrap().template.clone();
    press(&mut app, Key::ch('f'));
    assert_eq!(app.library.template_filter.as_deref(), Some(slug.as_str()));
    assert!((0..app.library.len()).all(|r| app.library.row(r).unwrap().template == slug));
    press(&mut app, Key::ch('F'));
    assert!(app.library.template_filter.is_none());
    assert_eq!(app.library.len(), 12);
}

#[test]
fn esc_clears_the_query_and_the_filter_before_it_quits() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('/'));
    type_text(&mut app, "lulla");
    press(&mut app, Key::plain(KeyCode::Enter));
    press(&mut app, Key::ch('f'));
    let no_quit = |effects: Vec<Effect>| !effects.iter().any(|e| matches!(e, Effect::Quit(_)));
    assert!(no_quit(press(&mut app, Key::plain(KeyCode::Esc))));
    assert!(app.search.input.is_empty(), "the query goes first");
    assert!(no_quit(press(&mut app, Key::plain(KeyCode::Esc))));
    assert!(app.library.template_filter.is_none(), "then the filter");
    assert_eq!(
        press(&mut app, Key::plain(KeyCode::Esc)),
        vec![Effect::Quit(Exit::Normal)],
        "then, with nothing left to clear, Esc quits"
    );
}

#[test]
fn too_small_swallows_everything_but_q() {
    let mut app = fixture(3, 40, 10);
    assert!(press(&mut app, Key::ch('j')).is_empty());
    assert!(press(&mut app, Key::ch('n')).is_empty());
    assert_eq!(
        press(&mut app, Key::ch('q')),
        vec![Effect::Quit(Exit::Normal)]
    );
}

#[test]
fn ctrl_c_closes_a_dialog_first_and_then_interrupts() {
    let mut app = fixture(3, 80, 24);
    press(&mut app, Key::ch('?'));
    assert!(press(&mut app, Key::ctrl('c')).is_empty());
    assert!(app.modals.is_empty());
    assert_eq!(
        press(&mut app, Key::ctrl('c')),
        vec![Effect::Quit(Exit::Interrupted)]
    );
}

#[test]
fn the_palette_ranks_the_folder_command_first_for_open() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('c'));
    type_text(&mut app, "open");
    let titles: Vec<String> = match app.modals.top() {
        Some(fastf::tui::app::modal::Modal::Palette(p)) => {
            p.entries.iter().map(|e| e.title.clone()).collect()
        }
        _ => panic!("the palette should be open"),
    };
    assert_eq!(titles[0], "Open project folder", "{titles:?}");
    assert_eq!(titles[1], "Open a terminal window", "{titles:?}");
    // Enter runs it exactly as the key would.
    let effects = press(&mut app, Key::plain(KeyCode::Enter));
    assert!(app.modals.is_empty());
    assert!(matches!(
        effects.first(),
        Some(Effect::Spawn(SpawnKind::Reveal(_)))
    ));
}

/// Adding a todo is a verb of its own, not only the pane's add row: the
/// palette finds it from the list, and it asks for the text the row asks for.
#[test]
fn the_palette_finds_add_a_todo_from_the_list() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('c'));
    type_text(&mut app, "todo");
    let titles: Vec<String> = match app.modals.top() {
        Some(fastf::tui::app::modal::Modal::Palette(p)) => {
            p.entries.iter().map(|e| e.title.clone()).collect()
        }
        _ => panic!("the palette should be open"),
    };
    assert_eq!(titles[0], "Add a todo", "{titles:?}");
    press(&mut app, Key::plain(KeyCode::Enter));
    assert!(matches!(app.modals.top(), Some(Modal::TextPrompt(_))));
    type_text(&mut app, "invoice");
    let effects = press(&mut app, Key::plain(KeyCode::Enter));
    let project = app.library.selected().unwrap().clone();
    assert!(app.modals.is_empty());
    // The project's record has not been read, so there is no list on screen
    // to type into: the prompt, and the todo goes at the end.
    let expected = fastf::tui::effect::Action::AddTodos {
        project: Box::new(project),
        texts: vec!["invoice".to_string()],
        place: fastf::core::body::TodoPlace::End,
    };
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::Run(_, action) if **action == expected)),
        "{effects:?}"
    );
}

#[test]
fn the_palette_jumps_to_a_project() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('c'));
    type_text(&mut app, "#test run");
    press(&mut app, Key::plain(KeyCode::Enter));
    assert!(
        selected_name(&app).contains("Test_Run"),
        "{}",
        selected_name(&app)
    );
    assert_eq!(app.focus, Focus::Projects);
}

/// A project chosen in the palette is shown, whatever was hiding its row: the
/// query, a filter, the narrowing the app was opened with.
#[test]
fn the_palette_jumps_to_a_project_a_filter_hides() {
    let hidden = sample_projects(6)
        .into_iter()
        .find(|project| project.template != "general")
        .expect("a project of another template");
    let mut app = App::new(
        Entry::Recent {
            preset: Preset {
                template: Some("general".to_string()),
                ..Default::default()
            },
            initial: sample_projects(6),
        },
        Theme::mono(),
        (120, 40),
    );
    assert!(
        names(&app).iter().all(|name| *name != hidden.name),
        "the narrowing hides it"
    );

    press(&mut app, Key::ch('c'));
    type_text(&mut app, &format!("#{}", hidden.id));
    press(&mut app, Key::plain(KeyCode::Enter));
    assert_eq!(selected_name(&app), hidden.name);
    assert!(app.library.preset.is_none(), "what hid it is off");
    assert_eq!(app.library.len(), 6);
}

#[test]
fn enter_opens_the_native_action_menu() {
    let mut app = fixture(12, 80, 24);
    let effects = press(&mut app, Key::plain(KeyCode::Enter));
    assert!(effects.is_empty());
    assert!(matches!(app.modals.top(), Some(Modal::Actions(_))));
    // Esc closes it back to the list.
    let effects = press(&mut app, Key::plain(KeyCode::Esc));
    assert!(effects.is_empty());
    assert!(app.modals.is_empty());
}

#[test]
fn copy_and_show_path_use_the_selected_project() {
    let mut app = fixture(12, 80, 24);
    let path = app.library.selected().unwrap().path.clone();
    let effects = press(&mut app, Key::ch('y'));
    assert!(
        matches!(&effects[..], [Effect::Spawn(SpawnKind::Clipboard(text))] if text.contains("Lullaby"))
    );
    press(&mut app, Key::ch('p'));
    assert!(app.status.text.contains(&path.display().to_string()));

    // A clipboard with no tool falls back to showing the path in a dialog.
    update(
        &mut app,
        Msg::Spawned {
            what: SpawnKind::Clipboard(path.display().to_string()),
            outcome: Err("no clipboard tool found".to_string()),
        },
    );
    assert!(matches!(
        app.modals.top(),
        Some(fastf::tui::app::modal::Modal::Message { .. })
    ));
}

/// A clipboard tool that is installed but would not take the path, in a
/// session with no display, is not a missing tool: the dialog says there is
/// no display, as `o` and `t` do, and does not tell anyone to install what
/// they have.
#[test]
fn y_with_no_display_says_there_is_no_display_and_not_to_install_a_tool() {
    let mut app = fixture(12, 80, 24);
    app.has_display = false;
    let path = app.library.selected().unwrap().path.display().to_string();
    update(
        &mut app,
        Msg::Spawned {
            what: SpawnKind::Clipboard(path.clone()),
            outcome: Err("the clipboard tool did not take it".to_string()),
        },
    );
    match app.modals.top() {
        Some(Modal::Message { title, lines, .. }) => {
            let all = format!("{title}\n{}", lines.join("\n"));
            assert!(all.contains("no display"), "{all}");
            assert!(!all.contains("install"), "{all}");
            assert!(all.contains(&path), "the path is still shown: {all}");
        }
        other => panic!("a dialog with the path should be up, got {other:?}"),
    }

    // With a display it is the tool that refused, and the dialog says so.
    let mut app = fixture(12, 80, 24);
    app.has_display = true;
    update(
        &mut app,
        Msg::Spawned {
            what: SpawnKind::Clipboard("/x".to_string()),
            outcome: Err("the clipboard tool did not take it".to_string()),
        },
    );
    match app.modals.top() {
        Some(Modal::Message { title, lines, .. }) => {
            let all = format!("{title}\n{}", lines.join("\n"));
            assert!(!all.contains("install"), "{all}");
            assert!(!all.contains("no display"), "{all}");
        }
        other => panic!("a dialog with the path should be up, got {other:?}"),
    }
}

#[test]
fn a_patched_row_keeps_its_place_and_forgets_its_size() {
    let mut app = fixture(12, 80, 24);
    press(&mut app, Key::ch('j'));
    let mut patched = app.library.selected().unwrap().clone();
    patched.tags.push("urgent".to_string());
    let path = patched.path.clone();
    app.library.sizes.insert(path.clone(), Some(facts(10)));

    let id = run_id(&press(&mut app, Key::ch('R')));
    let effects = update(
        &mut app,
        item_done(
            id,
            ListChange::Patched {
                project: Box::new(patched),
                was: path.clone(),
                stale: vec![path.clone()],
            },
        ),
    );
    assert!(effects.contains(&Effect::ForgetSizes(vec![path.clone()])));
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::Discover { .. })),
        "{effects:?}"
    );
    assert_eq!(app.library.selected, Some(1));
    assert!(
        app.library
            .selected()
            .unwrap()
            .tags
            .contains(&"urgent".to_string())
    );
    assert!(
        !app.library.sizes.contains_key(&path),
        "the size is pending again"
    );
    assert!(app.library.known_tags.contains(&"urgent".to_string()));
}

#[test]
fn a_removed_row_leaves_and_the_selection_clamps() {
    let mut app = fixture(3, 80, 24);
    press(&mut app, Key::ch('G'));
    let doomed = app.library.selected().unwrap().path.clone();
    let id = run_id(&press(&mut app, Key::ch('R')));
    let effects = update(
        &mut app,
        item_done(
            id,
            ListChange::Removed {
                path: doomed.clone(),
            },
        ),
    );
    assert!(effects.contains(&Effect::ForgetSizes(vec![doomed.clone()])));
    assert_eq!(app.library.len(), 2);
    assert_eq!(app.library.selected, Some(1));
    assert!(!names(&app).iter().any(|n| doomed.ends_with(n)));
}

#[test]
fn a_patch_during_a_discovery_in_flight_asks_once_more() {
    let mut app = fixture(3, 80, 24);
    let effects = press(&mut app, Key::plain(KeyCode::F(5)));
    assert!(effects.contains(&Effect::Discover { generation: 1 }));
    assert!(effects.contains(&Effect::LoadSummary));

    let patched = app.library.selected().unwrap().clone();
    let patched_path = patched.path.clone();
    let id = run_id(&press(&mut app, Key::ch('R')));
    update(
        &mut app,
        item_done(
            id,
            ListChange::Patched {
                project: Box::new(patched),
                was: patched_path,
                stale: Vec::new(),
            },
        ),
    );
    assert!(app.library.dirty);

    let effects = update(
        &mut app,
        Msg::Discovered {
            generation: 1,
            projects: sample_projects(3),
        },
    );
    assert!(
        effects.contains(&Effect::Discover { generation: 2 }),
        "the answer may predate the patch, so ask again: {effects:?}"
    );
    assert!(!app.library.dirty);
}

#[test]
fn reindex_runs_once_and_is_refused_while_busy() {
    let mut app = fixture(3, 80, 24);
    let effects = press(&mut app, Key::ch('R'));
    let id = match effects.as_slice() {
        [Effect::Run(id, action)] if **action == Action::Reindex => *id,
        other => panic!("expected one reindex, got {other:?}"),
    };
    assert!(app.busy.is_some());
    assert!(press(&mut app, Key::ch('R')).is_empty());
    assert!(app.status.text.contains("working"));

    let effects = update(
        &mut app,
        Msg::ActionDone {
            id,
            outcome: Ok(Box::new(fastf::tui::effect::ActionOutcome::new(
                ListChange::Reload,
                "✓  Reindexed 3 projects across 1 base.",
            ))),
        },
    );
    assert!(app.busy.is_none());
    assert!(effects.iter().any(|e| matches!(e, Effect::Discover { .. })));
    assert!(app.status.text.contains("Reindexed"));
}

#[test]
fn a_failed_discovery_opens_a_dialog_and_leaves_the_app_usable() {
    let mut app = empty_fixture(80, 24);
    let _ = app.start();
    update(
        &mut app,
        Msg::DiscoverFailed {
            generation: 1,
            error: "parsing config.toml: bad".to_string(),
        },
    );
    assert!(app.library.loaded);
    assert!(matches!(
        app.modals.top(),
        Some(fastf::tui::app::modal::Modal::Message { .. })
    ));
    press(&mut app, Key::plain(KeyCode::Esc));
    assert!(app.modals.is_empty());
    assert_eq!(
        press(&mut app, Key::ch('q')),
        vec![Effect::Quit(Exit::Normal)]
    );
}

#[test]
fn the_status_toast_expires_on_its_own() {
    let mut app = fixture(3, 80, 24);
    press(&mut app, Key::ch('p'));
    assert!(!app.status.text.is_empty());
    assert!(app.needs_tick(), "a toast keeps the clock running");
    app.elapsed_ms = 5_999;
    update(&mut app, Msg::Tick);
    assert!(!app.status.text.is_empty(), "not a moment early");
    app.elapsed_ms = 6_000;
    update(&mut app, Msg::Tick);
    assert!(app.status.text.is_empty());
}

/// The templates tab lists every template, the orphan slugs after them, and
/// the counts. `f` filters the library by the selected one **and goes back to
/// it**, because the tab is the one place the answer is not.
#[test]
fn the_templates_tab_filters_the_library_and_returns_to_it() {
    use fastf::tui::app::Screen;

    let mut app = fixture(12, 120, 40);
    assert_eq!(app.templates.cards.len(), 3);
    assert_eq!(app.studio.cards.len(), 3, "the tab has the same list");

    press(&mut app, Key::ch('T'));
    assert_eq!(app.screen, Screen::Templates);
    let slug = app.studio.selected_slug().unwrap();

    press(&mut app, Key::ch('f'));
    assert_eq!(app.library.template_filter.as_deref(), Some(slug.as_str()));
    assert_eq!(app.screen, Screen::Library, "and back to the projects");

    press(&mut app, Key::ch('T'));
    press(&mut app, Key::ch('f'));
    assert!(
        app.library.template_filter.is_none(),
        "the same template again clears it"
    );
}

/// Tab and Shift-Tab move between the table and the pane; the templates tab is
/// a tab, not a third pane in that ring.
#[test]
fn the_focus_ring_is_the_table_and_the_pane() {
    let mut app = fixture(12, 120, 40);
    assert_eq!(app.focus, Focus::Projects);
    press(&mut app, Key::plain(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Detail);
    press(&mut app, Key::plain(KeyCode::Tab));
    assert_eq!(app.focus, Focus::Projects);
}

#[test]
fn the_detail_pane_is_read_once_per_project_and_only_while_it_is_on() {
    let mut app = fixture(12, 120, 40);
    let effects = press(&mut app, Key::ch('j'));
    let wanted: Vec<PathBuf> = effects
        .iter()
        .filter_map(|e| match e {
            Effect::LoadDetail(path) => Some(path.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(wanted, vec![app.library.selected().unwrap().path.clone()]);
    update(
        &mut app,
        Msg::Detail {
            path: wanted[0].clone(),
            detail: Box::default(),
        },
    );
    press(&mut app, Key::ch('k'));
    let effects = press(&mut app, Key::ch('j'));
    assert!(
        !effects.iter().any(|e| matches!(e, Effect::LoadDetail(_))),
        "a cached detail is not read again: {effects:?}"
    );
    // It is *checked* against the disk — a stat, and a read only if the
    // file changed — carrying the stamp the cache holds, so a line added to
    // the file in another window shows on the next visit.
    assert!(
        effects.iter().any(|e| matches!(
            e,
            Effect::RefreshDetail { path, stamp: None } if *path == wanted[0]
        )),
        "a cached detail is checked: {effects:?}"
    );
    // And on F5, which is the key a person presses after editing the file.
    let effects = press(&mut app, Key::plain(KeyCode::F(5)));
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::RefreshDetail { path, .. } if *path == wanted[0])),
        "{effects:?}"
    );

    // Switched off with `i`, the pane reads nothing and checks nothing.
    let mut off = fixture(12, 120, 40);
    press(&mut off, Key::ch('i'));
    assert!(!off.detail_open);
    let effects = press(&mut off, Key::ch('j'));
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::LoadDetail(_) | Effect::RefreshDetail { .. })),
        "no pane, no read and no check: {effects:?}"
    );
}

/// **The file is the truth, and the pane just read it.** A detail whose
/// metadata disagrees with the row — tags edited in another window, an
/// index that went stale — patches the row and has the base's index entry
/// written to match; a detail that agrees changes nothing.
#[test]
fn a_detail_that_disagrees_with_its_row_patches_the_row_and_the_index() {
    use fastf::core::project_info::Metadata;
    let mut app = fixture(12, 120, 40);
    press(&mut app, Key::ch('j'));
    let project = app.library.selected().unwrap().clone();
    let meta = |tags: Vec<&str>| Metadata {
        id: project.id.clone(),
        id_number: project.id_number,
        template: project.template.clone(),
        template_name: project.template_name.clone(),
        description: String::new(),
        created: project.created.clone(),
        folder: project.name.clone(),
        path: String::new(),
        variables: Default::default(),
        tags: tags.into_iter().map(str::to_string).collect(),
        auto_tags: Vec::new(),
        provisioning: false,
    };
    let detail = fastf::tui::app::data::ProjectDetail {
        meta: Some(meta(project.tags.iter().map(String::as_str).collect())),
        ..Default::default()
    };
    let effects = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(detail),
        },
    );
    assert!(
        effects.is_empty(),
        "the file agrees with the row: {effects:?}"
    );

    let detail = fastf::tui::app::data::ProjectDetail {
        meta: Some(meta(vec!["edited-outside"])),
        ..Default::default()
    };
    let effects = update(
        &mut app,
        Msg::Detail {
            path: project.path.clone(),
            detail: Box::new(detail),
        },
    );
    assert_eq!(
        app.library.selected().unwrap().tags,
        vec!["edited-outside".to_string()],
        "the row took the file's tags"
    );
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::RefreshCache(p) if *p == project.path)),
        "{effects:?}"
    );
}

#[test]
fn a_summary_that_names_a_template_no_project_uses_still_gets_a_card() {
    let mut app = empty_fixture(120, 40);
    let _ = app.start();
    let mut projects: Vec<Project> = sample_projects(2);
    projects[0].template = "orphan".to_string();
    update(&mut app, Msg::Summary(Box::new(sample_summary(2))));
    update(
        &mut app,
        Msg::Discovered {
            generation: 1,
            projects,
        },
    );
    let slugs: Vec<&str> = app
        .templates
        .cards
        .iter()
        .map(|c| c.slug.as_str())
        .collect();
    assert!(slugs.contains(&"orphan"), "{slugs:?}");
    assert_eq!(app.templates.count("orphan"), 1);
}

/// **A pane in the list's place is read before it is shown**, so going into
/// it is instant: on a window with no room beside or under the list, moving
/// through the list still reads the row the pane would show.
#[test]
fn a_small_window_still_reads_the_detail_so_the_pane_opens_at_once() {
    let mut app = fixture(12, 80, 24);
    assert!(
        app.pane_behind_list(),
        "80×24 puts the pane in the list's place"
    );
    let effects = press(&mut app, Key::ch('j'));
    let selected = app.library.selected().unwrap().path.clone();
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::LoadDetail(path) if *path == selected)),
        "the hidden pane's row is read: {effects:?}"
    );
}

/// **Typing a search never moves the pane.** The table's claim on the width is
/// measured over the whole library, so the one long name a query filters out
/// does not hand the pane a new place on the next keystroke.
#[test]
fn typing_a_search_never_moves_the_pane() {
    let mut app = empty_fixture(120, 40);
    let _ = app.start();
    let mut projects = sample_projects(6);
    projects[0].name = format!("2026-01-01_{}_ID0001", "Extended_Directors_Cut_".repeat(4));
    update(&mut app, Msg::Summary(Box::new(sample_summary(6))));
    update(
        &mut app,
        Msg::Discovered {
            generation: 1,
            projects,
        },
    );
    let before = app.regions();
    assert_eq!(
        before.placement,
        Some(fastf::tui::layout::Placement::Below),
        "one long name puts the pane under the list"
    );
    press(&mut app, Key::ch('/'));
    for c in "lullaby".chars() {
        press(&mut app, Key::ch(c));
        assert_eq!(app.regions(), before, "the pane moved on `{c}`");
    }
}

/// **The list's border peeks at a pane that is out of sight**: the selected
/// project's notes and todos, in the pane's own words, and nothing for a
/// project that has neither.
#[test]
fn the_peek_says_what_the_hidden_pane_holds() {
    use fastf::tui::app::data::ProjectDetail;

    let mut app = fixture(6, 80, 24);
    let path = app.library.selected().unwrap().path.clone();
    update(
        &mut app,
        Msg::Detail {
            path,
            detail: Box::new(ProjectDetail {
                notes: vec![
                    fastf::core::body::Note {
                        timestamp: None,
                        text: "one".to_string(),
                    },
                    fastf::core::body::Note {
                        timestamp: None,
                        text: "two".to_string(),
                    },
                ],
                todos: (0..4)
                    .map(|n| fastf::core::body::Todo {
                        done: n < 1,
                        text: format!("task {n}"),
                        phase: None,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }),
        },
    );
    let frame = fastf::tui::testing::render_to_string(&app, 80, 24);
    let bottom = frame
        .lines()
        .find(|line| line.contains('└'))
        .expect("the table's bottom border");
    assert!(
        bottom.contains("2 notes · 1/4 todos done"),
        "the peek is on the border: {bottom}"
    );

    // A project with nothing in it: a plain border.
    press(&mut app, Key::ch('j'));
    let path = app.library.selected().unwrap().path.clone();
    update(
        &mut app,
        Msg::Detail {
            path,
            detail: Box::default(),
        },
    );
    let frame = fastf::tui::testing::render_to_string(&app, 80, 24);
    let bottom = frame.lines().find(|line| line.contains('└')).unwrap();
    assert!(
        !bottom.contains("todo") && !bottom.contains("note"),
        "{bottom}"
    );

    // With the pane in view, the pane says it and the border does not.
    press(&mut app, Key::plain(KeyCode::Right));
    let frame = fastf::tui::testing::render_to_string(&app, 80, 24);
    assert!(!frame.contains("todos done ┘"), "{frame}");
}
