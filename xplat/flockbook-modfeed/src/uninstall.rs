//! `flockbook-modfeed uninstall`: takes out what `install` put in a herdr-app home, and Flockbook's own
//! folder. Plain text for a person, and an exit code (0 done, 1 stopped, 2 bad arguments); not JSON Lines.
//! A layout, mod or theme file you changed since the install stays, and so does a key you set yourself.
#![allow(clippy::print_stdout, reason = "a command for a person: its answer is text on stdout")]

use crate::install::{put, resolve_home, sha_file, stop, KEYS};
use indexmap::IndexMap;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const HELP: &str = "\
Removes Flockbook from a herdr-app home.
Usage: flockbook-modfeed uninstall [--home <herdr-app home>] [--dry-run]
 - The home is --home, else $HERDR_APP_HOME, else ~/.config/herdr-app.
 - It removes the layout, mod and theme files the install wrote (listed in flockbook/install.json).
   A file you changed since then stays, and it says which.
 - In keys.json it removes the Flockbook keys of the \"layout:flockbook\" section; a key you set stays.
 - It turns off the phone page if Flockbook settings turned it on with this home's helper, then removes
   the flockbook/ folder (helper, settings, pasted images, state). The phone page's ~/.flockbook/serve/
   goes too when the phone page is this home's (or, with none set up, when this is the default home). Files that
   install --backup moved aside are kept: flockbook/backup/ becomes <home>/flockbook-backup/.
 - A helper Flockbook put on another machine stays there: remove it first from the tab menu
   (Remove helper from ...), or delete ~/.local/share/flockbook/helper on that machine.
 - --dry-run prints the plan and writes nothing.
";

type Keys = IndexMap<String, IndexMap<String, Value>>;

/// The same folder, also through a symlink or a trailing slash.
fn same_dir(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    real(a) == real(b)
}

/// Only the install's own paths, never one that leaves the home.
fn own_path(rel: &str) -> bool {
    !rel.split('/').any(|c| c == ".." || c.is_empty())
        && (rel == "layouts/flockbook.json" || rel.starts_with("mods/flockbook/") || (rel.starts_with("themes/flockbook") && rel.matches('/').count() == 1))
}

