use std::env;
use std::fs;
use std::path::PathBuf;

use uzdoom_loader::config::{AddonInfo, Config, FolderInfo};

fn sample_config() -> Config {
    let mut config = Config::default();
    config.addons.insert("addon1".to_string(), AddonInfo { path: "/path/to/addon1.wad".to_string(), enabled: true });
    config.addon_order.push("addon1".to_string());
    config.addons.insert("addon2".to_string(), AddonInfo { path: "/path/to/addon2.wad".to_string(), enabled: false });
    config.addon_order.push("addon2".to_string());
    config.addons.insert("addon3".to_string(), AddonInfo { path: "/path/to/addon3.wad".to_string(), enabled: true });
    config.addon_order.push("addon3".to_string());
    config
}

fn sample_config_with_real_files() -> (Config, PathBuf) {
    let tmp_dir = env::temp_dir();
    let dir = tmp_dir.join(format!("uzdoom-loader-tests-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();

    let mut config = Config::default();
    let p1 = dir.join("addon1.wad");
    let p2 = dir.join("addon2.wad");
    let p3 = dir.join("addon3.wad");
    fs::write(&p1, "").unwrap();
    fs::write(&p2, "").unwrap();
    fs::write(&p3, "").unwrap();

    config.addons.insert("addon1".to_string(), AddonInfo { path: p1.to_string_lossy().to_string(), enabled: true });
    config.addon_order.push("addon1".to_string());
    config.addons.insert("addon2".to_string(), AddonInfo { path: p2.to_string_lossy().to_string(), enabled: false });
    config.addon_order.push("addon2".to_string());
    config.addons.insert("addon3".to_string(), AddonInfo { path: p3.to_string_lossy().to_string(), enabled: true });
    config.addon_order.push("addon3".to_string());
    (config, dir)
}

#[test]
fn test_toggle_addon() {
    let mut config = sample_config();
    config.toggle_addon("addon1");
    assert!(!config.addons["addon1"].enabled);
    config.toggle_addon("addon1");
    assert!(config.addons["addon1"].enabled);
}

#[test]
fn test_toggle_nonexistent_addon() {
    let mut config = sample_config();
    config.toggle_addon("addon999");
    assert!(!config.addons.contains_key("addon999"));
}

#[test]
fn test_delete_addon() {
    let mut config = sample_config();
    config.delete_addon("addon2");
    assert!(!config.addons.contains_key("addon2"));
    assert!(!config.addon_order.contains(&"addon2".to_string()));
    assert_eq!(config.addons.len(), 2);
    assert_eq!(config.addon_order.len(), 2);
}

#[test]
fn test_delete_nonexistent_addon() {
    let mut config = sample_config();
    config.delete_addon("addon999");
    assert_eq!(config.addons.len(), 3);
}

#[test]
fn test_move_up_first_item() {
    let mut config = sample_config();
    config.move_up("addon1");
    assert_eq!(config.addon_order[0], "addon1");
    assert_eq!(config.addon_order[1], "addon2");
    assert_eq!(config.addon_order[2], "addon3");
}

#[test]
fn test_move_up_middle_item() {
    let mut config = sample_config();
    config.move_up("addon2");
    assert_eq!(config.addon_order[0], "addon2");
    assert_eq!(config.addon_order[1], "addon1");
    assert_eq!(config.addon_order[2], "addon3");
}

#[test]
fn test_move_up_last_item() {
    let mut config = sample_config();
    config.move_up("addon3");
    // move_up only swaps with previous item, doesn't wrap around
    assert_eq!(config.addon_order[0], "addon1");
    assert_eq!(config.addon_order[1], "addon3");
    assert_eq!(config.addon_order[2], "addon2");
}

#[test]
fn test_move_up_nonexistent_item() {
    let mut config = sample_config();
    config.move_up("addon999");
    assert_eq!(config.addon_order[0], "addon1");
    assert_eq!(config.addon_order[1], "addon2");
    assert_eq!(config.addon_order[2], "addon3");
}

#[test]
fn test_move_down_first_item() {
    let mut config = sample_config();
    config.move_down("addon1");
    assert_eq!(config.addon_order[0], "addon2");
    assert_eq!(config.addon_order[1], "addon1");
    assert_eq!(config.addon_order[2], "addon3");
}

#[test]
fn test_move_down_middle_item() {
    let mut config = sample_config();
    config.move_down("addon2");
    assert_eq!(config.addon_order[0], "addon1");
    assert_eq!(config.addon_order[1], "addon3");
    assert_eq!(config.addon_order[2], "addon2");
}

#[test]
fn test_move_down_last_item() {
    let mut config = sample_config();
    config.move_down("addon3");
    assert_eq!(config.addon_order[0], "addon1");
    assert_eq!(config.addon_order[1], "addon2");
    assert_eq!(config.addon_order[2], "addon3");
}

#[test]
fn test_move_down_nonexistent_item() {
    let mut config = sample_config();
    config.move_down("addon999");
    assert_eq!(config.addon_order[0], "addon1");
    assert_eq!(config.addon_order[1], "addon2");
    assert_eq!(config.addon_order[2], "addon3");
}

/// Order: a/1 a/2 | b/1 | a/3 c/1 -> runs [a: 0..2] [b: 2..3] [a: 3..4] [c: 4..5]
fn runs_config() -> Config {
    let mut config = Config::default();
    for path in ["/a/1.pk3", "/a/2.pk3", "/b/1.pk3", "/a/3.pk3", "/c/1.pk3"] {
        config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: false });
        config.addon_order.push(path.to_string());
    }
    config
}

fn run_folders(config: &Config) -> Vec<String> {
    config.folder_runs().into_iter().map(|(folder, _)| folder).collect()
}

#[test]
fn test_folder_runs() {
    let config = runs_config();
    let runs = config.folder_runs();
    assert_eq!(run_folders(&config), vec!["/a", "/b", "/a", "/c"]);
    assert_eq!(runs[0].1, 0..2);
    assert_eq!(runs[3].1, 4..5);
}

#[test]
fn test_move_run_down_swaps_whole_groups() {
    let mut config = runs_config();
    assert_eq!(config.move_run(0, 1), Some(1));
    assert_eq!(config.addon_order[..3], ["/b/1.pk3", "/a/1.pk3", "/a/2.pk3"]);
    // The moved /a block now touches the other /a run, so they merge into one group.
    assert_eq!(run_folders(&config), vec!["/b", "/a", "/c"]);
}

