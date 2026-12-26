//! Importing a setup from a launch command, a script or an engine log.

use std::path::{Path, PathBuf};

use uzdoom_loader::config::{AddonInfo, Config};
use uzdoom_loader::import::{parse_command, parse_log};
#[cfg(unix)]
use uzdoom_loader::import::{parse_source, Imported};

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-import-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn paths(v: &[&str]) -> Vec<PathBuf> {
    v.iter().map(PathBuf::from).collect()
}

#[cfg(unix)]
#[test]
fn test_flatpak_command_with_wrapper_forwarding_and_post_args() {
    let cmd = "DXVK_HUD=1 prime-run flatpak run --branch=stable --file-forwarding org.zdoom.UZDoom \
               -iwad @@ /games/DOOM2.WAD @@ -skill 4 -warp 1 3 -file @@ /mods/a.pk3 '/mods/b c.pk3' @@ \
               +map MAP01 -deh /mods/x.deh";
    let imported = parse_command(cmd, Path::new("/cwd")).unwrap();
    assert_eq!(
        imported,
        Imported {
            source: "launch command".into(),
            executable: Some("flatpak:org.zdoom.UZDoom".into()),
            pre_args: Some("DXVK_HUD=1 prime-run".into()),
            post_args: Some("+map MAP01".into()),
            iwad: Some("/games/DOOM2.WAD".into()),
            skill: Some(Some(4)),
            warp: Some("1 3".into()),
            files: paths(&["/mods/a.pk3", "/mods/b c.pk3", "/mods/x.deh"]),
            base_dir: Some("/cwd".into()),
            located: vec![],
        }
    );
}

#[cfg(unix)]
#[test]
fn test_plain_command_with_bare_files_and_relative_paths() {
    // From a real shell history: files without -file, one relative to the current folder.
    let cmd = r"gzdoom Pobrane/EDAY\ VANILLA\ .pk3 /usr/share/games/pb/Project_Brutality-master.pk3";
    let imported = parse_command(cmd, Path::new("/home/u")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("gzdoom"));
    assert_eq!(imported.pre_args.as_deref(), Some(""));
    assert_eq!(imported.iwad.as_deref(), Some(""), "no -iwad: engine default");
    assert_eq!(imported.skill, Some(None));
    assert_eq!(imported.files, paths(&["/home/u/Pobrane/EDAY VANILLA .pk3", "/usr/share/games/pb/Project_Brutality-master.pk3"]));
}

#[cfg(unix)]
#[test]
fn test_several_file_groups_and_custom_engine_path() {
    let imported = parse_command("/opt/doom/uzdoom -file a.pk3 -skill 3 -file b.wad c.pk3", Path::new("/m")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("/opt/doom/uzdoom"));
    assert_eq!(imported.files, paths(&["/m/a.pk3", "/m/b.wad", "/m/c.pk3"]));
    assert_eq!(imported.skill, Some(Some(3)));
}

#[cfg(unix)]
#[test]
fn test_console_line_and_unknown_engine() {
    let imported = parse_command("$ [FAKE] gamemoderun gzdoom -file /m/a.pk3", Path::new("/")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("gzdoom"));
    assert_eq!(imported.pre_args.as_deref(), Some("gamemoderun"));
    // An engine the loader doesn't know: the program before the first option.
    let other = parse_command("prime-run /opt/x/mydoom -file /m/a.pk3", Path::new("/")).unwrap();
    assert_eq!(other.executable.as_deref(), Some("/opt/x/mydoom"));
    assert_eq!(other.pre_args.as_deref(), Some("prime-run"));
    assert!(parse_command("-file a.pk3", Path::new("/")).is_err());
    assert!(parse_command("gzdoom -file 'unterminated", Path::new("/")).is_err());
}

