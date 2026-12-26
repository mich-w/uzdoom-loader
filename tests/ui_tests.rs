use std::path::PathBuf;
use uzdoom_loader::config::{AddonInfo, Config, FolderInfo};
use uzdoom_loader::ui::{App, TreeItem};

/// A path in the temp dir that no other test (or parallel test run) uses.
fn temp_file(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    std::env::temp_dir().join(format!("uzdoom-ui-{}-{}-{}", std::process::id(), n, name))
}

fn sample_config() -> Config {
    let mut config = Config::default();
    config.addons.insert("addon1.wad".to_string(), AddonInfo { path: "/home/user/doom/addons/addon1.wad".to_string(), enabled: true });
    config.addon_order.push("addon1.wad".to_string());
    config.addons.insert("addon2.pk3".to_string(), AddonInfo { path: "/home/user/doom/addons/addon2.pk3".to_string(), enabled: false });
    config.addon_order.push("addon2.pk3".to_string());
    config.addons.insert("other.wad".to_string(), AddonInfo { path: "/home/user/doom/other.wad".to_string(), enabled: true });
    config.addon_order.push("other.wad".to_string());
    config
}

#[test]
fn test_menu_commands_list() {
    let config = Config::default();
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    let commands = app.get_menu_commands();
    assert!(!commands.is_empty());
    let action_names: Vec<_> = commands.iter().map(|(name, _, _)| *name).collect();
    assert!(action_names.contains(&"Enable / Disable"));
    assert!(action_names.contains(&"Play"));
    assert!(action_names.contains(&"Quit"));
    assert!(action_names.contains(&"Move Up"));
    assert!(action_names.contains(&"Move Down"));
}

#[test]
fn test_folder_menu_commands_list() {
    let commands = App::get_folder_menu_commands();
    assert!(!commands.is_empty());
    let action_names: Vec<_> = commands.iter().map(|(name, _, _)| *name).collect();
    assert!(action_names.contains(&"Add Folder"));
    assert!(action_names.contains(&"Remove Folder"));
    assert!(action_names.contains(&"Quit"));
    assert!(action_names.contains(&"Rescan Folders"));
    assert!(action_names.contains(&"Select All"));
}

#[test]
fn test_help_items_list() {
    let items = App::get_help_items();
    assert!(!items.is_empty());
    let names: Vec<_> = items.iter().map(|(name, _)| *name).collect();
    assert!(names.contains(&"Move the Cursor"));
    assert!(names.contains(&"Quit"));
    assert!(names.contains(&"Enable / Disable an Addon or Folder"));
    assert!(names.contains(&"Play (Launch the Game)"));
}

#[test]
fn test_menu_action_tuple_count() {
    let config = Config::default();
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    let commands = app.get_menu_commands();
    for (name, key, _action) in commands {
        assert!(!name.is_empty(), "Menu action name should not be empty");
        assert!(!key.is_empty(), "Menu action key should not be empty");
    }
}

#[test]
fn test_folder_menu_action_tuple_count() {
    let commands = App::get_folder_menu_commands();
    for (name, key, _action) in commands {
        assert!(!name.is_empty(), "Folder menu action name should not be empty");
        assert!(!key.is_empty(), "Folder menu action key should not be empty");
    }
}

#[test]
fn test_app_new_empty_config() {
    let config = Config::default();
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    assert!(!app.is_add_mode());
}

#[test]
fn test_app_new_with_config() {
    let config = sample_config();
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    assert!(!app.get_tree_items().is_empty());
}

#[test]
fn test_get_tree_items_basic() {
    let config = sample_config();
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    let items = app.get_tree_items();
    assert!(!items.is_empty());
    assert!(matches!(items[0], TreeItem::Folder { .. }));
}

#[test]
fn test_get_tree_items_empty_config() {
    let config = Config::default();
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    let items = app.get_tree_items();
    assert!(items.is_empty());
}

#[test]
fn test_get_tree_items_folder_structure() {
    let mut config = sample_config();
    config.set_folder_expanded("/home/user/doom/addons", true);
    config.set_folder_expanded("/home/user/doom", true);
    let app = App::new(config, temp_file("unused.json"), "uzdoom", false);
    let items = app.get_tree_items();
    
    let folders: Vec<_> = items.iter().filter(|i| matches!(i, TreeItem::Folder { .. })).collect();
    let files: Vec<_> = items.iter().filter(|i| matches!(i, TreeItem::File { .. })).collect();
    
    assert!(folders.len() >= 2);
    assert!(files.len() >= 2);
}