#[test]
fn test_move_run_up_merges_and_reports_new_index() {
    let mut config = runs_config();
    assert_eq!(config.move_run(2, -1), Some(0), "a/3 joins the first /a group");
    assert_eq!(config.addon_order, ["/a/1.pk3", "/a/2.pk3", "/a/3.pk3", "/b/1.pk3", "/c/1.pk3"]);
}

#[test]
fn test_move_run_at_edges_does_nothing() {
    let mut config = runs_config();
    let before = config.addon_order.clone();
    assert_eq!(config.move_run(0, -1), None);
    assert_eq!(config.move_run(3, 1), None);
    assert_eq!(config.move_run(9, 1), None);
    assert_eq!(config.addon_order, before);
}

#[test]
fn test_normalize_order_drops_dangling_and_appends_missing() {
    let mut config = runs_config();
    config.addon_order.insert(1, "ghost".to_string());
    config.addon_order.push("/a/1.pk3".to_string());
    config.addon_order.retain(|k| k != "/c/1.pk3");
    config.normalize_order();
    assert_eq!(config.addon_order, ["/a/1.pk3", "/a/2.pk3", "/b/1.pk3", "/a/3.pk3", "/c/1.pk3"]);
}

#[test]
fn test_selected_count() {
    let config = sample_config();
    assert_eq!(config.selected_count(), 2);
}

#[test]
fn test_total_count() {
    let config = sample_config();
    assert_eq!(config.total_count(), 3);
}

#[test]
fn test_get_ordered_enabled() {
    let config = sample_config();
    let enabled = config.get_ordered_enabled();
    assert_eq!(enabled.len(), 2);
    assert_eq!(enabled[0].0, "addon1");
    assert_eq!(enabled[1].0, "addon3");
}

#[test]
fn test_get_ordered_enabled_all_disabled() {
    let mut config = sample_config();
    for addon in config.addons.values_mut() {
        addon.enabled = false;
    }
    let enabled = config.get_ordered_enabled();
    assert!(enabled.is_empty());
}

#[test]
fn test_addon_path() {
    let config = sample_config();
    let path = config.addon_path("addon1").unwrap();
    assert_eq!(path, PathBuf::from("/path/to/addon1.wad"));
}

#[test]
fn test_addon_path_not_found() {
    let config = sample_config();
    assert!(config.addon_path("addon999").is_none());
}

#[test]
fn test_set_folder_expanded_existing() {
    let mut config = sample_config();
    config.folders.insert("/some/folder".to_string(), FolderInfo { expanded: true, selected: false });
    config.set_folder_expanded("/some/folder", false);
    assert!(!config.get_folder_expanded("/some/folder"));
}

#[test]
fn test_set_folder_expanded_new() {
    let mut config = sample_config();
    config.set_folder_expanded("/new/folder", true);
    assert!(config.get_folder_expanded("/new/folder"));
}

#[test]
fn test_get_folder_expanded_nonexistent() {
    let config = sample_config();
    assert!(config.get_folder_expanded("/nonexistent"), "tree folders default to expanded");
}

#[test]
fn test_toggle_folder_selection() {
    let mut config = sample_config();
    config.folders.insert("/some/folder".to_string(), FolderInfo { expanded: true, selected: false });
    config.toggle_folder_selection("/some/folder");
    assert!(config.folders["/some/folder"].selected);
    config.toggle_folder_selection("/some/folder");
    assert!(!config.folders["/some/folder"].selected);
}

#[test]
fn test_toggle_folder_selection_nonexistent() {
    let mut config = sample_config();
    config.toggle_folder_selection("/nonexistent");
    assert!(!config.folders.contains_key("/nonexistent"));
}

#[test]
fn test_select_all_folders() {
    let mut config = sample_config();
    config.folders.insert("/folder1".to_string(), FolderInfo { expanded: true, selected: false });
    config.folders.insert("/folder2".to_string(), FolderInfo { expanded: false, selected: false });
    config.select_all_folders();
    assert!(config.folders["/folder1"].selected);
    assert!(config.folders["/folder2"].selected);
}

#[test]
fn test_deselect_all_folders() {
    let mut config = sample_config();
    config.folders.insert("/folder1".to_string(), FolderInfo { expanded: true, selected: true });
    config.folders.insert("/folder2".to_string(), FolderInfo { expanded: false, selected: true });
    config.deselect_all_folders();
    assert!(!config.folders["/folder1"].selected);
    assert!(!config.folders["/folder2"].selected);
}

#[test]
fn test_selected_folder_count() {
    let mut config = sample_config();
    config.folders.insert("/folder1".to_string(), FolderInfo { expanded: true, selected: true });
    config.folders.insert("/folder2".to_string(), FolderInfo { expanded: false, selected: true });
    config.folders.insert("/folder3".to_string(), FolderInfo { expanded: true, selected: false });
    assert_eq!(config.selected_folder_count(), 2);
}

#[test]
fn test_selected_folder_count_empty() {
    let config = sample_config();
    assert_eq!(config.selected_folder_count(), 0);
}

#[test]
fn test_check_addon_paths_existing() {
    let (mut config, _tmp) = sample_config_with_real_files();
    config.check_addon_paths();
    assert!(config.missing_addons.is_empty());
}

