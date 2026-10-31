use uzdoom_loader::config::{AddonInfo, Config};

fn config() -> Config {
    let mut config = Config::default();
    for (key, enabled) in [("a", true), ("b", false), ("c", true)] {
        config.addons.insert(key.to_string(), AddonInfo { path: format!("/m/{}.pk3", key), enabled });
        config.addon_order.push(key.to_string());
    }
    config.settings.skill = Some(3);
    config
}

fn order(config: &Config) -> Vec<&str> {
    config.addon_order.iter().map(String::as_str).collect()
}

fn enabled(config: &Config) -> Vec<&str> {
    config
        .addon_order
        .iter()
        .filter(|k| config.addons[*k].enabled)
        .map(String::as_str)
        .collect()
}

#[test]
fn test_save_and_apply_profile_restores_order_selection_and_options() {
    let mut config = config();
    config.save_profile("coop");
    assert!(!config.active_profile_modified());

    config.move_down("a");
    config.set_all_enabled(false);
    config.settings.skill = Some(5);
    config.settings.show_suggestions = false;
    assert!(config.active_profile_modified());

    assert_eq!(config.apply_profile("coop"), Some(0));
    assert_eq!(order(&config), vec!["a", "b", "c"]);
    assert_eq!(enabled(&config), vec!["a", "c"]);
    assert_eq!(config.settings.skill, Some(3));
    assert!(!config.settings.show_suggestions, "show_suggestions is not part of a profile");
    assert!(!config.active_profile_modified());
}

#[test]
fn test_apply_profile_with_new_and_deleted_addons() {
    let mut config = config();
    config.save_profile("p");
    config.delete_addon_by_name("a");
    config.addons.insert("d".to_string(), AddonInfo { path: "/m/d.pk3".to_string(), enabled: true });
    config.addon_order.insert(0, "d".to_string());

    assert_eq!(config.apply_profile("p"), Some(1), "one enabled addon is gone");
    assert_eq!(order(&config), vec!["b", "c", "d"], "new addons go to the end");
    assert_eq!(enabled(&config), vec!["c"]);
    assert!(!config.active_profile_modified(), "deleted addons don't count as modified");
}

#[test]
fn test_apply_unknown_profile() {
    let mut config = config();
    assert_eq!(config.apply_profile("nope"), None);
    assert_eq!(order(&config), vec!["a", "b", "c"]);
}

#[test]
fn test_rename_and_delete_profile() {
    let mut config = config();
    config.save_profile("one");
    config.save_profile("two");
    assert!(!config.rename_profile("one", "two"), "won't overwrite");
    assert!(config.rename_profile("two", "three"));
    assert_eq!(config.active_profile.as_deref(), Some("three"));
    config.delete_profile("three");
    assert_eq!(config.active_profile, None);
    assert_eq!(config.profiles.keys().collect::<Vec<_>>(), vec!["one"]);
}

#[test]
fn test_profiles_survive_save_load() {
    let path = std::env::temp_dir().join(format!("uzdoom-loader-profiles-{}.json", std::process::id()));
    let mut config = config();
    config.save_profile("x");
    config.save(&path).unwrap();
    let loaded = Config::load(&path);
    assert_eq!(loaded.profiles["x"], config.profiles["x"]);
    assert_eq!(loaded.active_profile.as_deref(), Some("x"));
}