#[cfg(unix)]
#[test]
fn test_script_uses_last_engine_line_and_its_folder() {
    let d = temp_dir("script");
    let script = d.join("play.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\n# old: gzdoom -file old.pk3\ncd somewhere\nexec flatpak run org.zdoom.UZDoom \\\n  -file mods/a.pk3 \\\n  +map E1M1\n",
    )
    .unwrap();
    let imported = parse_source(&script.to_string_lossy(), Path::new("/elsewhere")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("flatpak:org.zdoom.UZDoom"));
    assert_eq!(imported.files, vec![d.join("somewhere/mods/a.pk3")], "relative to where the script cd'd");
    assert_eq!(imported.post_args.as_deref(), Some("+map E1M1"));
}

#[test]
fn test_engine_log_lists_addons_after_the_iwad() {
    // Shaped like UZDoom's own output (game.log): engine files, a resource it loads for the IWAD,
    // the IWAD, more engine files, then the addons.
    let log = "UZDoom version 5.0.4\n\
        W_Init: Init WADfiles.\n\
        adding /app/share/games/uzdoom/uzdoom.pk3, 734 lumps\n\
        adding /app/share/games/uzdoom/game_support.pk3, 3310 lumps\n\
        adding /steam/Ultimate Doom/rerelease/id24res.wad, 530 lumps\n\
        adding /steam/Doom 2/base/DOOM2.WAD, 2919 lumps\n\
        adding /app/share/games/uzdoom/lights.pk3, 7 lumps\n\
        adding /app/share/games/uzdoom/brightmaps.pk3, 500 lumps\n\
        adding /media/DOOM Pack/Lexicon 1.1/lexicon-base-v1.1.pk3, 65087 lumps\n\
        adding /media/DOOM Pack/KETX, BUILD/pb_staging.pk3, 60866 lumps\n\
        I_Init: Setting up machine state.\n";
    let imported = parse_log(log).unwrap();
    assert_eq!(imported.source, "engine log");
    assert_eq!(imported.iwad.as_deref().map(Path::new), Some(Path::new("/steam/Doom 2/base/DOOM2.WAD")));
    assert_eq!(
        imported.files,
        paths(&["/media/DOOM Pack/Lexicon 1.1/lexicon-base-v1.1.pk3", "/media/DOOM Pack/KETX, BUILD/pb_staging.pk3"])
    );
    assert_eq!(imported.executable, None, "a log doesn't say how the engine was started");
    assert!(parse_log("just some text\n").is_none());
}

#[test]
fn test_import_setup_builds_a_profile_without_changing_the_current_setup() {
    let d = temp_dir("setup");
    let mods = d.join("mods");
    std::fs::create_dir_all(&mods).unwrap();
    for name in ["known.pk3", "other.pk3", "new.pk3"] {
        std::fs::write(mods.join(name), b"PWAD").unwrap();
    }
    let mut config = Config::default();
    for (name, enabled) in [("other.pk3", true), ("known.pk3", false)] {
        let path = mods.join(name).to_string_lossy().to_string();
        config.addons.insert(path.clone(), AddonInfo { path: path.clone(), enabled });
        config.addon_order.push(path);
    }
    config.settings.post_args = "+old".into();
    let key = |name: &str| mods.join(name).to_string_lossy().to_string();

    let imported = parse_command(
        &format!("gzdoom -skill 2 -file {} {} {}", mods.join("new.pk3").display(), key("known.pk3"), d.join("gone.pk3").display()),
        &d,
    )
    .unwrap();
    let result = config.import_setup(&imported);

    assert_eq!(result.added, [key("new.pk3")]);
    assert_eq!(result.problems.len(), 1, "{:?}", result.problems);
    assert!(result.problems[0].contains("gone.pk3"));
    assert_eq!(result.profile.enabled, [key("new.pk3"), key("known.pk3")], "in the command's order");
    assert_eq!(result.profile.addon_order[..2], [key("new.pk3"), key("known.pk3")]);
    assert!(result.profile.addon_order.contains(&key("other.pk3")));
    assert_eq!(result.profile.settings.executable, "gzdoom");
    assert_eq!(result.profile.settings.skill, Some(2));
    assert_eq!(result.profile.settings.post_args, "", "the command had no post args");

    // The current setup is unchanged: the new file is there but disabled.
    assert!(config.addons[&key("other.pk3")].enabled);
    assert!(!config.addons[&key("known.pk3")].enabled);
    assert!(!config.addons[&key("new.pk3")].enabled);
    assert_eq!(config.settings.post_args, "+old");

    config.apply_profile_data(&result.profile);
    let enabled: Vec<String> = config.get_ordered_enabled().into_iter().map(|(k, _)| k).collect();
    assert_eq!(enabled, [key("new.pk3"), key("known.pk3")]);
    assert_eq!(config.settings.skill, Some(2));
}

