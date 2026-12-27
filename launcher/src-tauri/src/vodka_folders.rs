use std::path::{Path, PathBuf};

// Read only folder names. Never run config migration on the upstream install.
fn find(key: &str, roots: &[PathBuf]) -> Option<PathBuf> {
    let child = match key {
        "dataDir" => "data",
        "cacheDir" => "cache",
        _ => return None,
    };
    let existing = |p: &Path| p.is_absolute() && p.is_dir();
    for root in roots {
        let Ok(text) = std::fs::read_to_string(root.join("launcher-config.json")) else {
            continue;
        };
        let Ok(config) =
            serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}'))
        else {
            continue;
        };
        if let Some(path) = config["paths"][key]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| existing(p))
        {
            return Some(path);
        }
    }
    roots
        .iter()
        .map(|root| root.join(child))
        .find(|p| existing(p))
}

#[tauri::command]
pub(crate) async fn find_vodka_folder(key: String) -> Option<PathBuf> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut roots = Vec::new();
        for (var, dir) in [("APPDATA", "app.skuza.vodka"), ("LOCALAPPDATA", "VODKA")] {
            if let Some(base) = std::env::var_os(var) {
                roots.push(PathBuf::from(base).join(dir));
            }
        }
        if let Some(home) = std::env::var_os("USERPROFILE") {
            for dir in ["Downloads", "Desktop", "Documents"] {
                let base = PathBuf::from(&home).join(dir);
                for root in [base.join("VODKA"), base.join("vodka-win64"), base] {
                    if root.join("vodka-launcher.exe").is_file() || root.join("vodka.exe").is_file()
                    {
                        roots.push(root);
                    }
                }
            }
        }
        find(&key, &roots)
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn configured_folders_win_and_missing_paths_are_never_created() {
        let tmp = tempfile::tempdir().unwrap();
        let roots = [tmp.path().join("installed"), tmp.path().join("portable")];
        let data = tmp.path().join("custom");
        let cache = roots[0].join("cache");
        for dir in [&data, &cache, &roots[0].join("data"), &roots[1]] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let absent = tmp.path().join("missing");
        let config = serde_json::json!({"paths":{"dataDir":data,"cacheDir":absent}});
        std::fs::write(roots[1].join("launcher-config.json"), config.to_string()).unwrap();
        assert_eq!(find("dataDir", &roots), Some(data));
        assert_eq!(find("cacheDir", &roots), Some(cache));
        assert!(!absent.exists());
        assert_eq!(find("larpExe", &roots), None);
        assert_eq!(find("dataDir", &[]), None);
    }
}