#[test]
fn test_check_addon_paths_missing() {
    let mut config = Config::default();
    config.addons.insert("existing.wad".to_string(), AddonInfo { path: concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml").to_string(), enabled: true });
    config.addon_order.push("existing.wad".to_string());
    config.addons.insert("missing.wad".to_string(), AddonInfo { path: "/nonexistent/path.wad".to_string(), enabled: true });
    config.addon_order.push("missing.wad".to_string());
    config.check_addon_paths();
    assert_eq!(config.missing_addons.len(), 1);
    assert!(config.missing_addons.contains(&"missing.wad".to_string()));
}

#[test]
fn test_clear_missing_addons() {
    let mut config = sample_config();
    config.missing_addons = vec!["addon1".to_string(), "addon2".to_string()];
    config.clear_missing_addons();
    assert!(config.missing_addons.is_empty());
    assert!(!config.addons.contains_key("addon1"));
    assert!(!config.addons.contains_key("addon2"));
    assert_eq!(config.addons.len(), 1);
    assert_eq!(config.addon_order.len(), 1);
}

#[test]
fn test_clear_missing_addons_with_missing_scan_paths() {
    let mut config = sample_config();
    config.missing_addons = vec!["addon1".to_string()];
    config.folders.insert("/missing/path".to_string(), FolderInfo { expanded: true, selected: false });
    config.missing_scan_paths = vec!["/missing/path".to_string()];
    config.clear_missing_addons();
    assert!(config.missing_addons.is_empty());
    assert!(config.missing_scan_paths.is_empty());
    assert!(!config.folders.contains_key("/missing/path"));
}

#[test]
fn test_clear_missing_addons_nonexistent() {
    let mut config = sample_config();
    config.missing_addons = vec!["nonexistent.wad".to_string()];
    config.clear_missing_addons();
    assert!(config.missing_addons.is_empty());
    assert_eq!(config.addons.len(), 3);
}

#[test]
fn test_delete_folder() {
    let mut config = Config::default();
    config.addons.insert("folder1_a.wad".to_string(), AddonInfo { path: "/folder1/a.wad".to_string(), enabled: true });
    config.addon_order.push("folder1_a.wad".to_string());
    config.addons.insert("folder1_b.wad".to_string(), AddonInfo { path: "/folder1/b.wad".to_string(), enabled: false });
    config.addon_order.push("folder1_b.wad".to_string());
    config.addons.insert("other.wad".to_string(), AddonInfo { path: "/other/wad".to_string(), enabled: true });
    config.addon_order.push("other.wad".to_string());
    config.folders.insert("/folder1".to_string(), FolderInfo { expanded: true, selected: false });
    config.delete_folder("/folder1");
    assert!(!config.addons.contains_key("folder1_a.wad"));
    assert!(!config.addons.contains_key("folder1_b.wad"));
    assert!(config.addons.contains_key("other.wad"));
    assert!(!config.folders.contains_key("/folder1"));
}

#[test]
fn test_delete_folder_no_addons() {
    let mut config = sample_config();
    config.folders.insert("/empty".to_string(), FolderInfo { expanded: true, selected: false });
    config.delete_folder("/empty");
    assert!(!config.folders.contains_key("/empty"));
    assert_eq!(config.addons.len(), 3);
}

#[cfg(unix)]
#[test]
fn test_resolve_addon_path_keeps_symlinked_file() {
    let dir = scratch_dir("resolve");
    fs::create_dir_all(dir.join("store")).unwrap();
    fs::create_dir_all(dir.join("mods")).unwrap();
    fs::write(dir.join("store").join("real.pk3"), b"").unwrap();
    std::os::unix::fs::symlink(dir.join("store").join("real.pk3"), dir.join("mods").join("link.pk3")).unwrap();
    // The parent is canonicalized ("mods/../mods"), the symlinked file itself is not.
    let resolved = Config::resolve_addon_path(&dir.join("mods").join("..").join("mods").join("link.pk3"));
    assert_eq!(resolved, dir.join("mods").join("link.pk3"));
}

#[test]
fn test_default_config() {
    let config = Config::default();
    assert!(config.addons.is_empty());
    assert!(config.addon_order.is_empty());
    assert!(config.folders.is_empty());
    assert!(config.missing_addons.is_empty());
    assert!(config.missing_scan_paths.is_empty());
    assert!(config.settings.show_suggestions);
}

#[test]
fn test_addon_order_preserved_after_removal() {
    let mut config = sample_config();
    config.addon_order.push("addon4".to_string());
    config.addons.insert("addon4".to_string(), AddonInfo { path: "/path/to/addon4.wad".to_string(), enabled: false });
    config.delete_addon("addon2");
    assert_eq!(config.addon_order, vec!["addon1", "addon3", "addon4"]);
}

mod missing_search {
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use uzdoom_loader::config::{find_files_by_name, search_missing_addons, AddonInfo, Config};

    fn tree(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("uzdoom-loader-search-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("deep").join("er")).unwrap();
        std::fs::create_dir_all(root.join(".hidden")).unwrap();
        std::fs::write(root.join("deep").join("er").join("moved.pk3"), b"").unwrap();
        std::fs::write(root.join(".hidden").join("secret.wad"), b"").unwrap();
        root
    }

    #[test]
    fn test_find_files_by_name_recursive_full_path() {
        let root = tree("recursive");
        let names = vec!["moved.pk3".to_string(), "secret.wad".to_string(), "gone.wad".to_string()];
        let found = find_files_by_name(std::slice::from_ref(&root), &names, &AtomicBool::new(false));
        assert_eq!(found.get("moved.pk3"), Some(&root.join("deep").join("er").join("moved.pk3")));
        assert!(!found.contains_key("secret.wad"), "hidden dirs are skipped");
        assert!(!found.contains_key("gone.wad"));
    }

    #[test]
    fn test_find_files_by_name_cancelled() {
        let root = tree("cancel");
        let found = find_files_by_name(&[root], &["moved.pk3".to_string()], &AtomicBool::new(true));
        assert!(found.is_empty());
    }

    #[test]
    fn test_search_and_apply_missing() {
        let root = tree("apply");
        let mut config = Config::default();
        for name in ["moved.pk3", "gone.wad"] {
            config.addons.insert(
                name.to_string(),
                AddonInfo { path: format!("/nowhere/{}", name), enabled: true },
            );
            config.addon_order.push(name.to_string());
        }
        config.check_addon_paths();
        assert_eq!(config.missing_addons.len(), 2);

        let result = search_missing_addons(&config.missing_file_names(), std::slice::from_ref(&root), &AtomicBool::new(false));
        assert!(result.report.contains("1/2 found"), "{}", result.report);
        let applied = config.apply_missing_search(&result);

        assert_eq!(PathBuf::from(&config.addons["moved.pk3"].path), root.join("deep").join("er").join("moved.pk3"));
        assert_eq!(applied.disabled, ["moved.pk3"]);
        assert!(!config.addons["moved.pk3"].enabled, "a file name doesn't prove it's the same addon");
        assert_eq!(config.missing_addons, vec!["gone.wad".to_string()]);
    }

    #[test]
    fn test_two_missing_addons_with_the_same_name_count_one_found_file_once() {
        let root = tree("same-name");
        let mut config = Config::default();
        for key in ["/gone1/moved.pk3", "/gone2/moved.pk3"] {
            config.addons.insert(key.to_string(), AddonInfo { path: key.to_string(), enabled: true });
            config.addon_order.push(key.to_string());
        }
        config.check_addon_paths();
        let result = search_missing_addons(&config.missing_file_names(), std::slice::from_ref(&root), &AtomicBool::new(false));
        assert!(result.report.contains("1/2 found, 1 still missing"), "{}", result.report);
        assert_eq!(result.found.len(), 1);
        assert_eq!(config.apply_missing_search(&result).applied, 1);
        assert_eq!(config.missing_addons.len(), 1);
    }

    #[test]
    fn test_apply_missing_search_skips_files_already_used() {
        let root = tree("used");
        let found = root.join("deep").join("er").join("moved.pk3").to_string_lossy().to_string();
        let mut config = Config::default();
        config.addons.insert(found.clone(), AddonInfo { path: found.clone(), enabled: false });
        config.addons.insert("moved.pk3".to_string(), AddonInfo { path: "/gone/moved.pk3".to_string(), enabled: true });
        config.addon_order.extend([found.clone(), "moved.pk3".to_string()]);
        config.check_addon_paths();
        let result = search_missing_addons(&config.missing_file_names(), std::slice::from_ref(&root), &AtomicBool::new(false));
        assert_eq!(result.found.len(), 1);
        assert_eq!(config.apply_missing_search(&result).applied, 0, "the file already belongs to another addon");
    }
}

#[test]
fn test_load_invalid_json_backs_up_file() {
    let dir = std::env::temp_dir().join(format!("uzdoom-loader-invalid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cfg.json");
    std::fs::write(&path, "{ not json").unwrap();

    let config = Config::load(&path);
    assert!(config.addons.is_empty());
    let warning = config.load_warning.expect("should warn about invalid config");
    assert!(warning.contains("backed up"), "{}", warning);

    let backups: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with("cfg.json.invalid-"))
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read_to_string(backups[0].path()).unwrap(), "{ not json");
}

#[test]
fn test_set_all_enabled_selects_and_deselects_everything() {
    let mut config = Config::default();
    for (name, enabled) in [("a.pk3", true), ("b.pk3", false), ("c.wad", false)] {
        config.addons.insert(name.to_string(), AddonInfo { path: format!("/x/{}", name), enabled });
        config.addon_order.push(name.to_string());
    }
    config.set_all_enabled(true);
    assert_eq!(config.selected_count(), 3);
    config.set_all_enabled(true);
    assert_eq!(config.selected_count(), 3, "select all must not toggle");
    config.set_all_enabled(false);
    assert_eq!(config.selected_count(), 0);
}

#[test]
fn test_merge_keeps_existing_entries() {
    let mut config = Config::default();
    config.addons.insert("a.pk3".to_string(), AddonInfo { path: "/old/a.pk3".to_string(), enabled: false });
    config.addon_order.push("a.pk3".to_string());

    let mut other = Config::default();
    for name in ["a.pk3", "b.pk3"] {
        other.addons.insert(name.to_string(), AddonInfo { path: format!("/new/{}", name), enabled: true });
        other.addon_order.push(name.to_string());
    }
    other.folders.insert("/new".to_string(), FolderInfo { expanded: true, selected: false });

    config.merge(other);
    // /new/a.pk3 is a different file than /old/a.pk3, so it is added under its path.
    assert_eq!(config.addon_order, vec!["a.pk3".to_string(), "/new/a.pk3".to_string(), "b.pk3".to_string()]);
    assert_eq!(config.addons["a.pk3"].path, "/old/a.pk3");
    assert!(!config.addons["a.pk3"].enabled);
    assert!(config.addons["b.pk3"].enabled);
    assert!(config.folders.contains_key("/new"));
}

#[test]
fn test_merge_same_path_enables_existing_instead_of_duplicating() {
    let mut config = Config::default();
    config.addons.insert("a.pk3".to_string(), AddonInfo { path: "/mods/a.pk3".to_string(), enabled: false });
    config.addon_order.push("a.pk3".to_string());

    let mut other = Config::default();
    other.addons.insert("/mods/a.pk3".to_string(), AddonInfo { path: "/mods/a.pk3".to_string(), enabled: true });
    other.addon_order.push("/mods/a.pk3".to_string());

    config.merge(other);
    assert_eq!(config.addon_order, vec!["a.pk3".to_string()]);
    assert!(config.addons["a.pk3"].enabled);
}

#[test]
fn test_expanding_tree_folder_does_not_add_scan_path() {
    let mut config = Config::default();
    config.folders.insert("/mods".to_string(), FolderInfo { expanded: true, selected: false });
    config.set_folder_expanded("/mods/sub", false);
    assert!(!config.get_folder_expanded("/mods/sub"));
    assert_eq!(config.folders.len(), 1);
}

#[cfg(unix)]
#[test]
fn test_normalize_scan_paths_moves_nested_entries() {
    let mut config = Config::default();
    config.folders.insert("/mods".to_string(), FolderInfo { expanded: true, selected: false });
    config.folders.insert("/mods/sub".to_string(), FolderInfo { expanded: false, selected: false });
    config.folders.insert("/mods-other".to_string(), FolderInfo { expanded: true, selected: false });
    config.normalize_scan_paths();
    let keys: Vec<&String> = config.folders.keys().collect();
    assert_eq!(keys, vec!["/mods", "/mods-other"]);
    assert!(!config.get_folder_expanded("/mods/sub"));
}

fn scanned_config() -> Config {
    let mut config = Config::default();
    config.folders.insert("/mods".to_string(), FolderInfo { expanded: true, selected: false });
    for (name, path) in [("a.pk3", "/mods/a.pk3"), ("b.pk3", "/mods/sub/b.pk3"), ("c.wad", "/elsewhere/c.wad")] {
        config.addons.insert(name.to_string(), AddonInfo { path: path.to_string(), enabled: true });
        config.addon_order.push(name.to_string());
    }
    config
}

#[test]
fn test_remove_scan_path_removes_nested_addons() {
    let mut config = scanned_config();
    config.remove_scan_path("/mods");
    assert!(config.folders.is_empty());
    assert_eq!(config.addon_order, vec!["c.wad".to_string()]);
}

#[test]
fn test_deleted_addon_under_scan_path_is_excluded_from_rescan() {
    let root = std::env::temp_dir().join(format!("uzdoom-loader-exclude-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let root = uzdoom_loader::platform::canonicalize(&root).unwrap();
    std::fs::write(root.join("keep.pk3"), b"").unwrap();
    std::fs::write(root.join("drop.pk3"), b"").unwrap();

    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&root));
    assert_eq!(config.addons.len(), 2);

    let drop = root.join("drop.pk3").to_string_lossy().to_string();
    assert!(config.addons.contains_key(&drop), "scanned addons are keyed by path");
    config.delete_addon(&drop);
    config.rescan_configured_folders();
    assert!(!config.addons.contains_key(&drop), "deleted addon must not come back");

    config.add_folders(std::slice::from_ref(&root));
    assert!(config.addons.contains_key(&drop), "re-adding the folder restores it");
}

#[test]
fn test_delete_addon_outside_scan_path_is_not_excluded() {
    let mut config = scanned_config();
    config.delete_addon("c.wad");
    assert!(config.excluded_paths.is_empty());
    config.delete_addon("b.pk3");
    assert!(config.excluded_paths.contains("/mods/sub/b.pk3"));
}

#[test]
fn test_save_is_atomic_and_creates_dirs() {
    let dir = std::env::temp_dir().join(format!("uzdoom-loader-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("nested").join("cfg.json");
    let mut config = Config::default();
    config.settings.post_args = "-skill 4".to_string();
    config.save(&path).unwrap();
    assert!(!dir.join("nested").join("cfg.json.tmp").exists());
    assert_eq!(Config::load(&path).settings.post_args, "-skill 4");
}

#[test]
fn test_rescan_relocates_moved_addon_and_keeps_same_named_files() {
    let root = std::env::temp_dir().join(format!("uzdoom-loader-dupes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("one")).unwrap();
    std::fs::create_dir_all(root.join("two")).unwrap();
    let root = uzdoom_loader::platform::canonicalize(&root).unwrap();
    std::fs::write(root.join("one").join("same.pk3"), b"").unwrap();
    std::fs::write(root.join("two").join("same.pk3"), b"").unwrap();
    std::fs::write(root.join("two").join("moved.wad"), b"").unwrap();

    let mut config = Config::default();
    config.addons.insert(
        "moved.wad".to_string(),
        AddonInfo { path: root.join("old").join("moved.wad").to_string_lossy().to_string(), enabled: true },
    );
    config.addon_order.push("moved.wad".to_string());

    let summary = config.add_folders(std::slice::from_ref(&root));
    assert_eq!(summary.added, 2, "same-named files in different folders are both added: {:?}", summary);
    assert_eq!(summary.relocated, 1);
    assert_eq!(config.addons["moved.wad"].path, root.join("two").join("moved.wad").to_string_lossy());
    assert!(!config.addons["moved.wad"].enabled, "a relocated addon is disabled until checked");
    assert_eq!(summary.disabled, vec!["moved.wad".to_string()]);
    let same: Vec<String> = config.addons.keys().filter(|k| k.ends_with("same.pk3")).cloned().collect();
    assert_eq!(same.len(), 2);
    assert!(same.iter().all(|k| config.addon_label(k) == "same.pk3"));
    assert_eq!(summary.describe(), "2 new addons, 1 relocated, disabled until you check them: moved.wad");

    let again = config.rescan_configured_folders();
    assert_eq!((again.added, again.relocated), (0, 0));
}

#[test]
fn test_search_reports_progress() {
    use std::sync::{atomic::AtomicBool, Mutex};
    use uzdoom_loader::config::{search_missing_addons_with_progress, SearchProgress};
    let root = std::env::temp_dir().join(format!("uzdoom-loader-progress-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("a").join("b")).unwrap();
    std::fs::write(root.join("a").join("b").join("x.pk3"), b"").unwrap();
    let progress = Mutex::new(SearchProgress::default());
    let missing = vec![("key".to_string(), "x.pk3".to_string())];
    let result = search_missing_addons_with_progress(&missing, std::slice::from_ref(&root), &AtomicBool::new(false), &progress);
    assert_eq!(result.found.len(), 1);
    let progress = progress.lock().unwrap();
    assert!(progress.dirs_scanned >= 2, "{:?}", *progress);
}

#[test]
fn test_clear_addons_keeps_launch_options_and_profiles() {
    let mut config = scanned_config();
    config.excluded_paths.insert("/mods/x.pk3".to_string());
    config.set_folder_expanded("/mods/sub", false);
    config.settings.skill = Some(3);
    config.save_profile("p");
    config.clear_addons();
    assert!(config.addons.is_empty() && config.addon_order.is_empty() && config.folders.is_empty());
    assert!(config.tree_expanded.is_empty() && config.excluded_paths.is_empty());
    assert_eq!(config.settings.skill, Some(3));
    assert!(config.profiles.contains_key("p"));
}

#[test]
fn test_reset_keeps_only_the_suggestions_setting() {
    let mut config = scanned_config();
    config.settings.skill = Some(3);
    config.settings.show_suggestions = false;
    config.save_profile("p");
    config.reset();
    assert!(config.addons.is_empty() && config.profiles.is_empty() && config.active_profile.is_none());
    assert_eq!(config.settings.skill, None);
    assert!(!config.settings.show_suggestions);
}

#[test]
fn test_backup_path_is_next_to_the_config() {
    let backup = Config::backup_path(std::path::Path::new("/cfg/config.json"), "before-clear");
    assert_eq!(backup.parent(), Some(std::path::Path::new("/cfg")));
    assert!(backup.file_name().unwrap().to_string_lossy().starts_with("config.json.before-clear-"));
}

/// Fresh, empty directory for one test (unique per test name and process).
fn scratch_dir(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("uzdoom-loader-cfg-{}-{}", name, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    uzdoom_loader::platform::canonicalize(&dir).unwrap()
}

fn backups_of(dir: &std::path::Path, prefix: &str) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .map(|e| e.path())
        .collect()
}

#[test]
fn test_load_invalid_utf8_is_backed_up_like_bad_json() {
    let dir = scratch_dir("utf8");
    let path = dir.join("cfg.json");
    let mut bytes = br#"{"addons":{},"addon_order":[],"folders":{},"settings":{"show_suggestions":true,"post_args":"caf"#.to_vec();
    bytes.extend_from_slice(&[0xE9]); // Latin-1 "é": not UTF-8
    bytes.extend_from_slice(br#""}}"#);
    fs::write(&path, &bytes).unwrap();

    let config = Config::load(&path);
    let warning = config.load_warning.clone().expect("invalid UTF-8 must be reported");
    assert!(warning.contains("backed up"), "{}", warning);
    let backups = backups_of(&dir, "cfg.json.invalid-");
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), bytes);
    assert!(config.protected_path.is_none(), "backed up, so saving is allowed");
}

#[cfg(unix)]
#[test]
fn test_load_unreadable_config_refuses_to_save_over_it() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch_dir("unreadable");
    let path = dir.join("cfg.json");
    let original = r#"{"addons":{},"addon_order":[],"folders":{},"settings":{"show_suggestions":true}}"#;
    fs::write(&path, original).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&path).is_ok() {
        // Running as root: permissions don't apply, nothing to test.
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }

    let mut config = Config::load(&path);
    let warning = config.load_warning.clone().expect("unreadable config must be reported");
    assert!(warning.contains("could not be read") && warning.contains("NOT be saved"), "{}", warning);
    assert_eq!(config.protected_path.as_deref(), Some(path.as_path()));
    assert!(config.save(&path).is_err(), "must not replace the unreadable file");
    // Other files (e.g. a before-clear backup) can still be written, and reset keeps the protection.
    assert!(config.save(&dir.join("other.json")).is_ok());
    config.reset();
    assert!(config.save(&path).is_err());

    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original);
}

#[test]
fn test_fresh_key_avoids_taken_keys() {
    let mut config = Config::default();
    assert_eq!(config.fresh_key("/m/a.pk3"), "/m/a.pk3");
    for key in ["/m/a.pk3", "/m/a.pk3#2"] {
        config.addons.insert(key.to_string(), AddonInfo { path: "/elsewhere/a.pk3".to_string(), enabled: true });
    }
    assert_eq!(config.fresh_key("/m/a.pk3"), "/m/a.pk3#3");
}

/// After a relocation the addon's key is its old path. A new file at that old path must get its own
/// key instead of overwriting the relocated addon.
#[test]
fn test_rescan_new_file_at_relocated_addons_old_path() {
    let root = scratch_dir("reloc-collision");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("a.pk3"), b"x").unwrap();
    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&root));
    let key = root.join("a.pk3").to_string_lossy().to_string();
    config.toggle_addon(&key);

    fs::rename(root.join("a.pk3"), root.join("sub").join("a.pk3")).unwrap();
    assert_eq!(config.rescan_configured_folders().relocated, 1);
    let moved = root.join("sub").join("a.pk3").to_string_lossy().to_string();
    assert_eq!(config.addons[&key].path, moved);
    config.toggle_addon(&key); // relocating disabled it until checked

    fs::write(root.join("a.pk3"), b"y").unwrap();
    let summary = config.rescan_configured_folders();
    assert_eq!((summary.added, summary.relocated), (1, 0));
    assert_eq!(config.addons[&key].path, moved, "relocated addon kept");
    assert!(config.addons[&key].enabled, "and its enabled state");
    let new_key = config.key_for_path(&key).expect("new file at the old path is added");
    assert_ne!(new_key, key);
    assert!(!config.addons[&new_key].enabled);
    assert_eq!(config.addon_order.len(), 2);
    assert_eq!(config.addon_order[0], key, "relocated addon keeps its place");
}

#[test]
fn test_merge_new_file_at_relocated_addons_old_path() {
    let root = scratch_dir("reloc-merge");
    let old_path = root.join("a.pk3").to_string_lossy().to_string();
    let mut config = Config::default();
    config.addons.insert(old_path.clone(), AddonInfo { path: root.join("sub").join("a.pk3").to_string_lossy().to_string(), enabled: true });
    config.addon_order.push(old_path.clone());

    let mut other = Config::default();
    other.addons.insert(old_path.clone(), AddonInfo { path: old_path.clone(), enabled: true });
    other.addon_order.push(old_path.clone());
    config.merge(other);

    assert_eq!(config.addons.len(), 2);
    assert_eq!(config.addons[&old_path].path, root.join("sub").join("a.pk3").to_string_lossy());
    let launched: Vec<PathBuf> = config.get_ordered_enabled().into_iter().map(|(_, p)| p).collect();
    assert_eq!(launched, vec![root.join("sub").join("a.pk3"), root.join("a.pk3")], "each file once");
}

#[test]
fn test_add_file_keeps_exclusions_and_existing_scan_path() {
    let root = scratch_dir("add-file-excl");
    for name in ["keep.pk3", "drop.pk3", "gone.pk3"] {
        fs::write(root.join(name), b"").unwrap();
    }
    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&root));
    let path = |name: &str| root.join(name).to_string_lossy().to_string();
    config.delete_addon(&path("drop.pk3"));
    config.delete_addon(&path("gone.pk3"));

    fs::write(root.join("new.pk3"), b"").unwrap();
    config.add_files(&[root.join("new.pk3"), root.join("gone.pk3")]).unwrap();

    assert!(config.key_for_path(&path("drop.pk3")).is_none(), "a deleted addon came back");
    assert!(config.excluded_paths.contains(&path("drop.pk3")));
    let gone = config.key_for_path(&path("gone.pk3")).expect("explicitly named file is added again");
    assert!(config.addons[&gone].enabled);
    assert!(!config.excluded_paths.contains(&path("gone.pk3")));
    assert!(config.addons[&config.key_for_path(&path("new.pk3")).unwrap()].enabled);
    assert_eq!(config.folders.keys().collect::<Vec<_>>(), vec![&root.to_string_lossy().to_string()], "no nested scan path");
}

