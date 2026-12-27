use super::{
    check_dir, create_dir, ext_is, metadata, native_kind, runner, safe_name, vise_config, vise_root,
};
use crate::{Config, Launcher, Reply, State, change_mod};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};

const MAX: u64 = 192 * 1024 * 1024;
struct Plan {
    repo: String,
    tag: String,
    core: PathBuf,
    files: Vec<(PathBuf, Vec<u8>)>,
    id: String,
}
static PENDING: Mutex<Option<Plan>> = Mutex::new(None);

fn allowed_path(path: &str) -> bool {
    path.len() <= 230
        && path.split('/').all(|s| {
            safe_name(s)
                && s.trim() == s
                && !s.starts_with('.')
                && !s
                    .chars()
                    .any(|c| matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        })
}
fn check_free(path: &Path) -> Result<()> {
    check_dir(path.parent().context("Missing mod directory")?)?;
    ensure!(
        metadata(path)?.is_none(),
        "Already installed or conflicting file: {}. Nothing will be overwritten.",
        path.display()
    );
    if path.extension().is_some_and(|e| {
        ["dll", "asi", "luau"]
            .iter()
            .any(|x| e.eq_ignore_ascii_case(x))
    }) {
        for suffix in ["off", "disabled"] {
            let mut name = path.as_os_str().to_owned();
            name.push(format!(".{suffix}"));
            ensure!(
                metadata(Path::new(&name))?.is_none(),
                "A disabled version already exists: {}",
                path.display()
            );
        }
    }
    Ok(())
}

fn unpack(name: &str, bytes: Vec<u8>, kerosene: bool) -> Result<Vec<(String, Vec<u8>)>> {
    if !ext_is(name, "zip") {
        ensure!(
            native_kind(name).is_some() || ext_is(name, "luau"),
            "Use a ZIP, DLL, ASI or Luau package."
        );
        return Ok(vec![(name.to_string(), bytes)]);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(zip.len() <= 512, "Too many files in this archive.");
    let mut files = vec![];
    let mut remaining = MAX;
    for i in 0..zip.len() {
        let file = zip.by_index(i)?;
        let path = file.name().replace('\\', "/");
        ensure!(
            allowed_path(path.strip_suffix('/').unwrap_or(&path))
                && file.enclosed_name().is_some()
                && matches!(
                    file.unix_mode().unwrap_or_default() & 0o170000,
                    0 | 0o100000 | 0o040000
                ),
            "Unsafe archive entry."
        );
        if file.is_dir() {
            continue;
        }
        if kerosene && !path.starts_with("mods/") {
            continue;
        }
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if matches!(ext.as_str(), "md" | "bat" | "cmd" | "sh" | "ps1" | "pdb")
            || (!path.contains('/') && ext == "txt")
        {
            continue;
        }
        ensure!(
            matches!(
                ext.as_str(),
                "asi"
                    | "dll"
                    | "luau"
                    | "txt"
                    | "ini"
                    | "cfg"
                    | "toml"
                    | "json"
                    | "png"
                    | "dds"
                    | "wav"
                    | "jpg"
                    | "ttf"
            ),
            "Unsupported file {path}. Follow the author's manual instructions."
        );
        ensure!(file.size() <= remaining, "Archive too large");
        let mut data = Vec::new();
        file.take(remaining + 1).read_to_end(&mut data)?;
        remaining = remaining
            .checked_sub(data.len() as u64)
            .context("Archive too large")?;
        files.push((path, data));
    }
    // Some releases wrap all files inside a versioned directory.
    if let Some(prefix) = files
        .first()
        .and_then(|f| f.0.split_once('/'))
        .map(|(p, _)| format!("{p}/"))
    {
        if !matches!(
            prefix.to_ascii_lowercase().as_str(),
            "mods/" | "plugins/" | "scripts/" | "bin/" | "larp/"
        ) && files.iter().all(|(p, _)| p.starts_with(&prefix))
        {
            for (path, _) in &mut files {
                path.drain(..prefix.len());
            }
        }
    }
    Ok(files)
}

fn layout(
    config: &Config,
    repo: &str,
    name: &str,
    bytes: Vec<u8>,
) -> Result<(Vec<(PathBuf, Vec<u8>)>, bool)> {
    let root = runner(config)?;
    ensure!(
        config
            .paths
            .larp_exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("vodka-reborn.exe")),
        "Select vodka-reborn.exe in Settings → Launcher → Folders before installing."
    );
    let kerosene = repo.eq_ignore_ascii_case("ACDevkit/Kerosene");
    if kerosene {
        ensure!(
            name.ends_with("-larp.zip"),
            "Choose the LARP package for Vodka Reborn."
        )
    }
    let input = unpack(name, bytes, kerosene)?;
    let mut files = vec![];
    let mut seen = HashSet::new();
    let mut code = false;
    let mods = root.join("mods");
    let vise = vise_root(config)?.is_some();
    let mut native = false;
    for (path, data) in input {
        let path = path
            .strip_prefix("larp/")
            .or_else(|| path.strip_prefix("bin/"))
            .unwrap_or(&path);
        ensure!(allowed_path(path), "Invalid mod path");
        let (area, rel) = match path.split_once('/') {
            Some((a, r))
                if matches!(
                    a.to_ascii_lowercase().as_str(),
                    "mods" | "plugins" | "scripts"
                ) =>
            {
                (a.to_ascii_lowercase(), r)
            }
            _ if ext_is(path, "luau") => ("scripts".into(), path),
            _ if ext_is(path, "asi") && vise && !mods.join("ViceHook.dll").exists() => {
                ("plugins".into(), path)
            }
            _ => ("mods".into(), path),
        };
        let dest = match area.as_str() {
            "mods" => mods.clone(),
            _ => {
                ensure!(vise, "This package requires VISE. Install VISE first.");
                let v = vise_config(root)?;
                if area == "scripts" {
                    ensure!(
                        v.plugins.join("vise-luau.asi").is_file(),
                        "This mod requires the VISE Luau plugin."
                    );
                    v.scripts
                } else {
                    v.plugins
                }
            }
        };
        if native_kind(rel).is_some() || ext_is(rel, "luau") {
            ensure!(
                !rel.contains('/')
                    && ((ext_is(rel, "luau") && area == "scripts")
                        || (ext_is(rel, "asi") && area != "scripts")
                        || (ext_is(rel, "dll") && area == "mods")),
                "Unsupported plugin layout: {path}"
            );
            ensure!(
                !matches!(
                    rel.to_ascii_lowercase().as_str(),
                    "xinput1_4.dll"
                        | "xinput1_3.dll"
                        | "winmm.dll"
                        | "dxgi.dll"
                        | "dinput8.dll"
                        | "version.dll"
                        | "d3d12.dll"
                        | "vise_core.dll"
                        | "dsound.dll"
                        | "winhttp.dll"
                        | "hid.dll"
                        | "sdl3.dll"
                ),
                "Loader replacement requires a manual installation."
            );
            if native_kind(rel).is_some() {
                ensure!(data.starts_with(b"MZ"), "Not a Windows plugin: {path}");
            } else {
                std::str::from_utf8(&data).context("Invalid Luau script")?;
            }
            code = true;
            native |= area == "mods";
        }
        let target = dest.join(rel);
        ensure!(
            seen.insert(target.to_string_lossy().to_lowercase()),
            "Duplicate file in package"
        );

        files.push((target, data));
    }
    ensure!(code, "No supported plugins in this archive.");
    if kerosene {
        for file in ["Kerosene.asi", "ViceHook.dll"] {
            ensure!(
                files.iter().any(|(p, _)| p == &mods.join(file)),
                "Missing {file} in Kerosene package."
            );
        }
    }
    Ok((files, native))
}
#[path = "removal.rs"]
pub(crate) mod removal;

pub(super) fn preview(config: &Config, repo: &str, tag: &str, name: &str, bytes: Vec<u8>) -> Result<Value> {
    let (files, native) = layout(config, repo, name, bytes)?;
    for (path, _) in &files {
        check_free(path)?;
    }
    let id = tempfile::NamedTempFile::new()?
        .path()
        .to_string_lossy()
        .into_owned();
    let paths: Vec<_> = files.iter().map(|(p, _)| p).collect();
    let result = json!({"paths":paths,"id":id,"native":native});
    *PENDING.lock().unwrap() = Some(Plan {
        repo: repo.to_owned(),
        tag: tag.to_owned(),
        core: config.paths.larp_exe.clone(),
        files,
        id,
    });
    Ok(result)
}

#[tauri::command]
pub(crate) fn discard_mod(id: String) {
    let mut pending = PENDING.lock().unwrap();
    if pending.as_ref().is_some_and(|p| p.id == id) {
        pending.take();
    }
}
#[tauri::command]
pub(crate) async fn install_mod(
    state: State<'_, Launcher>,
    config: Config,
    id: String,
) -> Reply<usize> {
    change_mod(&state, || {
        let plan = PENDING
            .lock()
            .unwrap()
            .take()
            .context("Review the files again.")?;
        ensure!(
            plan.id == id && config.paths.larp_exe == plan.core,
            "The selected core changed. Review again."
        );
        runner(&config)?;
        let mut staged = vec![];
        for (path, data) in &plan.files {
            check_free(path)?;
            let parent = path.parent().unwrap();
            create_dir(parent)?;
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            temp.write_all(data)?;
            staged.push((temp, path));
        }
        let mut written = vec![];
        for (tmp, path) in staged {
            if let Err(e) = check_free(path).and_then(|_| Ok(tmp.persist_noclobber(path)?)) {
                for old in written.iter().rev() {
                    let _ = std::fs::remove_file(old);
                }
                bail!("Install failed at {}: {e}", path.display());
            }
            written.push(path);
        }
        if let Err(error) = removal::record(&state, &config, &plan.files).and_then(|_| {
            crate::mods::updates::remember_install(&state.base, &config, &written, &plan.repo, &plan.tag)
        }) {
            for path in written.iter().rev() {
                let _ = std::fs::remove_file(path);
            }
            return Err(error);
        }
        Ok(written.len())
    })
}