pub fn run(args: &[String]) -> i32 {
    let mut home: Option<String> = None;
    let mut dry = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--home" => match args.get(i + 1) {
                Some(v) => {
                    home = Some(v.clone());
                    i += 2;
                }
                None => {
                    eprintln!("--home needs a folder");
                    return 2;
                }
            },
            "--dry-run" => {
                dry = true;
                i += 1;
            }
            "-h" | "--help" => {
                print!("{HELP}");
                return 0;
            }
            a => {
                eprintln!("unknown argument: {a} (see --help)");
                return 2;
            }
        }
    }
    let home = match resolve_home(home) {
        Ok(h) => h,
        Err(e) => return stop(&[e.replace("Nothing was written.", "Nothing was removed.")]),
    };
    let own = home.join("flockbook");
    let marker = own.join("install.json");
    let listed: Vec<(String, String)> = match fs::read(&marker) {
        Ok(b) => match serde_json::from_slice::<Value>(&b).ok().and_then(|v| v.get("files").and_then(|f| f.as_object()).cloned()) {
            Some(m) => m.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect(),
            None => return stop(&[format!("STOP: {} is not what the install writes. Nothing was removed.", marker.display())]),
        },
        Err(_) if own.exists() => Vec::new(),
        Err(_) => {
            println!("Flockbook is not installed in {} (no flockbook/ folder there). Nothing to remove.", home.display());
            return 0;
        }
    };
    let mut remove = Vec::new();
    let mut changed = Vec::new();
    for (rel, h) in &listed {
        let p = home.join(rel);
        if !own_path(rel) || !p.is_file() {
            continue;
        }
        if sha_file(&p).as_deref() == Some(h.as_str()) {
            remove.push(rel.clone());
        } else {
            changed.push(rel.clone());
        }
    }

    // Keys: ours, only where the person did not set another command.
    let ours: Keys = serde_json::from_slice(KEYS).expect("herdr-app/keys.json");
    let keys_path = home.join("keys.json");
    let mut keys: Option<Keys> = fs::read(&keys_path).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let mut dropped = 0;
    if let Some(k) = keys.as_mut() {
        for (section, binds) in &ours {
            if let Some(have) = k.get_mut(section) {
                for (key, cmd) in binds {
                    if have.get(key) == Some(cmd) {
                        have.shift_remove(key);
                        dropped += 1;
                    }
                }
                if have.is_empty() {
                    k.shift_remove(section);
                }
            }
        }
    }

    // The phone page is one per user (~/.flockbook/serve/, one service file), not one per herdr-app home.
    // It is this home's only when Flockbook settings' service runs this home's helper, or, with no service
    // file at all, when this is the default home. Another home's (a test home's) uninstall leaves it alone.
    let env = crate::phone::Env::from_process();
    let service = env.file();
    let service_text = fs::read_to_string(&service).ok();
    // The helper's whole absolute path (a relative --home is made absolute), as written and with links resolved.
    let helper = own.join("bin").join("flockbook-modfeed");
    let helper_abs = if helper.is_absolute() { helper.clone() } else { std::env::current_dir().map(|d| d.join(&helper)).unwrap_or_else(|_| helper.clone()) };
    let helper_real = helper_abs.canonicalize().unwrap_or_else(|_| helper_abs.clone());
    let phone_on = service_text.as_deref().is_some_and(|t| {
        t.contains(crate::phone::MARKER) && [&helper_abs, &helper_real].iter().any(|p| p.is_absolute() && crate::serve::runs_program(t, &p.to_string_lossy()))
    });
    let default_home = resolve_home(None).ok().is_some_and(|d| same_dir(&d, &home));
    let phone_ours = phone_on || (service_text.is_none() && default_home);
    let serve_dir = env.user_home.join(".flockbook").join("serve");
    let log = env.user_home.join("Library/Logs/flockbook-modfeed-serve.log");
    let state = home.join("layouts").join(".state").join("flockbook.json");
    let phone_files: Vec<PathBuf> = [serve_dir, log].into_iter().filter(|p| p.exists()).collect();
    let kept_phone: Vec<PathBuf> = if phone_ours { Vec::new() } else { phone_files.clone() };
    let extra: Vec<PathBuf> = std::iter::once(state).filter(|p| p.exists()).chain(if phone_ours { phone_files } else { Vec::new() }).collect();

    println!("{}{}", if dry { "Dry run: would remove from " } else { "Removing from " }, home.display());
    for rel in remove.iter().filter(|r| !r.starts_with("mods/")) {
        println!("  {rel}");
    }
    let mods = remove.iter().filter(|r| r.starts_with("mods/")).count();
    if mods > 0 {
        println!("  mods/flockbook/... ({mods} files)");
    }
    for rel in &changed {
        println!("  {rel}: kept, you changed it since the install");
    }
    if dropped > 0 {
        println!("  keys.json: {dropped} Flockbook keys");
    }
    if phone_on {
        println!("  the phone page: turned off ({})", service.display());
    }
    println!("  flockbook/ (helper, settings, pasted images, state)");
    // install --backup's files stay, beside the home's other folders.
    let kept_backup = {
        let mut d = home.join("flockbook-backup");
        let mut n = 1;
        while d.exists() {
            d = home.join(format!("flockbook-backup-{n}"));
            n += 1;
        }
        d
    };
    if own.join("backup").is_dir() {
        println!("  flockbook/backup/: your files that install --backup moved aside stay, in {}", kept_backup.display());
    }
    for p in &extra {
        println!("  {}", p.display());
    }
    for p in &kept_phone {
        println!("  {}: kept, the phone page is not this home's", p.display());
    }
    if dry {
        println!("Dry run: nothing was removed.");
        return 0;
    }

    // The phone page runs this helper as a service: off first, or it keeps running a program that is gone.
    if phone_on {
        if let Err((_, e)) = crate::phone::off(&env) {
            return stop(&[format!("STOP: the phone page could not be turned off: {e}"), "Turn it off in Flockbook settings, then run this again. Nothing was removed.".into()]);
        }
    }
    let done = (|| -> std::io::Result<()> {
        for rel in &remove {
            fs::remove_file(home.join(rel))?;
        }
        // The mod folder: herdr-app's own files in it (jsconfig.json, *.d.ts) go too, then every empty folder.
        let mod_dir = home.join("mods").join("flockbook");
        if !changed.iter().any(|r| r.starts_with("mods/")) {
            if let Ok(rd) = fs::read_dir(&mod_dir) {
                for e in rd.flatten() {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if e.path().is_file() && (n == "jsconfig.json" || n.ends_with(".d.ts") || n == ".DS_Store") {
                        fs::remove_file(e.path())?;
                    }
                }
            }
        }
        prune(&mod_dir);
        // No keys left (the install made the file): the file goes, so herdr-app is back to no keys.json at all.
        match (&keys, dropped > 0) {
            (Some(k), true) if k.is_empty() && !fs::symlink_metadata(&keys_path).is_ok_and(|m| m.file_type().is_symlink()) => fs::remove_file(&keys_path)?,
            (Some(k), true) => put(&keys_path, (serde_json::to_string_pretty(k).unwrap_or_default() + "\n").as_bytes(), false)?,
            _ => {}
        }
        // Files `install --backup` moved aside are the person's: they move out of flockbook/ before it goes.
        if own.join("backup").is_dir() {
            fs::rename(own.join("backup"), &kept_backup)?;
        }
        if own.exists() {
            #[cfg(windows)]
            move_programs_out(&own.join("bin"), &std::env::temp_dir(), &home)?;
            fs::remove_dir_all(&own)?;
        }
        for p in &extra {
            if p.is_dir() {
                fs::remove_dir_all(p)?;
            } else {
                fs::remove_file(p)?;
            }
        }
        Ok(())
    })();
    if let Err(e) = done {
        return stop(&[format!("STOP: removing from {} failed part way: {e}. Run this again to finish.", home.display())]);
    }
    println!("Removed. If the Herdr app still shows Flockbook, press ctrl-shift-l to switch to your own layout.");
    if !changed.is_empty() {
        println!("The files you changed are still there; delete them by hand if you do not want them.");
    }
    if kept_backup.is_dir() {
        println!("Your files from install --backup are in {}.", kept_backup.display());
    }
    println!("A helper Flockbook put on another machine stays there: delete ~/.local/share/flockbook/helper on that machine.");
    0
}