#[test]
fn test_add_file_registers_and_scans_its_folder() {
    let root = scratch_dir("add-file-folder");
    fs::write(root.join("a.pk3"), b"").unwrap();
    fs::write(root.join("b.wad"), b"PWAD").unwrap();
    let mut config = Config::default();
    let summary = config.add_files(&[root.join("a.pk3")]).unwrap();
    assert_eq!(summary.added, 1, "the sibling is found");
    assert!(config.folders.contains_key(&*root.to_string_lossy()));
    let a = config.key_for_path(&root.join("a.pk3").to_string_lossy()).unwrap();
    assert_eq!(config.addon_order[0], a, "the named file comes first");
    assert!(config.addons[&a].enabled);
    let b = config.key_for_path(&root.join("b.wad").to_string_lossy()).unwrap();
    assert!(!config.addons[&b].enabled);

    // Adding a known file again just enables it.
    config.toggle_addon(&a);
    config.add_files(&[root.join("a.pk3")]).unwrap();
    assert!(config.addons[&a].enabled);
    assert_eq!(config.addons.len(), 2);
}

#[test]
fn test_add_files_rejects_unusable_paths_without_changes() {
    let root = scratch_dir("add-file-bad");
    fs::create_dir_all(root.join("dir.pk3")).unwrap();
    fs::write(root.join("ok.pk3"), b"").unwrap();
    fs::write(root.join("notes.txt"), b"").unwrap();
    fs::write(root.join("doom2.wad"), b"IWAD").unwrap();
    // A same-named file elsewhere must never be substituted for a missing one.
    let mut config = Config::default();
    let errors = config
        .add_files(&[root.join("ok.pk3"), root.join("dir.pk3"), root.join("missing.pk3"), root.join("notes.txt"), root.join("doom2.wad")])
        .unwrap_err();
    assert_eq!(errors.len(), 4, "{:?}", errors);
    assert!(errors[0].contains("is a directory"), "{:?}", errors);
    assert!(errors[1].contains("missing.pk3: not found"), "{:?}", errors);
    assert!(errors[2].contains("only .wad, .pk3"), "{:?}", errors);
    assert!(errors[3].contains("IWAD"), "{:?}", errors);
    assert!(config.addons.is_empty() && config.folders.is_empty());
}