#[test]
fn test_addon_info_default_path() {
    let addon = AddonInfo { path: String::new(), enabled: true };
    assert!(addon.path.is_empty());
}

#[test]
fn test_addon_info_enabled_true() {
    let addon = AddonInfo { path: "/test.wad".to_string(), enabled: true };
    assert!(addon.enabled);
}

#[test]
fn test_addon_info_enabled_false() {
    let addon = AddonInfo { path: "/test.wad".to_string(), enabled: false };
    assert!(!addon.enabled);
}

#[test]
fn test_folder_info_default_expanded() {
    let folder = FolderInfo { expanded: true, selected: false };
    assert!(folder.expanded);
}

#[test]
fn test_folder_info_default_selected() {
    let folder = FolderInfo { expanded: true, selected: false };
    assert!(!folder.selected);
}

#[test]
fn test_config_clone() {
    let config = sample_config();
    let cloned = config.clone();
    assert_eq!(config.addons.len(), cloned.addons.len());
    assert_eq!(config.addon_order.len(), cloned.addon_order.len());
}

#[test]
fn test_config_toggle_show_suggestions() {
    let mut config = sample_config();
    let tmp_path = temp_file("suggestions.json");
    config.save(&tmp_path).ok();
    
    config.toggle_show_suggestions(&tmp_path).ok();
    assert!(!config.settings.show_suggestions);
    
    config.toggle_show_suggestions(&tmp_path).ok();
    assert!(config.settings.show_suggestions);
    
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn test_config_save_load() {
    let config = sample_config();
    let tmp_path = temp_file("save-load.json");
    
    config.save(&tmp_path).ok();
    let loaded = Config::load(&tmp_path);
    
    assert_eq!(config.addons.len(), loaded.addons.len());
    assert_eq!(config.addon_order.len(), loaded.addon_order.len());
    
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn test_config_save_load_preserves_order() {
    let mut config = sample_config();
    config.addon_order.swap(0, 2);
    let tmp_path = temp_file("order.json");
    
    config.save(&tmp_path).ok();
    let loaded = Config::load(&tmp_path);
    
    assert_eq!(config.addon_order, loaded.addon_order);
    
    let _ = std::fs::remove_file(&tmp_path);
}

#[cfg(unix)]
#[test]
fn test_config_save_load_preserves_folders() {
    let mut config = sample_config();
    config.folders.insert("/test/folder".to_string(), FolderInfo { expanded: true, selected: false });
    let tmp_path = temp_file("folders.json");
    
    config.save(&tmp_path).ok();
    let loaded = Config::load(&tmp_path);
    
    assert!(loaded.folders.contains_key("/test/folder"));
    
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn test_config_load_nonexistent() {
    let nonexistent = temp_file("config-xyz.json");
    let config = Config::load(&nonexistent);
    assert!(config.addons.is_empty());
}

#[test]
fn test_config_load_invalid_json() {
    let dir = temp_file("invalid");
    std::fs::create_dir_all(&dir).unwrap();
    let tmp_path = dir.join("cfg.json");
    std::fs::write(&tmp_path, "{ invalid json }").unwrap();

    let config = Config::load(&tmp_path);
    assert!(config.addons.is_empty());
    assert!(config.load_warning.is_some());

    let _ = std::fs::remove_dir_all(&dir); // with the .invalid-<time> backup
}

/// `{}` is not a config (the top-level fields are required, so a stray JSON file passed with `-c`
/// isn't taken for an empty config and overwritten): it is backed up and the loader starts empty.
#[test]
fn test_config_load_empty_object_is_invalid() {
    let dir = temp_file("empty");
    std::fs::create_dir_all(&dir).unwrap();
    let tmp_path = dir.join("cfg.json");
    std::fs::write(&tmp_path, "{}").unwrap();

    let config = Config::load(&tmp_path);
    assert!(config.addons.is_empty());
    assert!(config.addon_order.is_empty());
    let warning = config.load_warning.expect("{} is reported as invalid");
    assert!(warning.contains("backed up"), "{}", warning);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_config_load_preserves_settings() {
    let tmp_path = temp_file("settings.json");
    let json = r#"{
        "addons": {},
        "addon_order": [],
        "folders": {},
        "settings": { "show_suggestions": false }
    }"#;
    std::fs::write(&tmp_path, json).ok();
    
    let config = Config::load(&tmp_path);
    assert!(!config.settings.show_suggestions);
    
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn test_config_total_count_empty() {
    let config = Config::default();
    assert_eq!(config.total_count(), 0);
}

#[test]
fn test_config_selected_count_empty() {
    let config = Config::default();
    assert_eq!(config.selected_count(), 0);
}

#[test]
fn test_config_get_ordered_enabled_empty() {
    let config = Config::default();
    let enabled = config.get_ordered_enabled();
    assert!(enabled.is_empty());
}

#[test]
fn test_config_addon_order_after_multiple_addons() {
    let mut config = Config::default();
    config.addons.insert("a.wad".to_string(), AddonInfo { path: "/a.wad".to_string(), enabled: true });
    config.addon_order.push("a.wad".to_string());
    config.addons.insert("b.wad".to_string(), AddonInfo { path: "/b.wad".to_string(), enabled: true });
    config.addon_order.push("b.wad".to_string());
    config.addons.insert("c.wad".to_string(), AddonInfo { path: "/c.wad".to_string(), enabled: true });
    config.addon_order.push("c.wad".to_string());
    
    config.move_up("c.wad");
    config.move_up("c.wad");
    
    assert_eq!(config.addon_order[0], "c.wad");
    assert_eq!(config.addon_order[1], "a.wad");
    assert_eq!(config.addon_order[2], "b.wad");
}

#[test]
fn test_config_toggle_addon_multiple_times() {
    let mut config = Config::default();
    config.addons.insert("test.wad".to_string(), AddonInfo { path: "/test.wad".to_string(), enabled: true });
    config.addon_order.push("test.wad".to_string());
    
    config.toggle_addon("test.wad");
    config.toggle_addon("test.wad");
    config.toggle_addon("test.wad");
    
    assert!(!config.addons["test.wad"].enabled);
}

#[test]
fn test_config_delete_addon_cleans_order() {
    let mut config = Config::default();
    for i in 0..5 {
        let name = format!("addon{}.wad", i);
        config.addons.insert(name.clone(), AddonInfo { path: format!("/{}.wad", i), enabled: true });
        config.addon_order.push(name);
    }
    
    config.delete_addon("addon2.wad");
    config.delete_addon("addon0.wad");
    
    assert_eq!(config.addon_order.len(), 3);
    assert!(!config.addon_order.contains(&"addon0.wad".to_string()));
    assert!(!config.addon_order.contains(&"addon2.wad".to_string()));
}

#[test]
fn test_config_addon_path_empty_config() {
    let config = Config::default();
    assert!(config.addon_path("nonexistent").is_none());
}

#[test]
fn test_config_get_folder_expanded_empty_config() {
    let config = Config::default();
    assert!(config.get_folder_expanded("/any/path"));
}

#[test]
fn test_config_toggle_folder_selection_empty_config() {
    let mut config = Config::default();
    config.toggle_folder_selection("/any/path");
    assert!(!config.folders.contains_key("/any/path"));
}

#[test]
fn test_config_set_folder_expanded_empty_config() {
    let mut config = Config::default();
    config.set_folder_expanded("/new/path", true);
    assert!(config.get_folder_expanded("/new/path"));
}

#[test]
fn test_config_check_addon_paths_empty() {
    let mut config = Config::default();
    config.check_addon_paths();
    assert!(config.missing_addons.is_empty());
    assert!(config.missing_scan_paths.is_empty());
}

fn press(app: &mut App, code: crossterm::event::KeyCode) {
    app.handle_key(code, crossterm::event::KeyModifiers::NONE);
}

fn type_text(app: &mut App, text: &str) {
    for c in text.chars() {
        press(app, crossterm::event::KeyCode::Char(c));
    }
}

#[test]
fn test_add_folder_from_empty_state_with_shortcut_letters_in_path() {
    use crossterm::event::KeyCode;
    let root = std::env::temp_dir().join(format!("uzdoom-ui-add-{}", std::process::id()));
    let dir = root.join("quake-jk");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("one.pk3"), b"").unwrap();
    std::fs::write(dir.join("two.wad"), b"").unwrap();
    std::fs::write(dir.join("notes.txt"), b"").unwrap();

    let mut app = App::new(Config::default(), root.join("cfg.json"), "uzdoom", true);
    press(&mut app, KeyCode::Char('p'));
    assert!(app.is_add_mode(), "p opens add mode even with no addons");
    type_text(&mut app, &dir.to_string_lossy());
    press(&mut app, KeyCode::Enter);

    assert!(!app.is_add_mode(), "Enter confirms the typed folder");
    let files: Vec<String> = app
        .get_tree_items()
        .into_iter()
        .filter_map(|i| match i {
            TreeItem::File { label, .. } => Some(label),
            _ => None,
        })
        .collect();
    assert_eq!(files.len(), 2, "{:?}", files);
    assert!(files.contains(&"one.pk3".to_string()));
}

#[test]
fn test_add_mode_invalid_path_stays_open() {
    use crossterm::event::KeyCode;
    let mut app = App::new(Config::default(), temp_file("unused.json"), "uzdoom", true);
    press(&mut app, KeyCode::Char('p'));
    type_text(&mut app, "/definitely/not/here.pk3");
    press(&mut app, KeyCode::Enter);
    assert!(app.is_add_mode());
    press(&mut app, KeyCode::Esc);
    assert!(!app.is_add_mode());
}

#[test]
fn test_select_all_key_does_not_toggle() {
    use crossterm::event::KeyCode;
    let mut config = sample_config();
    for addon in config.addons.values_mut() {
        addon.enabled = false;
    }
    config.addons.values_mut().next().unwrap().enabled = true;
    let mut app = App::new(config, temp_file("unused.json"), "uzdoom", true);
    press(&mut app, KeyCode::Char('a'));
    let all_selected = app
        .get_tree_items()
        .iter()
        .all(|i| matches!(i, TreeItem::Folder { .. } | TreeItem::File { selected: true, .. }));
    assert!(all_selected);
}

fn tree_app() -> App {
    let mut config = Config::default();
    for i in 0..30 {
        let name = format!("addon{:02}.pk3", i);
        let folder = if i < 15 { "/mods/a" } else { "/mods/b" };
        config.addons.insert(name.clone(), AddonInfo { path: format!("{}/{}", folder, name), enabled: false });
        config.addon_order.push(name);
    }
    App::new(config, temp_file("unused.json"), "uzdoom", true)
}

#[test]
fn test_collapse_all_keeps_cursor_on_parent_folder() {
    use crossterm::event::KeyCode;
    let mut app = tree_app();
    // Folder a (0), 15 files (1..=15), folder b (16), files...; go to addon20 (index 21).
    for _ in 0..21 {
        press(&mut app, KeyCode::Down);
    }
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('-'));
    assert_eq!(app.get_tree_items().len(), 2);
    // Cursor must be on folder b: Space toggles all of b's addons (addon20 was on, so b is mixed → all on).
    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Char('+'));
    let selected: Vec<String> = app
        .get_tree_items()
        .into_iter()
        .filter_map(|i| match i {
            TreeItem::File { label, selected: true, .. } => Some(label),
            _ => None,
        })
        .collect();
    assert_eq!(selected.len(), 15, "{:?}", selected);
    assert!(selected.iter().all(|n| n.as_str() >= "addon15.pk3"));
}

#[test]
fn test_missing_addons_can_be_selected_with_keyboard() {
    use crossterm::event::KeyCode;
    let mut app = tree_app();
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Delete);
    let files = app
        .get_tree_items()
        .iter()
        .filter(|i| matches!(i, TreeItem::File { .. }))
        .count();
    assert_eq!(files, 29, "Down from the folder lands on its first addon (even if missing)");
}