/// Windows does not delete a program that runs, and this helper is most often the one in `bin`. It lets it be moved,
/// so the programs there go to the temp folder; when that is on another drive (a move there is a copy, then a delete,
/// which fails too), to `home`.
#[cfg(windows)]
fn move_programs_out(bin: &Path, temp: &Path, home: &Path) -> std::io::Result<()> {
    let Ok(rd) = fs::read_dir(bin) else { return Ok(()) };
    for (n, e) in rd.flatten().enumerate() {
        if fs::remove_file(e.path()).is_err() {
            let name = format!("flockbook-modfeed-removed-{}-{n}.exe", std::process::id());
            if fs::rename(e.path(), temp.join(&name)).is_err() {
                fs::rename(e.path(), home.join(&name))?;
                println!("  {name} stays in {}: it is running. Delete it later.", home.display());
            }
        }
    }
    Ok(())
}

/// Removes `dir` and the folders under it that are empty, deepest first; a folder with a file in it stays.
fn prune(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                prune(&e.path());
            }
        }
    }
    let _ = fs::remove_dir(dir);
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn a_running_helper_goes_to_the_home_when_the_temp_folder_cannot_take_it() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let exe = bin.join("flockbook-modfeed.exe");
        fs::copy(Path::new(&std::env::var("SystemRoot").unwrap()).join("System32").join("PING.EXE"), &exe).unwrap();
        let mut running = std::process::Command::new(&exe).args(["-n", "60", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        // A folder that is not there refuses the move, as one on another drive does.
        let moved = move_programs_out(&bin, &dir.path().join("no such folder"), dir.path());
        running.kill().unwrap();
        running.wait().unwrap();
        moved.unwrap();
        assert_eq!(fs::read_dir(&bin).unwrap().count(), 0, "bin is empty, so it can be removed");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2, "the helper is beside it");
    }
}
