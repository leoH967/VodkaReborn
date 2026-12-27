use crate::{AppHandle, Config, Launcher, Manager, Reply, State, change_mod, reply};
use anyhow::{Context, Result, ensure};
use reqwest::{blocking::Client, redirect::Policy};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::PathBuf,
    time::Duration,
};

const MAX: u64 = 128 * 1024 * 1024;
fn client() -> Result<Client> {
    Ok(Client::builder()
        .https_only(true)
        .user_agent("VodkaReborn-ModBrowser")
        .timeout(Duration::from_secs(75))
        .connect_timeout(Duration::from_secs(12))
        .redirect(Policy::custom(|a| {
            if a.previous().len() == 1
                && a.previous()[0].host_str() == Some("github.com")
                && a.url().as_str().starts_with(
                    "https://release-assets.githubusercontent.com/github-production-release-asset/",
                )
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()?)
}
fn fetch(url: &str, limit: u64) -> Result<Vec<u8>> {
    let res = client()?
        .get(url)
        .send()
        .context("Connection failed. Check your network.")?;
    ensure!(
        res.status().is_success(),
        "Request failed ({}). Check the release or try again later.",
        res.status()
    );
    let mut bytes = Vec::new();
    res.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= limit,
        "Download exceeds the size limit."
    );
    Ok(bytes)
}
fn repo_ok(r: &str) -> bool {
    let part = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && !s.starts_with('.')
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    r.split_once('/').is_some_and(|(a, b)| part(a) && part(b))
}
fn catalog() -> Result<Value> {
    let feed: Value = serde_json::from_slice(&fetch(
        "https://portwatch-vi.xyz/data/mods.json",
        8 * 1024 * 1024,
    )?)?;
    let mut items = Vec::new();
    for m in feed["mods"]
        .as_array()
        .context("Invalid catalog")?
        .iter()
        .take(2500)
    {
        let Some(repo) = m["repo"].as_str() else {
            continue;
        };
        if !repo_ok(repo) || !matches!(m["forge"].as_str(), None | Some("github")) {
            continue;
        }
        let gh = &m["gh"];
        let title = m["name"].as_str().unwrap_or(repo);
        let desc = gh["lead"]
            .as_str()
            .or(gh["description"].as_str())
            .or(m["summary"].as_str())
            .unwrap_or("");
        let reports = m["works"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|w| w["build"] == "vodka");
        items.push(
            json!({"repo":repo,"title":title,"category":m["category"].as_str().unwrap_or("other"),
 "desc":desc.chars().take(600).collect::<String>(),"stars":gh["stars"].as_u64().unwrap_or(0),
 "date":m["listedAt"],"works":reports.and_then(|w|w["yes"].as_u64()).unwrap_or(0)}),
        );
    }
    ensure!(
        !items.is_empty(),
        "No GitHub projects returned by Portwatch."
    );
    Ok(json!(items))
}
async fn run(f: impl FnOnce() -> Result<Value> + Send + 'static) -> Reply<Value> {
    reply(
        tauri::async_runtime::spawn_blocking(f)
            .await
            .map_err(|e| e.to_string())?,
    )
}
#[tauri::command]
pub(crate) async fn mod_catalog() -> Reply<Value> {
    run(catalog).await
}
fn file_ok(name: &str) -> bool {
    super::safe_name(name)
        && name.len() < 180
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
        && ["zip", "7z", "rar", "asi", "dll", "luau"]
            .iter()
            .any(|e| super::ext_is(name, e))
}
fn files(repo: &str) -> Result<Value> {
    ensure!(repo_ok(repo), "Invalid repository");
    let release: Value = serde_json::from_slice(&fetch(
        &format!("https://api.github.com/repos/{repo}/releases/latest"),
        3 * 1024 * 1024,
    )?)?;
    let tag = release["tag_name"].as_str().context("Missing version")?;
    let mut list = vec![];
    for a in release["assets"].as_array().context("No release assets")? {
        let Some(name) = a["name"].as_str() else {
            continue;
        };
        let size = a["size"].as_u64().unwrap_or_default();
        if !file_ok(name) || size == 0 || size > MAX {
            continue;
        }
        let Some(url) = a["browser_download_url"].as_str() else {
            continue;
        };
        if !url.starts_with(&format!(
            "https://{}/{repo}/releases/download/",
            "github.com"
        )) || !url.ends_with(&format!("/{name}"))
            || url.contains("/../")
        {
            continue;
        }
        list.push(json!({"name":name,"size":size,"tag":tag,"digest":a["digest"],"url":url}));
    }
    Ok(json!(list))
}
#[tauri::command]
pub(crate) async fn mod_files(repo: String) -> Reply<Value> {
    run(move || files(&repo)).await
}
fn folder(app: &AppHandle) -> Result<PathBuf> {
    let path = app.path().download_dir()?.join("Vodka Reborn Mods");
    super::create_dir(&path)?;
    Ok(path)
}
#[tauri::command]
pub(crate) fn show_mod_downloads(app: AppHandle) -> Reply<()> {
    reply(folder(&app).and_then(|dir| crate::open_directory(&dir)))
}
fn verify(asset: &Value, bytes: &[u8]) -> Result<()> {
    ensure!(
        asset["size"].as_u64() == Some(bytes.len() as u64),
        "Incomplete file"
    );
    if let Some(hash) = asset["digest"].as_str() {
        ensure!(
            hash == format!("sha256:{:x}", Sha256::digest(bytes)),
            "Checksum mismatch"
        );
    }
    Ok(())
}
fn save(dir: PathBuf, name: &str, bytes: &[u8], install: bool) -> Result<Value> {
    ensure!(file_ok(name), "Unsupported filename");
    if install {
        ensure!(
            super::native_kind(name).is_some() && bytes.starts_with(b"MZ"),
            "Expected a native plugin"
        );
        for suffix in ["", ".off", ".disabled"] {
            ensure!(
                super::metadata(&dir.join(format!("{name}{suffix}")))?.is_none(),
                "This plugin already exists. No files were changed."
            );
        }
    }
    let path = dir.join(if install {
        format!("{name}.disabled")
    } else {
        name.to_owned()
    });
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.persist_noclobber(&path)
        .context("Cannot save file. Check whether it already exists.")?;
    Ok(json!(path))
}
#[tauri::command]
pub(crate) async fn download_mod(
    app: AppHandle,
    state: State<'_, Launcher>,
    config: Config,
    repo: String,
    asset: Value,
    install: bool,
) -> Reply<Value> {
    let source = repo.clone();
    let tag = asset["tag"].as_str().unwrap_or_default().to_owned();
    let fetched = tauri::async_runtime::spawn_blocking(move || -> Result<_> {
        let listed = files(&repo)?;
        ensure!(
            listed.as_array().unwrap().contains(&asset),
            "The release changed. Reopen its files."
        );
        let bytes = fetch(asset["url"].as_str().context("Missing download URL")?, MAX)?;
        verify(&asset, &bytes)?;
        Ok((asset["name"].as_str().unwrap().to_owned(), bytes))
    })
    .await
    .map_err(|e| e.to_string())?;
    let (name, bytes) = reply(fetched)?;
    if install {
        change_mod(&state, || {
            super::package::preview(&config, &source, &tag, &name, bytes)
        })
    } else {
        reply(folder(&app).and_then(|dir| save(dir, &name, &bytes, false)))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_sources_and_files() {
        assert!(repo_ok("author/mod-v2"));
        for bad in ["../a", "owner/repo/extra", "https://bad", "x/.."] {
            assert!(!repo_ok(bad))
        }
        for bad in [
            "../a.zip",
            "COM1.dll",
            "x.exe",
            "x.dll:stream",
            "x.cmd",
            "a.zip.exe",
        ] {
            assert!(!file_ok(bad))
        }
        assert!(verify(&json!({"size":2,"digest":"sha256:bad"}), b"MZ").is_err());
    }
    #[test]
    fn stages_disabled_without_overwriting() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().to_owned();
        save(dir.clone(), "test.asi", b"MZ1", true)?;
        assert!(save(dir.clone(), "test.asi", b"MZ2", true).is_err());
        assert_eq!(std::fs::read(dir.join("test.asi.disabled"))?, b"MZ1");
        assert!(save(dir.clone(), "test.zip", b"MZ2", true).is_err());
        assert!(!dir.join("test.asi").exists());
        Ok(())
    }
    #[test]
    #[ignore]
    fn live_catalog() -> Result<()> {
        let data = catalog()?;
        println!("{} projects", data.as_array().unwrap().len());
        let mut count = 0;
        for item in data.as_array().unwrap().iter().take(6) {
            if let Ok(list) = files(item["repo"].as_str().unwrap()) {
                count += list.as_array().unwrap().len();
                if count > 0 {
                    break;
                }
            }
        }
        ensure!(count > 0, "No files found");
        Ok(())
    }
}