#[test]
fn test_relocation_only_within_the_same_scan_path() {
    let root = scratch_dir("reloc-scope");
    fs::create_dir_all(root.join("x")).unwrap();
    fs::create_dir_all(root.join("y")).unwrap();
    fs::write(root.join("x").join("maps.wad"), b"PWADx").unwrap();
    let mut config = Config::default();
    config.add_folders(&[root.join("x")]);
    let key = root.join("x").join("maps.wad").to_string_lossy().to_string();
    config.toggle_addon(&key);

    // The original disappears; an unrelated maps.wad shows up in another scan path.
    fs::remove_file(root.join("x").join("maps.wad")).unwrap();
    fs::write(root.join("y").join("maps.wad"), b"PWADy").unwrap();
    let summary = config.add_folders(&[root.join("y")]);
    assert_eq!((summary.added, summary.relocated), (1, 0), "{:?}", summary);
    assert_eq!(config.addons[&key].path, root.join("x").join("maps.wad").to_string_lossy(), "missing addon untouched");
    assert!(config.get_ordered_enabled().iter().all(|(_, p)| *p != root.join("y").join("maps.wad")), "unrelated file not launched");
}

#[test]
fn test_load_reports_relocated_addons_it_disabled() {
    let root = scratch_dir("reloc-load");
    fs::create_dir_all(root.join("mods").join("new")).unwrap();
    fs::write(root.join("mods").join("new").join("a.pk3"), b"").unwrap();
    let mut config = Config::default();
    config.folders.insert(root.join("mods").to_string_lossy().to_string(), FolderInfo { expanded: true, selected: false });
    let old = root.join("mods").join("old").join("a.pk3").to_string_lossy().to_string();
    config.addons.insert(old.clone(), AddonInfo { path: old.clone(), enabled: true });
    config.addon_order.push(old.clone());
    let file = root.join("cfg.json");
    config.save(&file).unwrap();

    let loaded = Config::load(&file);
    assert_eq!(loaded.addons[&old].path, root.join("mods").join("new").join("a.pk3").to_string_lossy());
    assert!(!loaded.addons[&old].enabled);
    let warning = loaded.load_warning.expect("the user is told");
    assert!(warning.contains("a.pk3"), "{}", warning);
}

