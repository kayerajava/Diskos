//! These tests make small folders in the build folder and leave them there. They delete nothing.

use std::fs::{File, create_dir_all};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use diskos_core::*;

const MB: u64 = 1 << 20;

fn place(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    create_dir_all(&dir).unwrap();
    dir
}

/// A file that has a size, but takes up next to nothing.
fn file(path: PathBuf, size: u64) {
    create_dir_all(path.parent().unwrap()).unwrap();
    let file = File::create(&path).unwrap();
    // Windows leaves out the empty parts only when it is told to.
    #[cfg(windows)]
    assert!(std::process::Command::new("fsutil").args(["sparse", "setflag"]).arg(&path).status().unwrap().success());
    file.set_len(size).unwrap();
}

fn look(root: &Path) -> Report {
    let home = root.join("home").display().to_string();
    let catalog = Catalog::with(|name| match name {
        "USERPROFILE" => Some(home.clone()),
        "LOCALAPPDATA" => Some(format!("{home}\\AppData\\Local")),
        _ => None,
    });
    scan(root, &catalog, &Progress::default())
}

fn names(report: &Report) -> Vec<&str> {
    report.findings.iter().map(|f| f.known.name.as_str()).collect()
}

#[test]
fn only_what_is_proven_can_go() {
    let root = place("proven");
    file(root.join("app/Cargo.toml"), 1);
    file(root.join("app/target/a"), 60 * MB);
    file(root.join("practice/target/a"), 61 * MB); // No Cargo.toml, it could be anything.
    file(root.join("site/pnpm-lock.yaml"), 1);
    file(root.join("site/node_modules/a"), 52 * MB);
    file(root.join("site/apps/web/node_modules/a"), 8 * MB);
    file(root.join("loose/node_modules/a"), 55 * MB); // Nothing says which versions these are.
    let report = look(&root);
    assert_eq!(names(&report), ["app, build files", "node_modules of pnpm in 2 projects"]);
    assert_eq!(report.can_go(), 120 * MB);
    assert_eq!(report.findings[0].known.proof, "Cargo.toml is next to it.");
}

#[test]
fn new_temporary_files_stay() {
    let root = place("temporary");
    let temp = root.join("home/AppData/Local/Temp");
    file(temp.join("old/a"), 60 * MB);
    file(temp.join("new/a"), 70 * MB);
    // A file counts as new when it was made lately, even if its content is old.
    let before = SystemTime::now() - Duration::from_secs(30 * 86400);
    File::options().write(true).open(temp.join("new/a")).unwrap().set_modified(before).unwrap();
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        let times = std::fs::FileTimes::new().set_modified(before).set_created(before);
        File::options().write(true).open(temp.join("old/a")).unwrap().set_times(times).unwrap();
        let report = look(&root);
        assert_eq!(report.can_go(), 60 * MB);
        assert_eq!(report.findings[0].paths, [temp.join("old")]);
    }
}

#[test]
fn a_steam_game_is_the_users_decision() {
    let root = place("steam");
    let apps = root.join("Program Files (x86)/Steam/steamapps");
    file(apps.join("common/Rivals/a"), 90 * MB);
    file(apps.join("common/Leftover/a"), 90 * MB);
    std::fs::write(apps.join("appmanifest_7.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"7\"\n\t\"name\"\t\t\"The Rivals\"\n\t\"installdir\"\t\t\"Rivals\"\n}").unwrap();
    let report = look(&root);
    assert_eq!(names(&report), ["The Rivals"]);
    assert_eq!(report.can_go(), 0);
}

#[test]
fn a_scan_leaves_everything_as_it_was() {
    let root = place("untouched");
    file(root.join("app/Cargo.toml"), 1);
    file(root.join("app/target/a"), 51 * MB);
    let state = || {
        let data = std::fs::metadata(root.join("app/target/a")).unwrap();
        (data.len(), data.modified().unwrap(), std::fs::read_dir(root.join("app")).unwrap().count())
    };
    let before = state();
    look(&root);
    folder(&root, &Catalog::new());
    assert_eq!(state(), before);
}

#[test]
fn a_second_look_notices_what_changed() {
    let root = place("second");
    file(root.join("app/Cargo.toml"), 1);
    file(root.join("app/target/a"), 60 * MB);
    let catalog = Catalog::with(|_| None);
    let known = catalog.know(&root.join("app/target")).unwrap();
    assert!(still(&known, &root.join("app/target"), &catalog));
    assert!(!still(&known, &root.join("app"), &catalog));
    assert!(!still(&known, &root.join("gone/target"), &catalog));
}

#[test]
fn an_agent_gets_the_paths_and_the_limits() {
    let root = place("agent");
    file(root.join("app/Cargo.toml"), 1);
    file(root.join("app/target/a"), 60 * MB);
    let report = look(&root);
    let path = root.join("app").join("target").display().to_string();
    let words = text(&report.findings.iter().collect::<Vec<_>>());
    assert!(words.contains(&path) && words.contains("Ask"), "{words}");
    let value = json(&report);
    assert_eq!(value["findings"][0]["verdict"], "again");
    assert_eq!(value["findings"][0]["paths"][0], path);
}

#[test]
fn parts_of_programs_are_not_projects() {
    let root = place("programs");
    for dir in ["Program Files/Editor/plugins/js", "home/.editor/extensions/js", "home/AppData/Local/Tool"] {
        file(root.join(dir).join("package-lock.json"), 1);
        file(root.join(dir).join("node_modules/a"), 60 * MB);
    }
    assert_eq!(look(&root).can_go(), 0);
}

#[test]
fn files_that_somebody_put_there_stay() {
    let root = place("kept");
    // Git keeps something in this one. The index holds whole paths, so a small part of one is enough here.
    file(root.join("tracked/app/build.gradle"), 1);
    file(root.join("tracked/app/build/libs/a"), 60 * MB);
    create_dir_all(root.join("tracked/.git")).unwrap();
    std::fs::write(root.join("tracked/.git/index"), b"DIRC\0\0app/build/libs/a\0").unwrap();
    // The same, seen from a worktree, whose index is somewhere else.
    file(root.join("tree/app/build.gradle"), 1);
    file(root.join("tree/app/build/libs/a"), 60 * MB);
    std::fs::write(root.join("tree/.git"), "gitdir: ../tracked/.git\n").unwrap();
    // Gradle never makes a folder with this name.
    file(root.join("sounds/build.gradle"), 1);
    file(root.join("sounds/build/libs/a"), 60 * MB);
    file(root.join("sounds/build/sounds/boom.ogg"), 1);
    // Nothing of that kind in this one.
    file(root.join("plain/build.gradle"), 1);
    file(root.join("plain/build/libs/a"), 60 * MB);
    let report = look(&root);
    assert_eq!(report.findings.iter().filter(|f| f.can_go()).flat_map(|f| f.paths.clone()).collect::<Vec<_>>(), [root.join("plain").join("build")]);
}

#[test]
fn many_folders_take_few_words() {
    let root = place("many");
    for name in ["ant", "bee", "cat"] {
        file(root.join(name).join("build.gradle"), 1);
        file(root.join(name).join("build/libs/a"), 60 * MB);
    }
    let report = look(&root);
    let words = text(&report.findings.iter().collect::<Vec<_>>());
    assert!(words.contains(&format!("{}\\*\\build with * as: ant | bee | cat", root.display())), "{words}");
}
