//! Launch history: recording, matching saves to launches, restoring a launch as an import.

use std::path::PathBuf;

use uzdoom_loader::config::Settings;
use uzdoom_loader::history::*;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-history-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn launch(started: u64, ended: Option<u64>) -> Launch {
    Launch { started, ended, executable: "uzdoom".into(), ..Default::default() }
}

#[test]
fn test_record_finish_and_cap() {
    let d = temp_dir("record");
    let file = d.join("state/launches.json");
    assert!(load(&file).is_empty(), "no file yet: empty history");
    record(&file, &launch(100, None)).unwrap();
    record(&file, &launch(200, None)).unwrap();
    finish(&file, 100, 150, "exited normally").unwrap();
    let launches = load(&file);
    assert_eq!(launches.len(), 2);
    assert_eq!((launches[0].ended, launches[0].exit.as_deref()), (Some(150), Some("exited normally")));
    assert_eq!(launches[1].ended, None);

    let many: Vec<Launch> = (0..HISTORY_MAX_LAUNCHES as u64 + 5).map(|i| launch(i, None)).collect();
    save(&file, &many).unwrap();
    let kept = load(&file);
    assert_eq!(kept.len(), HISTORY_MAX_LAUNCHES);
    assert_eq!(kept[0].started, 5, "the oldest are dropped");

    std::fs::write(&file, "not json").unwrap();
    assert!(load(&file).is_empty());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_saves_belong_to_the_launch_they_were_written_in() {
    let launches = [launch(1000, Some(2000)), launch(3000, None), launch(5000, Some(6000))];
    assert_eq!(launch_for_save(&launches, 999), None, "before any launch");
    assert_eq!(launch_for_save(&launches, 1500), Some(0));
    assert_eq!(launch_for_save(&launches, 2000 + SAVE_MATCH_GRACE_SECS), Some(0), "written while it shut down");
    assert_eq!(launch_for_save(&launches, 2500), None, "between launches");
    assert_eq!(launch_for_save(&launches, 4000), Some(1), "no recorded end: until the next launch");
    assert_eq!(launch_for_save(&launches, 5500), Some(2));
    assert_eq!(effective_end(&launches, 1), 5000);
}

#[test]
fn test_find_saves_and_savedir() {
    let d = temp_dir("saves");
    std::fs::create_dir_all(d.join("savegames/doom.id.doom2")).unwrap();
    std::fs::write(d.join("savegames/doom.id.doom2/save01.zds"), b"PK").unwrap();
    std::fs::write(d.join("savegames/doom.id.doom2/auto.ZDS"), b"PK").unwrap();
    std::fs::write(d.join("savegames/notes.txt"), b"").unwrap();
    let saves = find_saves(&[d.clone(), d.join("savegames")]);
    let mut names: Vec<String> = saves.iter().map(|s| s.path.file_name().unwrap().to_string_lossy().into()).collect();
    names.sort();
    assert_eq!(names, ["auto.ZDS", "save01.zds"], "each once, only savegames");

    let settings = Settings { post_args: "+map MAP01 -savedir \"/my saves\" -nomonsters".into(), ..Settings::default() };
    assert_eq!(savedir_arg(&settings), Some(uzdoom_loader::input::expand_path("/my saves")));
    assert_eq!(savedir_arg(&Settings::default()), None);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn test_launch_to_import_and_time_formats() {
    let mut l = launch(1_800_000_000, Some(1_800_003_600));
    l.executable = "flatpak:org.zdoom.UZDoom".into();
    l.settings = Settings { iwad: "/w/doom2.wad".into(), skill: Some(4), warp: "7".into(), ..Settings::default() };
    l.addons = vec!["/m/a.pk3".into(), "/m/b.wad".into()];
    let imported = to_imported(&l);
    assert!(imported.source.starts_with("launch on "));
    assert_eq!(imported.executable.as_deref(), Some("flatpak:org.zdoom.UZDoom"));
    assert_eq!((imported.iwad.as_deref(), imported.skill, imported.warp.as_deref()), (Some("/w/doom2.wad"), Some(Some(4)), Some("7")));
    assert_eq!(imported.files, [PathBuf::from("/m/a.pk3"), PathBuf::from("/m/b.wad")]);
    assert_eq!(imported.base_dir, None, "absolute paths: nothing to look up");

    let start = format_time(l.started);
    assert_eq!(start.len(), "2027-01-15 08:00".len(), "{}", start);
    assert_eq!(format_end(l.started, l.started + 60).len(), 5, "same day: time only");
    assert_eq!(format_end(l.started, l.started + 3 * 86400).len(), 16, "another day: the date too");
}

#[test]
fn test_setup_groups_and_changes() {
    let with = |started: u64, addons: &[&str]| Launch {
        addons: addons.iter().map(|a| a.to_string()).collect(),
        ..launch(started, Some(started + 50))
    };
    let mut skill = with(500, &["/a", "/b"]);
    skill.settings.skill = Some(4);
    let launches = [with(100, &["/a", "/b"]), with(200, &["/a", "/b"]), with(300, &["/b", "/a"]), with(400, &["/a", "/b"]), skill];
    assert_eq!(setup_groups(&launches), [vec![4], vec![3], vec![2], vec![1, 0]]);

    let now = ["/b".to_string(), "/c".to_string(), "/a".to_string()];
    let changes = launches[4].changes_to("uzdoom", &Settings::default(), &now);
    assert_eq!(changes.short(), "-1 addons, other order, other options");
    assert_eq!(changes.describe(), "Restoring it disables c; changes the load order; changes skill.");
    assert_eq!(launches[2].changes_to("uzdoom", &Settings::default(), &launches[2].addons).short(), "current setup");

    let ended = |exit: &str| Launch { exit: Some(exit.into()), ..launch(1, Some(2)) }.failed();
    assert!(ended("UZDoom exited with exit status: 255") && !ended("UZDoom exited cleanly") && !ended("UZDoom stopped"));
    assert!(!launch(1, None).failed());
    assert_eq!([format_duration(45), format_duration(1799), format_duration(7500)], ["45 s", "29 min", "2 h 5 min"]);
}