#[cfg(unix)]
#[test]
fn test_scan_picks_up_symlinked_addon_files() {
    let root = scratch_dir("symlink-scan");
    fs::create_dir_all(root.join("store")).unwrap();
    fs::create_dir_all(root.join("mods")).unwrap();
    fs::write(root.join("store").join("real.pk3"), b"").unwrap();
    std::os::unix::fs::symlink(root.join("store").join("real.pk3"), root.join("mods").join("link.pk3")).unwrap();
    let mut config = Config::default();
    let summary = config.add_folders(&[root.join("mods")]);
    assert_eq!(summary.added, 1);
    let link = root.join("mods").join("link.pk3").to_string_lossy().to_string();
    assert!(config.key_for_path(&link).is_some(), "added as the link: {:?}", config.addons.keys().collect::<Vec<_>>());

    // The missing-addon search finds symlinked files too.
    use std::sync::atomic::AtomicBool;
    let found = uzdoom_loader::config::find_files_by_name(&[root.join("mods")], &["link.pk3".to_string()], &AtomicBool::new(false));
    assert_eq!(found.get("link.pk3"), Some(&root.join("mods").join("link.pk3")));
}

#[test]
fn test_load_clamps_out_of_range_skill() {
    let dir = scratch_dir("skill");
    let file = dir.join("cfg.json");
    let json = r#"{"addons":{},"addon_order":[],"folders":{},"settings":{"show_suggestions":true,"skill":0},
        "profiles":{"p":{"addon_order":[],"enabled":[],"settings":{"show_suggestions":true,"skill":9}}}}"#;
    fs::write(&file, json).unwrap();
    let config = Config::load(&file);
    assert!(config.load_warning.is_none(), "{:?}", config.load_warning);
    assert_eq!(config.settings.skill, Some(1));
    assert_eq!(config.profiles["p"].settings.skill, Some(5));
}