#[cfg(unix)]
#[test]
fn test_relative_paths_are_found_among_addons_and_in_scan_paths() {
    let dir = temp_dir("locate");
    let mods = dir.join("mods");
    for f in ["Lexicon/base.pk3", "Other/base.pk3", "hud/hud.pk3"] {
        std::fs::create_dir_all(mods.join(f).parent().unwrap()).unwrap();
        std::fs::write(mods.join(f), b"PWAD").unwrap();
    }
    let mut config = Config::default();
    config.add_folders(std::slice::from_ref(&mods));
    // Not an addon yet: only a scan path walk finds it.
    std::fs::create_dir_all(mods.join("new")).unwrap();
    std::fs::write(mods.join("new/monsters.wad"), b"PWAD").unwrap();
    let here = dir.join("scripts");
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(here.join("local.pk3"), b"PWAD").unwrap();

    let mut imported = parse_command(
        "uzdoom -file Lexicon/base.pk3 ../hud.pk3 local.pk3 monsters.wad base.pk3 gone.pk3",
        &here,
    )
    .unwrap();
    config.locate_imported_files(&mut imported);
    let mods_s = mods.to_string_lossy();
    assert_eq!(
        imported.files,
        vec![
            mods.join("Lexicon/base.pk3"),
            mods.join("hud/hud.pk3"),
            here.join("local.pk3"),       // exists where the command ran: kept
            mods.join("new/monsters.wad"), // under a scan path
            mods.join("Lexicon/base.pk3"), // ambiguous: the first addon in load order
            here.join("gone.pk3"),
        ],
        "in {}",
        mods_s
    );
    let given: Vec<(&str, usize)> = imported.located.iter().map(|l| (l.given.as_str(), l.matches)).collect();
    assert_eq!(given, [("Lexicon/base.pk3", 1), ("../hud.pk3", 1), ("monsters.wad", 1), ("base.pk3", 2)]);

    let result = config.import_setup(&imported);
    let added: Vec<PathBuf> = result.added.iter().map(PathBuf::from).collect();
    assert_eq!(added, [here.join("local.pk3"), mods.join("new/monsters.wad")]);
    assert_eq!(result.profile.enabled.len(), 4, "base.pk3 twice counts once: {:?}", result.profile.enabled);
    assert_eq!(result.problems.len(), 1, "gone.pk3: {:?}", result.problems);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_log_paths_are_not_relocated() {
    let config = Config::default();
    let mut imported = parse_log("adding /e/uzdoom.pk3, 3 lumps\nadding /x/DOOM2.WAD, 2 lumps\nadding /gone/a.pk3, 1 lumps").unwrap();
    config.locate_imported_files(&mut imported);
    assert_eq!(imported.files, paths(&["/gone/a.pk3"]));
    assert!(imported.located.is_empty());
}

#[test]
fn test_import_keeps_an_addon_relocated_by_its_scan_disabled() {
    let dir = temp_dir("relocate");
    std::fs::create_dir_all(dir.join("mods/other")).unwrap();
    std::fs::write(dir.join("mods/other/maps.wad"), b"PWAD").unwrap();
    std::fs::write(dir.join("mods/new.pk3"), b"PWAD").unwrap();
    // An old enabled addon, missing, that was under /mods/sub (no scan path covers it yet).
    let mut config = Config::default();
    let old = dir.join("mods/sub/maps.wad").to_string_lossy().to_string();
    config.addons.insert(old.clone(), AddonInfo { path: old.clone(), enabled: true });
    config.addon_order.push(old.clone());

    let imported = parse_command(&format!("uzdoom -file {}", dir.join("mods/new.pk3").display()), &dir).unwrap();
    let result = config.import_setup(&imported);
    assert_eq!(config.addons[&old].path, dir.join("mods").join("other").join("maps.wad").to_string_lossy(), "relocated by the scan");
    assert!(!config.addons[&old].enabled, "a different file with the same name stays off");
    assert_eq!(result.disabled, ["maps.wad"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_script_ending_with_exit_still_uses_the_engine_line() {
    let cmd = "#!/bin/sh\ngzdoom -iwad doom2.wad -file /mods/a.pk3\nstatus=$?\necho done\nexit $status\n";
    let imported = parse_command(cmd, Path::new("/s")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("gzdoom"));
    assert_eq!(imported.files, paths(&["/mods/a.pk3"]));
    assert_eq!(imported.iwad.as_deref(), Some("doom2.wad"), "a bare IWAD name is kept for the engine to find");

    // Unknown engine: the statement that loads files, not the last one.
    let imported = parse_command("mydoom -file /mods/a.pk3\nexit $?\n", Path::new("/s")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("mydoom"));
}

#[cfg(unix)]
#[test]
fn test_cd_statements_and_relative_programs() {
    let home = uzdoom_loader::input::expand_path("~");
    let cases = [
        ("cd ~/games/doom; exec gzdoom -file mods/a.pk3", home.join("games/doom/mods/a.pk3")),
        ("cd /opt/doom && ./gzdoom -file a.pk3", PathBuf::from("/opt/doom/a.pk3")),
        ("cd \"$(dirname \"$0\")\"\ngzdoom -file a.pk3", PathBuf::from("/scripts/a.pk3")),
        ("cd sub\ncd deeper\ngzdoom -file a.pk3", PathBuf::from("/scripts/sub/deeper/a.pk3")),
        ("if true; then gzdoom -file $HOME/a.pk3; fi", home.join("a.pk3")),
    ];
    for (script, file) in cases {
        let imported = parse_command(script, Path::new("/scripts")).unwrap();
        assert_eq!(imported.files, vec![file], "{}", script);
        assert_eq!(imported.pre_args.as_deref(), Some(""), "{}", script);
    }
    let imported = parse_command("cd /opt/doom && ./gzdoom -file a.pk3", Path::new("/scripts")).unwrap();
    assert_eq!(imported.executable.as_deref(), Some("/opt/doom/gzdoom"), "a relative engine path is resolved too");
    let imported = parse_command("cd /opt && tools/wrap.sh gzdoom", Path::new("/s")).unwrap();
    assert_eq!(imported.pre_args.as_deref(), Some("/opt/tools/wrap.sh"));
}

#[test]
fn test_flatpak_command_forms() {
    for cmd in [
        "/usr/bin/flatpak run org.zdoom.UZDoom -file /m/a.pk3",
        "flatpak --user run org.zdoom.UZDoom -file /m/a.pk3",
        "flatpak run --branch stable --arch=x86_64 --command uzdoom org.zdoom.UZDoom -file /m/a.pk3",
    ] {
        let imported = parse_command(cmd, Path::new("/")).unwrap();
        assert_eq!(imported.executable.as_deref(), Some("flatpak:org.zdoom.UZDoom"), "{}", cmd);
        assert_eq!(imported.pre_args.as_deref(), Some(""), "{}", cmd);
        assert_eq!(imported.files, paths(&["/m/a.pk3"]), "{}", cmd);
    }
}

#[cfg(unix)]
#[test]
fn test_quoted_script_path_with_spaces_is_read() {
    let d = temp_dir("quoted");
    let script = d.join("my play.sh");
    std::fs::write(&script, "gzdoom -file /m/a.pk3\n").unwrap();
    for input in [format!("'{}'", script.display()), script.display().to_string().replace(' ', "\\ ")] {
        let imported = parse_source(&input, Path::new("/")).unwrap();
        assert_eq!(imported.executable.as_deref(), Some("gzdoom"), "{}", input);
        assert_eq!(imported.files, paths(&["/m/a.pk3"]));
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[cfg(unix)]
#[test]
fn test_pasted_script_keeps_its_lines_apart() {
    let line = uzdoom_loader::import::script_to_line(
        "#!/bin/sh\n# play it\ncd ~/doom # comment\ngzdoom \\\n  -file mods/a.pk3\n",
    );
    let imported = parse_command(&line, Path::new("/")).unwrap();
    assert_eq!(imported.files, vec![uzdoom_loader::input::expand_path("~/doom/mods/a.pk3")], "{}", line);
    assert_eq!(imported.pre_args.as_deref(), Some(""));
}

#[test]
fn test_log_keeps_addons_next_to_a_native_engine_and_skips_engine_files() {
    let log = "adding /opt/gzdoom/gzdoom.pk3, 700 lumps\n\
        adding /opt/gzdoom/DOOM2.WAD, 2919 lumps\n\
        adding /opt/gzdoom/lights.pk3, 7 lumps\n\
        adding /home/u/.config/gzdoom/autoload/hud.pk3, 3 lumps\n\
        adding /opt/gzdoom/brutalv21.pk3, 900 lumps\n";
    let imported = parse_log(log).unwrap();
    assert_eq!(imported.iwad.as_deref().map(Path::new), Some(Path::new("/opt/gzdoom/DOOM2.WAD")));
    assert_eq!(imported.files, paths(&["/opt/gzdoom/brutalv21.pk3"]));

    // An IWAD the Flatpak brings itself is found by name.
    let log = "adding /app/share/games/uzdoom/uzdoom.pk3, 734 lumps\nadding /app/share/games/doom/freedoom2.wad, 3000 lumps\n";
    assert_eq!(parse_log(log).unwrap().iwad.as_deref(), Some("freedoom2.wad"));
}

#[test]
fn test_portal_paths_in_a_log() {
    use uzdoom_loader::engine::{parse_busctl_host_paths, portal_doc_id};
    assert_eq!(portal_doc_id(Path::new("/run/user/1000/doc/a1B2c3/lexicon.pk3")).as_deref(), Some("a1B2c3"));
    assert_eq!(portal_doc_id(Path::new("/run/user/1000/doc/by-app/org.zdoom.UZDoom/x9/a.pk3")).as_deref(), Some("x9"));
    assert_eq!(portal_doc_id(Path::new("/run/user/1000/doc/a1B2c3")), None);
    assert_eq!(portal_doc_id(Path::new("/home/u/doc/x/a.pk3")), None);

    let out = "a{say} 2 \"id1\" 7 47 109 47 97 46 112 0 \"id2\" 3 47 98 0\n";
    let host = parse_busctl_host_paths(out);
    assert_eq!(host["id1"], PathBuf::from("/m/a.p"));
    assert_eq!(host["id2"], PathBuf::from("/b"));

    // A portal path the portal can't map is matched by file name among the addons.
    let mut config = Config::default();
    config.addons.insert("/mods/lexicon.pk3".into(), AddonInfo { path: "/mods/lexicon.pk3".into(), enabled: false });
    config.addon_order.push("/mods/lexicon.pk3".into());
    let mut imported = parse_log(
        "adding /x/DOOM2.WAD, 2 lumps\nadding /run/user/1000/doc/zzzzNOTANID/lexicon.pk3, 9 lumps\n",
    )
    .unwrap();
    config.locate_imported_files(&mut imported);
    assert_eq!(imported.files, paths(&["/mods/lexicon.pk3"]));
}

#[test]
fn test_log_with_a_dehacked_patch() {
    let log = "adding /x/DOOM2.WAD, 2919 lumps\nadding /m/a.pk3, 1 lumps\nAdding dehacked patch /m/fix.deh\nPatch installed\n";
    assert_eq!(parse_log(log).unwrap().files, paths(&["/m/a.pk3", "/m/fix.deh"]));
}