fn file_labels(app: &App) -> Vec<String> {
    app.get_tree_items()
        .into_iter()
        .filter_map(|i| match i {
            TreeItem::File { label, .. } => Some(label),
            _ => None,
        })
        .collect()
}

#[test]
fn test_filter_limits_tree_and_select_all() {
    use crossterm::event::KeyCode;
    let mut app = tree_app();
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "ADDON1");
    let labels = file_labels(&app);
    assert_eq!(labels.len(), 10, "addon10..addon19: {:?}", labels);
    assert!(labels.iter().all(|l| l.starts_with("addon1")));

    press(&mut app, KeyCode::Enter); // keep the filter, leave the input
    press(&mut app, KeyCode::Char('a')); // select all matches only
    press(&mut app, KeyCode::Esc); // clear the filter
    assert_eq!(file_labels(&app).len(), 30);
    let enabled: Vec<String> = app
        .get_tree_items()
        .into_iter()
        .filter_map(|i| match i {
            TreeItem::File { label, selected: true, .. } => Some(label),
            _ => None,
        })
        .collect();
    assert_eq!(enabled.len(), 10, "{:?}", enabled);
}

#[test]
fn test_filter_refuses_reorder_and_shows_collapsed_matches() {
    use crossterm::event::KeyCode;
    let mut app = tree_app();
    press(&mut app, KeyCode::Char('-')); // collapse all
    assert_eq!(file_labels(&app).len(), 0);
    press(&mut app, KeyCode::Char('/'));
    type_text(&mut app, "addon2");
    assert_eq!(file_labels(&app).len(), 10, "filtering shows matches inside collapsed folders");
    press(&mut app, KeyCode::Enter);
    let before = file_labels(&app);
    press(&mut app, KeyCode::Char('w'));
    assert_eq!(file_labels(&app), before, "no reordering while filtered");
}