#[cfg(unix)]
#[test]
fn test_save_keeps_a_symlinked_config_a_symlink() {
    let dir = scratch_dir("symlink-save");
    fs::create_dir_all(dir.join("synced")).unwrap();
    Config::default().save(&dir.join("synced").join("config.json")).unwrap();
    std::os::unix::fs::symlink("synced/config.json", dir.join("config.json")).unwrap();

    let mut config = Config::load(&dir.join("config.json"));
    config.settings.post_args = "+changed".to_string();
    config.save(&dir.join("config.json")).unwrap();

    assert!(fs::symlink_metadata(dir.join("config.json")).unwrap().file_type().is_symlink(), "link replaced");
    assert!(fs::read_to_string(dir.join("synced").join("config.json")).unwrap().contains("+changed"));
    assert!(!dir.join("synced").join("config.json.tmp").exists() && !dir.join("config.json.tmp").exists());

    // A dangling link is followed too (the target is created).
    std::os::unix::fs::symlink("synced/new.json", dir.join("new.json")).unwrap();
    config.save(&dir.join("new.json")).unwrap();
    assert!(fs::symlink_metadata(dir.join("new.json")).unwrap().file_type().is_symlink());
    assert!(dir.join("synced").join("new.json").is_file());
}

#[cfg(unix)]
#[test]
fn test_normalize_scan_paths_merges_spellings_of_one_folder() {
    let mut config = Config::default();
    config.folders.insert("/mods".to_string(), FolderInfo { expanded: true, selected: true });
    config.folders.insert("/mods/".to_string(), FolderInfo { expanded: true, selected: false });
    config.folders.insert("/mods/sub/".to_string(), FolderInfo { expanded: false, selected: false });
    config.normalize_scan_paths();
    assert_eq!(config.folders.keys().collect::<Vec<_>>(), vec!["/mods"]);
    assert_eq!(config.tree_expanded.get("/mods/sub"), Some(&false), "nested one still moves to the tree state");
}

