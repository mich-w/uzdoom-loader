//! Engine detection and sandboxes: Flatpak app ids, Snap paths, file forwarding, access checks.

#![cfg(unix)]

use std::path::{Path, PathBuf};

use uzdoom_loader::config::Settings;
use uzdoom_loader::engine::{
    engine_label, flatpak_engine, listed, same_engine, Engine, flatpak_missing_grants, parse_flatpak_filesystems, sandbox_of, sandbox_of_path, snap_can_read,
    Launcher, Sandbox,
};
use uzdoom_loader::run::LaunchCommand;
use uzdoom_loader::utils::engine_name;

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("uzdoom-loader-engine-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn test_flatpak_app_ids_name_engines() {
    assert_eq!(flatpak_engine("org.zdoom.UZDoom"), Some("uzdoom"));
    assert_eq!(flatpak_engine("org.zdoom.GZDoom"), Some("gzdoom"));
    assert_eq!(flatpak_engine("io.github.someone.VKDoom"), Some("vkdoom"));
    assert_eq!(flatpak_engine("uzdoom"), None, "not an app id");
    assert_eq!(flatpak_engine("org.example.Editor"), None);
    assert_eq!(engine_name("flatpak:org.zdoom.UZDoom"), "UZDoom");
    assert_eq!(engine_name("org.zdoom.GZDoom"), "GZDoom");
    for same in ["org.zdoom.UZDoom", " flatpak:org.zdoom.UZDoom", "/var/lib/flatpak/exports/bin/org.zdoom.UZDoom"] {
        assert!(same_engine("flatpak:org.zdoom.UZDoom", same), "{}", same);
    }
    assert!(!same_engine("flatpak:org.zdoom.UZDoom", "uzdoom") && !same_engine("uzdoom", "/usr/bin/uzdoom"));
    assert!(same_engine("uzdoom", "uzdoom "));

    let engine = |exec: &str| Engine { exec: exec.into(), sandbox: Sandbox::None, path: None };
    let engines = [engine("uzdoom"), engine("gzdoom"), engine("flatpak:org.zdoom.UZDoom")];
    assert_eq!(listed(&engines, "org.zdoom.UZDoom"), Some(2), "the bare app id is the listed Flatpak");
    assert_eq!(listed(&engines, "/opt/uzdoom"), None);
    assert_eq!(sandbox_of("flatpak:org.zdoom.UZDoom"), Sandbox::Flatpak("org.zdoom.UZDoom".into()));
}

#[test]
fn test_sandbox_of_path_by_directory() {
    let exports = vec![PathBuf::from("/home/u/.local/share/flatpak/exports/bin")];
    let flatpak = Path::new("/home/u/.local/share/flatpak/exports/bin/org.zdoom.UZDoom");
    assert_eq!(sandbox_of_path(flatpak, &exports), Sandbox::Flatpak("org.zdoom.UZDoom".into()));
    assert_eq!(sandbox_of_path(Path::new("/snap/bin/gzdoom"), &exports), Sandbox::Snap("gzdoom".into()));
    assert_eq!(sandbox_of_path(Path::new("/snap/bin/gzdoom.tool"), &exports), Sandbox::Snap("gzdoom".into()));
    assert_eq!(
        sandbox_of_path(Path::new("/var/lib/snapd/snap/bin/gzdoom"), &exports),
        Sandbox::Snap("gzdoom".into())
    );
    assert_eq!(sandbox_of_path(Path::new("/usr/bin/gzdoom"), &exports), Sandbox::None);
}

#[test]
fn test_flatpak_launch_forwards_files_with_symlinks_resolved() {
    let d = temp_dir("forward");
    let real = d.join("real.pk3");
    std::fs::write(&real, b"PWAD").unwrap();
    let link = d.join("link.pk3");
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let iwad = d.join("doom2.wad");
    std::fs::write(&iwad, b"IWAD").unwrap();
    let settings = Settings {
        iwad: iwad.to_string_lossy().into(),
        skill: Some(3),
        pre_args: "DXVK_HUD=1 gamemoderun".into(),
        post_args: "+vid_fps 1".into(),
        ..Settings::default()
    };
    let addons = vec![("a".to_string(), link.clone()), ("b".to_string(), PathBuf::from("/missing/b.wad"))];
    let launcher = Launcher::Flatpak { app_id: "org.zdoom.UZDoom".into(), forward_files: true };
    let cmd = LaunchCommand::with_launcher(&settings, &launcher, &addons).unwrap();

    let real = real.canonicalize().unwrap().to_string_lossy().to_string();
    let iwad = iwad.canonicalize().unwrap().to_string_lossy().to_string();
    assert_eq!(cmd.env, vec![("DXVK_HUD".to_string(), "1".to_string())]);
    assert_eq!(cmd.program, "gamemoderun", "wrappers still go first");
    let expected = [
        "flatpak", "run", "--file-forwarding", "org.zdoom.UZDoom", "-iwad", "@@", &iwad, "@@", "-skill", "3", "-file",
        "@@", &real, "/missing/b.wad", "@@", "+vid_fps", "1",
    ];
    assert_eq!(cmd.args, expected);
}

#[test]
fn test_flatpak_forwards_only_an_existing_iwad() {
    let launcher = Launcher::Flatpak { app_id: "org.zdoom.UZDoom".into(), forward_files: true };
    for iwad in ["doom2.wad", "/unmounted/drive/doom2.wad"] {
        let settings = Settings { iwad: iwad.into(), ..Settings::default() };
        let cmd = LaunchCommand::with_launcher(&settings, &launcher, &[]).unwrap();
        assert_eq!(cmd.args, ["run", "--file-forwarding", "org.zdoom.UZDoom", "-iwad", iwad], "{}", iwad);
        assert!(uzdoom_loader::ui::launch_files(&settings, &[]).is_empty(), "nothing to check access for");
    }
}