#[test]
fn test_move_collapsed_folder_past_collapsed_folder() {
    use crossterm::event::KeyCode;
    let mut app = tree_app(); // folder a: addon00..14, folder b: addon15..29
    press(&mut app, KeyCode::Char('-')); // collapse all: [a] [b]
    press(&mut app, KeyCode::Down); // cursor on folder b
    press(&mut app, KeyCode::Char('w')); // move b above a
    let folders: Vec<String> = app
        .get_tree_items()
        .into_iter()
        .filter_map(|i| match i {
            TreeItem::Folder { name, .. } => Some(name),
            _ => None,
        })
        .collect();
    assert_eq!(folders, vec!["/mods/b".to_string(), "/mods/a".to_string()]);
    // The cursor followed folder b: moving it down again restores the original order.
    press(&mut app, KeyCode::Char('s'));
    press(&mut app, KeyCode::Char('+'));
    assert_eq!(file_labels(&app).first().map(String::as_str), Some("addon00.pk3"));
}

/// Open the command menu and run the entry called `name`.
fn run_menu_entry(app: &mut App, name: &str) {
    use crossterm::event::KeyCode;
    let index = app
        .get_menu_commands()
        .iter()
        .position(|(n, _, _)| *n == name)
        .unwrap_or_else(|| panic!("no menu entry {:?}", name));
    press(app, KeyCode::Char('m'));
    for _ in 0..index {
        press(app, KeyCode::Down);
    }
    press(app, KeyCode::Enter);
}