#[test]
fn test_scan_skips_trash_and_hidden_dirs() {
    let root = scratch_dir("trash");
    for dir in ["Trash", ".Trash-1000", ".git", "mods"] {
        fs::create_dir_all(root.join(dir)).unwrap();
        fs::write(root.join(dir).join(format!("{}.pk3", dir.trim_start_matches('.'))), b"").unwrap();
    }
    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&root));
    let labels: Vec<String> = config.addon_order.iter().map(|k| config.addon_label(k)).collect();
    assert_eq!(labels, vec!["mods.pk3".to_string()]);
}

#[test]
fn test_move_run_to_any_gap() {
    // The same as swapping with one neighbour after the other, for groups of different folders.
    let start = || {
        let mut config = Config::default();
        for path in ["/a/1", "/a/2", "/b/1", "/c/1", "/c/2", "/c/3", "/d/1"] {
            config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: false });
            config.addon_order.push(path.to_string());
        }
        config
    };
    for run in 0..4 {
        for gap in 0..=4usize {
            let mut stepped = start();
            let target = if gap > run { gap - 1 } else { gap };
            let mut at = run;
            while at != target {
                at = stepped.move_run(at, if target > at { 1 } else { -1 }).unwrap();
            }
            let mut config = start();
            let moved = config.move_run_to(run, gap);
            assert_eq!(moved, (target != run).then_some(target), "run {} to gap {}", run, gap);
            assert_eq!(config.addon_order, stepped.addon_order, "run {} to gap {}", run, gap);
        }
    }

    // Runs of the same folder that touch merge.
    let mut config = runs_config();
    assert_eq!(config.move_run_to(2, 0), Some(0));
    assert_eq!(config.addon_order[..3], ["/a/3.pk3", "/a/1.pk3", "/a/2.pk3"]);
    assert_eq!(run_folders(&config), vec!["/a", "/b", "/c"]);
    assert_eq!(config.move_run_to(5, 0), None);
    assert_eq!(config.move_run_to(0, 9), None);
}

#[test]
fn test_move_addon_to() {
    let mut config = runs_config();
    config.move_addon_to("/a/1.pk3", 2);
    assert_eq!(config.addon_order[..2], ["/a/2.pk3", "/a/1.pk3"]);
    config.move_addon_to("/c/1.pk3", 0);
    assert_eq!(config.addon_order, ["/c/1.pk3", "/a/2.pk3", "/a/1.pk3", "/b/1.pk3", "/a/3.pk3"]);
    let before = config.addon_order.clone();
    config.move_addon_to("/c/1.pk3", 0);
    config.move_addon_to("/c/1.pk3", 1);
    config.move_addon_to("/c/1.pk3", 6);
    config.move_addon_to("/gone.pk3", 1);
    assert_eq!(config.addon_order, before);
    config.move_addon_to("/c/1.pk3", 5);
    assert_eq!(config.addon_order.last().unwrap(), "/c/1.pk3");
}

#[cfg(unix)]
#[test]
fn test_shared_folder_of_the_addons() {
    let shared = |paths: &[&str]| {
        let mut config = Config::default();
        for path in paths {
            config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: true });
        }
        config.shared_folder().map(|p| p.to_string_lossy().into_owned())
    };
    assert_eq!(shared(&[]), None);
    assert_eq!(shared(&["/games/doom/a.wad", "/games/doom/b.wad"]), None, "one folder");
    assert_eq!(shared(&["/games/doom/x/a.wad", "/games/doom/y/b.wad"]).as_deref(), Some("/games/doom"));
    assert_eq!(shared(&["/games/doom/xa/a.wad", "/games/doom/xb/b.wad"]).as_deref(), Some("/games/doom"), "whole names");
    assert_eq!(shared(&["/games/doom/a.wad", "/games/doom/y/b.wad"]).as_deref(), Some("/games"), "doom keeps its name");
    assert_eq!(shared(&["/games/a.wad", "/other/b.wad"]), None);
}

#[test]
fn test_preferences_defaults_and_scan_at_start() {
    let dir = std::env::temp_dir().join(format!("uzdoom-loader-preferences-{}", std::process::id()));
    let mods = dir.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    let file = dir.join("config.json");
    // Configs from before have none, and one that is only partly there keeps the other defaults.
    std::fs::write(&file, r#"{"addons":{},"addon_order":[],"folders":{},"preferences":{"after_launch":"quit"}}"#).unwrap();
    let mut config = Config::load(&file);
    assert!(config.preferences.scan_at_start && config.preferences.mouse && config.preferences.check_save);
    assert_eq!(config.preferences.after_launch, uzdoom_loader::config::AfterLaunch::Quit);

    config.add_folders(std::slice::from_ref(&mods));
    std::fs::write(mods.join("new.wad"), b"PWAD\0\0\0\0\0\0\0\0").unwrap();
    config.preferences.scan_at_start = false;
    config.save(&file).unwrap();
    assert!(Config::load(&file).addons.is_empty(), "not looked for");
    config.preferences.scan_at_start = true;
    config.save(&file).unwrap();
    let mut config = Config::load(&file);
    assert_eq!(config.addons.len(), 1);
    config.reset();
    assert_eq!(config.preferences.after_launch, uzdoom_loader::config::AfterLaunch::Quit, "kept");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_shared_folder_without_anything_in_common() {
    // Like C: and D: on Windows: there is no common start to cut the paths down to.
    let mut config = Config::default();
    for path in ["mods/a.wad", "/doom/b.wad"] {
        config.addons.insert(path.to_string(), AddonInfo { path: path.to_string(), enabled: false });
    }
    assert_eq!(config.shared_folder(), None);
}