#[test]
fn test_flatpak_launch_without_portal_passes_plain_paths() {
    let addons = vec![("a".to_string(), PathBuf::from("/mods/a.pk3"))];
    let launcher = Launcher::Flatpak { app_id: "org.zdoom.GZDoom".into(), forward_files: false };
    let cmd = LaunchCommand::with_launcher(&Settings::default(), &launcher, &addons).unwrap();
    assert_eq!(cmd.program, "flatpak");
    assert_eq!(cmd.args, ["run", "org.zdoom.GZDoom", "-file", "/mods/a.pk3"]);
    assert_eq!(cmd.display(), "flatpak run org.zdoom.GZDoom -file /mods/a.pk3");
}

#[test]
fn test_parse_flatpak_filesystems() {
    let home = Path::new("/home/u");
    let info = "[Context]\nshared=ipc;network;\n\
        filesystems=xdg-run/pipewire-0;~/games/doom:ro;/run/media/u/MEDIA/GAMES & MODS/DOOM Pack:ro;!~/secret;xdg-download;home;\n";
    let granted = parse_flatpak_filesystems(info, home);
    assert_eq!(
        granted,
        [
            PathBuf::from("/home/u/games/doom"),
            PathBuf::from("/run/media/u/MEDIA/GAMES & MODS/DOOM Pack"),
            PathBuf::from("/home/u"),
        ]
    );
    assert_eq!(parse_flatpak_filesystems("filesystems=host;", home), [PathBuf::from("/")]);
    assert!(parse_flatpak_filesystems("[Context]\nshared=ipc;\n", home).is_empty());
}

#[test]
fn test_flatpak_missing_grants_lists_outermost_folders() {
    let home = Path::new("/home/u");
    let granted = [PathBuf::from("/home/u/games/doom")];
    let files: Vec<PathBuf> = [
        "/home/u/games/doom/a.pk3",                       // granted
        "/home/u/.var/app/org.zdoom.UZDoom/data/b.wad",   // the app's own folder
        "/data/mods/c.pk3",
        "/data/mods/sub/d.pk3",                           // inside /data/mods
        "/other/e.wad",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    let missing = flatpak_missing_grants(&granted, home, "org.zdoom.UZDoom", &files);
    assert_eq!(missing, [PathBuf::from("/data/mods"), PathBuf::from("/other")]);
}

#[test]
fn test_snap_can_read() {
    let home = Path::new("/home/u");
    let can = |p: &str, media: bool| snap_can_read(Path::new(p), home, "gzdoom", media);
    assert!(can("/home/u/games/doom/a.pk3", false));
    assert!(can("/home/u/games/.hidden/a.pk3", false), "only top-level hidden folders are blocked");
    assert!(!can("/home/u/.local/share/games/doom/a.pk3", false));
    assert!(can("/home/u/snap/gzdoom/common/a.pk3", false), "its own snap folder");
    assert!(!can("/home/u/snap/other/common/a.pk3", false));
    assert!(!can("/run/media/u/DISK/a.pk3", false));
    assert!(can("/run/media/u/DISK/a.pk3", true), "with removable-media connected");
    assert!(!can("/opt/doom/a.pk3", true));
}

#[test]
fn test_engine_descriptions() {
    let flatpak = Engine {
        exec: "flatpak:org.zdoom.UZDoom".into(),
        sandbox: Sandbox::Flatpak("org.zdoom.UZDoom".into()),
        path: Some(PathBuf::from("/var/lib/flatpak/exports/bin/org.zdoom.UZDoom")),
    };
    assert_eq!(flatpak.describe(), "UZDoom (Flatpak) - org.zdoom.UZDoom");
    assert_eq!(engine_label("flatpak:org.zdoom.UZDoom"), "UZDoom (Flatpak)");
    let snap = Engine {
        exec: "/snap/bin/gzdoom".into(),
        sandbox: Sandbox::Snap("gzdoom".into()),
        path: Some(PathBuf::from("/snap/bin/gzdoom")),
    };
    assert_eq!(snap.describe(), "GZDoom (Snap) - /snap/bin/gzdoom");
    let missing = Engine { exec: "uzdoom".into(), sandbox: Sandbox::None, path: None };
    assert_eq!(missing.describe(), "uzdoom - not found");
}

#[test]
fn test_flatpak_gets_the_folder_of_the_save() {
    let launcher = Launcher::Flatpak { app_id: "org.zdoom.UZDoom".into(), forward_files: true };
    let args = |save: &Path| LaunchCommand::build(&Settings::default(), &launcher, &[], Some(save)).unwrap().args;
    assert_eq!(
        args(Path::new("/old: saves/save01.zds")),
        [
            "run",
            "--file-forwarding",
            "--filesystem=/old\\: saves",
            "org.zdoom.UZDoom",
            "-savedir",
            "/old: saves",
            "-loadgame",
            "save01.zds"
        ]
    );
    let own = uzdoom_loader::engine::flatpak_data_dir("org.zdoom.UZDoom").join("data/games/uzdoom/savegames");
    let own_args = args(&own.join("save01.zds"));
    assert!(!own_args.iter().any(|a| a.starts_with("--filesystem")), "its own folder needs nothing: {:?}", own_args);
}