#[test]
fn test_clear_config_from_menu_with_backup() {
    use crossterm::event::KeyCode;
    let dir = std::env::temp_dir().join(format!("uzdoom-ui-clear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut config = sample_config();
    config.settings.warp = "7".to_string();
    let mut app = App::new(config, dir.join("config.json"), "uzdoom", true);

    run_menu_entry(&mut app, "Clear Config…");
    assert!(app.is_popup_active());
    press(&mut app, KeyCode::Enter); // Cancel is preselected
    assert!(!app.is_popup_active());
    assert_eq!(file_labels(&app).len(), 3, "cancel keeps everything");

    run_menu_entry(&mut app, "Clear Config…");
    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left); // -> "Clear addons & scan paths"
    press(&mut app, KeyCode::Enter);
    assert!(app.get_tree_items().is_empty());

    let saved = Config::load(&dir.join("config.json"));
    assert!(saved.addons.is_empty());
    assert_eq!(saved.settings.warp, "7", "launch options are kept");
    let backup = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().starts_with("config.json.before-clear-"))
        .expect("a backup is written");
    assert_eq!(Config::load(&backup.path()).addons.len(), 3, "the backup has the old addons");
}

#[test]
fn test_unconfirmed_launch_options_are_not_saved() {
    use crossterm::event::{KeyCode, KeyModifiers};
    let dir = std::env::temp_dir().join(format!("uzdoom-ui-launch-opts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let file = dir.join("cfg.json");
    let mut app = App::new(sample_config(), file.clone(), "uzdoom", true);
    press(&mut app, KeyCode::Char('e'));
    for _ in 0..5 {
        press(&mut app, KeyCode::Down); // to Post args
    }
    type_text(&mut app, "+unconfirmed");
    assert_eq!(app.config().settings.post_args, "+unconfirmed", "edits apply live");

    app.save_if_changed(); // what autosave does
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(!saved.contains("+unconfirmed"), "autosave wrote unconfirmed launch options");

    app.handle_key(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(app.config().settings.post_args, "", "Ctrl+C discards them like Esc");
    assert!(!app.is_popup_active());
}

#[test]
fn test_folder_header_counts_its_own_run() {
    let mut config = Config::default();
    for path in ["/a/1.pk3", "/a/2.pk3", "/b/3.pk3", "/a/4.pk3"] {
        config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: false });
        config.addon_order.push(path.to_string());
    }
    let app = App::new(config, temp_file("unused.json"), "uzdoom", true);
    let counts: Vec<(String, usize)> = app
        .get_tree_items()
        .into_iter()
        .filter_map(|i| match i {
            TreeItem::Folder { name, child_count, .. } => Some((name, child_count)),
            TreeItem::File { .. } => None,
        })
        .collect();
    assert_eq!(counts, vec![("/a".to_string(), 2), ("/b".to_string(), 1), ("/a".to_string(), 1)]);
}
