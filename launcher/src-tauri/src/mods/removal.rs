use super::*;
use sha2::{Digest, Sha256};
use std::fs;

fn checksum(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn receipts(state: &Launcher, config: &Config) -> Result<PathBuf> {
    let key = checksum(runner(config)?.to_string_lossy().to_lowercase().as_bytes());
    Ok(state.base.join("mod-receipts").join(key))
}

pub(super) fn record(
    state: &Launcher,
    config: &Config,
    files: &[(PathBuf, Vec<u8>)],
) -> Result<()> {
    let dir = receipts(state, config)?;
    create_dir(&dir)?;
    let mut receipt = tempfile::Builder::new().suffix(".json").tempfile_in(dir)?;
    let entries: Vec<_> = files
        .iter()
        .map(|(path, data)| (path, checksum(data)))
        .collect();
    serde_json::to_writer(&mut receipt, &entries)?;
    receipt.flush()?;
    let _ = receipt.keep()?;
    Ok(())
}

fn variants(path: &Path) -> Vec<PathBuf> {
    let mut paths = vec![path.to_owned()];
    if native_kind(path.to_str().unwrap_or_default()).is_some()
        || ext_is(&path.to_string_lossy(), "luau")
    {
        for suffix in [".off", ".disabled"] {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            paths.push(name.into());
        }
        paths.push(
            path.parent()
                .unwrap()
                .join(".disabled")
                .join(path.file_name().unwrap()),
        );
    }
    paths
}

fn matches_file(path: &Path, hash: &str) -> Result<bool> {
    ensure!(
        path.is_absolute() && path.file_name().is_some(),
        "Invalid mod path"
    );
    if !check_dir(path.parent().context("Missing parent")?)? {
        return Ok(false);
    }
    let Some(m) = metadata(path)? else {
        return Ok(false);
    };
    if !m.is_file() || m.len() > MAX {
        return Ok(false);
    }
    Ok(checksum(&fs::read(path)?) == hash)
}

type Inventory = Vec<(PathBuf, String)>;
fn removal(
    state: &Launcher,
    config: &Config,
    path: &Path,
    archive: Option<PathBuf>,
) -> Result<Value> {
    let list = crate::mods::list(config);
    let native = list.mods.iter().any(|m| m.path == path && !m.conflict);
    let vise = list.vise.as_ref().is_some_and(|v| {
        v.plugins
            .iter()
            .chain(&v.scripts)
            .any(|m| m.path == path && !m.conflict)
    });
    ensure!(native || vise, "Refresh the mod list and try again.");
    let root = runner(config)?;
    let mut roots = vec![root.join("mods")];
    if let Some(v) = list.vise {
        roots.extend([v.plugins_dir, v.scripts_dir]);
    }
    let mut selected = None;
    let dir = receipts(state, config)?;
    if let Some(zip) = archive {
        ensure!(
            ext_is(&zip.to_string_lossy(), "zip")
                && metadata(&zip)?.is_some_and(|m| m.is_file() && m.len() <= MAX),
            "Choose the original mod ZIP."
        );
        let name = zip.file_name().unwrap().to_string_lossy();
        let repo = if name.starts_with("Kerosene-") && name.ends_with("-larp.zip") {
            "ACDevkit/Kerosene"
        } else {
            ""
        };
        let files = layout(config, repo, &name, fs::read(&zip)?)?.0;
        let entries: Inventory = files
            .iter()
            .map(|(p, b)| (p.clone(), checksum(b)))
            .collect();
        ensure!(
            entries
                .iter()
                .any(|(p, h)| variants(p).contains(&path.to_path_buf())
                    && matches_file(path, h).unwrap_or(false)),
            "This ZIP does not match the installed plugin. Choose the same version."
        );
        selected = Some(entries);
    } else if check_dir(&dir)? {
        for entry in fs::read_dir(dir)? {
            let file = entry?.path();
            if !ext_is(&file.to_string_lossy(), "json")
                || !metadata(&file)?.is_some_and(|m| m.is_file() && m.len() < 1024 * 1024)
            {
                continue;
            }
            let entries: Inventory = serde_json::from_slice(&fs::read(file)?)?;
            if entries.iter().any(|(p, h)| {
                p.file_name().is_some()
                    && variants(p).contains(&path.to_path_buf())
                    && matches_file(path, h).unwrap_or(false)
            }) {
                selected = Some(entries);
                break;
            }
        }
    }
    let tracked = selected.is_some();
    let mut paths = vec![];
    let mut kept = vec![];
    let mut hashes = vec![];
    for (original, hash) in selected.unwrap_or(vec![(path.to_owned(), checksum(&fs::read(path)?))])
    {
        if original!=path && !roots.iter().any(|r|original.strip_prefix(r).is_ok_and(|rel|!rel.as_os_str().is_empty()&&rel.components().all(|c|matches!(c,std::path::Component::Normal(n) if n.to_str().is_some_and(safe_name))))){
            kept.push(original);
            continue
        }
        let mut candidates = vec![];
        for candidate in variants(&original) {
            if matches_file(&candidate, &hash)? {
                candidates.push(candidate)
            }
        }
        if candidates.len() == 1 {
            paths.push(candidates.remove(0));
            hashes.push(hash);
        } else {
            kept.push(original)
        }
    }
    ensure!(
        paths.iter().any(|p| p == path),
        "File changed. Review again."
    );
    Ok(json!({"paths":paths,"kept":kept,"tracked":tracked,"hashes":hashes}))
}

#[tauri::command]
pub(crate) fn review_uninstall(
    state: State<'_, Launcher>,
    config: Config,
    path: PathBuf,
    archive: Option<PathBuf>,
) -> Reply<Value> {
    change_mod(&state, || removal(&state, &config, &path, archive))
}

#[tauri::command]
pub(crate) fn uninstall_mod(
    state: State<'_, Launcher>,
    config: Config,
    path: PathBuf,
    archive: Option<PathBuf>,
    review: Value,
) -> Reply<usize> {
    change_mod(&state, || {
        let current = removal(&state, &config, &path, archive)?;
        ensure!(current == review, "Files changed. Review again.");
        let paths: Vec<PathBuf> = serde_json::from_value(current["paths"].clone())?;
        let mut dirs = HashSet::new();
        for file in &paths {
            if let Some(parent) = file.parent() {
                dirs.insert(parent.to_owned());
            }
            crate::mods::remove_listed_file(file)
                .context("Uninstall interrupted. Refresh to see remaining files.")?;
        }
        let mods = runner(&config)?.join("mods");
        for dir in dirs {
            if dir != mods && dir.starts_with(&mods) && check_dir(&dir)? {
                let _ = fs::remove_dir(dir);
            }
        }
        Ok(paths.len())
    })
}
