//! Source-only local prerequisite installer for the exact reviewed EngineHook 3.2 base.
//! GPL-3.0-or-later; EngineHook/SavageCore dfd0ad8ef48d512ccb2f67bd3d5d20b14c5ddcca.
//! No vendor bytes are embedded. This cannot mint an owner, READY, candidate or
//! product approval; normal Prepare/Update/Play checks still own those actions.
use super::{
    BASE_HOST_SHA, BASE_NOTICES, GIB, PACKAGE, PIN, RESERVE, VERSION, Options, Package, Paths,
    check_package, check_paths, check_title, fixed_local_root, intersects, no_reparse, platform_blockers, pressure,
    scan_tree, sha, write_json,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use zip::ZipArchive;

const MEMBER_LIMIT: u64 = 192 * 1024 * 1024;
struct Member {
    archive_path: &'static str,
    target: &'static str,
    sha256: &'static str,
    // Same exact file from the existing Classic installation if present. Read
    // and copy, never hardlink or modify that installation.
    reusable: Option<&'static str>,
}
struct Archive {
    title: &'static str,
    url: &'static str,
    sha256: &'static str,
    members: &'static [Member],
}
const ARCHIVES: &[Archive] = &[
    Archive {
        title: "Microsoft Direct3D 12 Agility SDK 1.621.0",
        url: "https://www.nuget.org/api/v2/package/Microsoft.Direct3D.D3D12/1.621.0",
        sha256: "560fb6b1904812529fb505a71840674ec1f34bbe48fba47729170370cdaf0141",
        members: &[
            Member { archive_path:"build/native/bin/x64/D3D12Core.dll",target:"D3D12/D3D12Core.dll",sha256:"156098a8827828f378fc62d1a148b44cd062429e7dec14f109540f7b5b2048df",reusable:Some("D3D12/D3D12Core.dll") },
            Member { archive_path:"build/native/bin/x64/d3d12SDKLayers.dll",target:"D3D12/d3d12SDKLayers.dll",sha256:"c88965578df1e99c12beb178c77aee0c0359c85f0f50e506cb08afe12ec10cdd",reusable:Some("D3D12/d3d12SDKLayers.dll") },
            Member { archive_path:"LICENSE.txt",target:"licenses/D3D12/LICENSE.txt",sha256:"c30b054818f141f016901bbb6260069bed3bdb0ee30bbad52f389258ec1a50af",reusable:Some("D3D12/LICENSE.txt") },
        ],
    },
    Archive {
        title: "Microsoft DirectStorage 1.4.0",
        url: "https://www.nuget.org/api/v2/package/Microsoft.Direct3D.DirectStorage/1.4.0",
        sha256: "0838e7f71b14acfbd1ac7ecc5e943f6c95e4f4e679e8a67f8ff6e7c102414321",
        members: &[
            Member { archive_path:"native/bin/x64/dstorage.dll",target:"dstorage.dll",sha256:"7f8d110fff4aaba15ba50135daf0584faa098942dc24f5853abfc66bd617e19d",reusable:Some("dstorage.dll") },
            Member { archive_path:"native/bin/x64/dstoragecore.dll",target:"dstoragecore.dll",sha256:"7a5d3c9b5dee9ac9ac10af6761f5bb46b498f57c45b87bfa50aaf95210490cd8",reusable:Some("dstoragecore.dll") },
            Member { archive_path:"LICENSE.txt",target:"licenses/DirectStorage/LICENSE.txt",sha256:"bb689acff3c600d66216dab91dfcec34016cb0b7dffd7a19bd8b761df7932803",reusable:None },
            Member { archive_path:"NOTICES.txt",target:"licenses/DirectStorage/NOTICES.txt",sha256:"f4fa68f4ac01bc7ec29c589fb819225f0c360f710ee53d6066c356f2b18cdd90",reusable:None },
        ],
    },
    Archive {
        title: "AMD FidelityFX SDK 2.4.0",
        url: "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/archive/refs/tags/v2.4.0.zip",
        sha256: "27120e3bbe0d0b30213825ad40f19077563f04f04572e252109a392d5fb522cb",
        members: &[
            Member { archive_path:"FidelityFX-SDK-2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_loader_dx12.dll",target:"amd_fidelityfx_loader_dx12.dll",sha256:"e2191d3c0828be45eb8affd4e3ec0378f2293adc345b772a7170edcf3b021ecb",reusable:Some("fsr/amd_fidelityfx_loader_dx12.dll") },
            Member { archive_path:"FidelityFX-SDK-2.4.0/Kits/FidelityFX/signedbin/amd_fidelityfx_upscaler_dx12.dll",target:"amd_fidelityfx_upscaler_dx12.dll",sha256:"aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",reusable:Some("fsr/amd_fidelityfx_upscaler_dx12.dll") },
            Member { archive_path:"FidelityFX-SDK-2.4.0/Kits/FidelityFX/docs/license.md",target:"licenses/FidelityFX/license.md",sha256:"32357259b965d6a8001e9e508ba60eda6034027c5923a7d226ffbaff813c2bfb",reusable:None },
        ],
    },
];

#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub(crate) struct Outcome {
    root: PathBuf,
    already_installed: bool,
}
fn ordinary_ancestors(path: &Path) -> Result<()> {
    for part in path.ancestors() { no_reparse(part)?; }
    Ok(())
}
fn exact_file(path: &Path, expected: &str) -> Result<()> {
    ordinary_ancestors(path)?;
    let m = fs::symlink_metadata(path)?;
    ensure!(m.is_file() && m.len() > 0 && m.len() <= MEMBER_LIMIT,
        "Invalid prerequisite file: {}", path.display());
    ensure!(sha(path)?.eq_ignore_ascii_case(expected), "Prerequisite SHA-256 mismatch: {}", path.display());
    Ok(())
}
fn bounded_write(mut source: impl Read, target: &Path, expected: &str) -> Result<()> {
    let parent = target.parent().context("Missing prerequisite file parent")?;
    ordinary_ancestors(parent)?;
    fs::create_dir_all(parent)?;
    ordinary_ancestors(target)?;
    let mut dest = File::options().write(true).create_new(true).open(target)?;
    let bytes = io::copy(&mut source.by_ref().take(MEMBER_LIMIT + 1), &mut dest)?;
    ensure!(bytes > 0 && bytes <= MEMBER_LIMIT, "Invalid prerequisite member size");
    dest.sync_all()?;
    drop(dest);
    exact_file(target, expected)
}
fn copy_exact(source: &Path, target: &Path, expected: &str) -> Result<()> {
    exact_file(source, expected)?;
    bounded_write(File::open(source)?, target, expected)
}
fn reuse_if_exact(classic: &Path, payload: &Path, m: &Member) -> Result<bool> {
    let Some(relative) = m.reusable else { return Ok(false); };
    let source = classic.join(relative);
    if exact_file(&source, m.sha256).is_err() { return Ok(false); }
    copy_exact(&source, &payload.join(m.target), m.sha256)?;
    Ok(true)
}
fn extract_missing<R: Read + io::Seek>(archive: R, payload: &Path, missing: &[&Member]) -> Result<()> {
    let mut zip = ZipArchive::new(archive)?;
    ensure!(zip.len() <= 100_000, "Too many entries in pinned prerequisite archive");
    for m in missing {
        let count = zip.file_names().filter(|n| *n == m.archive_path).count();
        ensure!(count == 1, "Missing or duplicate prerequisite archive member: {}", m.archive_path);
        let entry = zip.by_name(m.archive_path)?;
        ensure!(entry.is_file() && !entry.is_symlink() && entry.size() <= MEMBER_LIMIT,
            "Invalid prerequisite archive member: {}", m.archive_path);
        bounded_write(entry, &payload.join(m.target), m.sha256)?;
    }
    Ok(())
}
fn empty_root(root: &Path) -> Result<()> {
    ordinary_ancestors(root)?;
    if root.try_exists()? {
        ensure!(root.is_dir() && fs::read_dir(root)?.next().is_none(),
            "Native prerequisites require a new or empty workspace; existing files are kept");
    }
    Ok(())
}
fn list_files(root: &Path, dir: &Path, present: &mut BTreeSet<String>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        no_reparse(&path)?;
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.is_dir() {
            list_files(root, &path, present)?;
        } else {
            ensure!(metadata.is_file(), "Unexpected prerequisite file type");
            let relative = path.strip_prefix(root)?.to_str().context("Non-Unicode prerequisite file")?.replace('\\', "/");
            ensure!(present.insert(relative), "Duplicate prerequisite file");
        }
    }
    Ok(())
}
fn verify_payload(root: &Path) -> Result<()> {
    exact_file(&root.join("enginehook.exe"), BASE_HOST_SHA)?;
    let mut expected = BTreeSet::from(["enginehook.exe".to_owned(), PACKAGE.to_owned()]);
    for &(target, digest) in BASE_NOTICES {
        exact_file(&root.join(target), digest)?;
        ensure!(expected.insert(target.to_owned()), "Duplicate notice path");
    }
    for archive in ARCHIVES {
        for m in archive.members {
            exact_file(&root.join(m.target), m.sha256)?;
            expected.insert(m.target.to_owned());
        }
    }
    let mut actual = BTreeSet::new();
    list_files(root, root, &mut actual)?;
    ensure!(actual == expected, "Native prerequisite payload has unexpected or missing files");
    Ok(())
}
#[cfg(reborn_embedded_base)]
fn stage_embedded_base(runtime: &Path) -> Result<()> {
    let components: &[(&str, &[u8])] = &[
        ("enginehook.exe", include_bytes!(concat!(env!("OUT_DIR"), "/base-enginehook.exe"))),
        ("licenses/EngineHook/LICENSE", include_bytes!(concat!(env!("OUT_DIR"), "/base-LICENSE"))),
        ("licenses/EngineHook/NOTICE", include_bytes!(concat!(env!("OUT_DIR"), "/base-NOTICE"))),
        ("licenses/EngineHook/THIRD-PARTY-NOTICES.txt", include_bytes!(concat!(env!("OUT_DIR"), "/base-THIRD-PARTY-NOTICES.txt"))),
    ];
    for &(relative, bytes) in components {
        let expected = if relative == "enginehook.exe" {
            BASE_HOST_SHA
        } else {
            BASE_NOTICES.iter().find(|(name, _)| *name == relative)
                .context("Missing Native base notice pin")?.1
        };
        bounded_write(bytes, &runtime.join(relative), expected)?;
    }
    Ok(())
}

#[cfg(all(test, reborn_embedded_base))]
#[test]
fn embedded_base_stages_exactly_host_and_notices_without_receipts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    stage_embedded_base(root).unwrap();
    let mut files = BTreeSet::new();
    list_files(root, root, &mut files).unwrap();
    assert_eq!(files.len(), 4);
    exact_file(&root.join("enginehook.exe"), BASE_HOST_SHA).unwrap();
    for &(name, digest) in BASE_NOTICES.iter().filter(|(n, _)| n.starts_with("licenses/EngineHook/")) {
        exact_file(&root.join(name), digest).unwrap();
    }
    assert!(!root.join(PACKAGE).exists());
    assert!(stage_embedded_base(root).is_err());
}

#[cfg(not(reborn_embedded_base))]
fn bundle_source(launcher_dir: &Path) -> Result<PathBuf> {
    // For fresh setup BASE_HOST_SHA is the reviewed preferred neutral host.
    // Existing verified legacy installations return before reaching this path.
    // The release may include just this GPL host and matching notices, never
    // the vendor archives. No arbitrary executable/import URL from the UI.
    let source = launcher_dir.join("native-base");
    exact_file(&source.join("enginehook.exe"), BASE_HOST_SHA)
        .context("The exact reviewed Native base host is missing from this launcher release. Do not substitute a different executable.")?;
    for &(target, digest) in BASE_NOTICES.iter().filter(|(p, _)| p.starts_with("licenses/EngineHook/")) {
        let name = Path::new(target).file_name().context("Invalid EngineHook notice pin")?;
        exact_file(&source.join(name), digest)?;
    }
    Ok(source)
}

pub(crate) fn install(app: &AppHandle, base: &Path, launcher: &Path, c: &crate::config::Config, root: PathBuf) -> Result<Option<Outcome>> {
    ensure!(!cfg!(feature = "native-menu-private-review"), "Prerequisite setup is unavailable in private menu review");
    let blockers = platform_blockers(&crate::hardware::detect());
    ensure!(blockers.is_empty(), "{}", blockers.join("; "));
    let options = Options { root: root.clone(), ..Options::default() };
    let (p, _) = check_paths(base, c, &options)?;
    let launcher_dir = launcher.parent().context("Missing launcher folder")?;
    ensure!(!intersects(launcher_dir, &p.root) && !intersects(&launcher_dir.canonicalize()?, &p.root),
        "Native workspace overlaps the launcher");
    check_title(&p)?;
    // This is a local prerequisite check only, never proof of data/owner or
    // permission to run. An already exact base requires no new downloads.
    if p.runtime.is_dir() && check_package(&p).is_ok() {
        return Ok(Some(Outcome { root, already_installed: true }));
    }
    // A fresh prerequisite install must have an exact ordinary managed
    // target before asking the user to prepare the very large title cache.
    ensure!(super::native_update::target(super::APPROVED_NATIVE_VARIANTS,BASE_HOST_SHA)?.is_some(),
        "No compatible managed Reborn Native update is available for fresh stock; do not prepare the full cache yet.");
    empty_root(&p.root)?;
    #[cfg(not(reborn_embedded_base))]
    let source = bundle_source(launcher_dir)?;
    let classic = crate::process::runtime_dir(&c.paths.larp_exe)?;
    crate::platform::validate_runtime(&c.paths.larp_exe)?;
    let _installation = crate::instance::lock_install_pair(&classic, launcher)?;
    ensure!(pressure(&p.root)?.free_disk >= RESERVE + 3 * GIB,
        "Choose a Native drive with at least 33 GiB free for prerequisite staging and reserve; full Prepare needs much more.");
    // Only a real OS dialog can accept these terms. The webview does not send
    // a boolean/receipt/approval token. The official package pages are linked
    // on System > Runtimes so the user can read them before proceeding.
    let accept = app.dialog().message(format!(
        "Install local Native prerequisites in {}?\n\nThis downloads Microsoft Agility SDK 1.621.0, Microsoft DirectStorage 1.4.0 and AMD FidelityFX SDK 2.4.0 from the official publishers, verifying exact hashes. Existing matching files are copied locally where possible. No third-party binaries are published by this installer.\n\nOnly continue if you personally reviewed the original package license terms linked on System > Runtimes, accept them for your use, and are authorized to do so. This is not the game conversion, which needs about 190 GiB plus a 30 GiB reserve. No game or save files will be changed.",
        p.root.display()
    )).title("Review Native prerequisite licenses")
      .kind(MessageDialogKind::Warning)
      .buttons(MessageDialogButtons::OkCancelCustom("Accept and install locally".into(), "Cancel".into()))
      .blocking_show();
    if !accept { return Ok(None); }

    // Choose a sibling stage on the same fixed drive. Closing/interruption
    // before the final atomic rename leaves the requested root new/empty.
    fixed_local_root(&p.root)?;
    empty_root(&p.root)?;
    let parent = p.root.parent().context("Missing workspace parent")?;
    fs::create_dir_all(parent)?;
    fixed_local_root(&p.root)?;
    let stage = tempfile::Builder::new().prefix(".reborn-native-base-").tempdir_in(parent)?;
    let staged = Paths::new(stage.path(), &p.game);
    fs::create_dir(&staged.runtime)?;
    #[cfg(reborn_embedded_base)]
    stage_embedded_base(&staged.runtime)?;
    #[cfg(not(reborn_embedded_base))]
    {
        copy_exact(&source.join("enginehook.exe"), &staged.runtime.join("enginehook.exe"), BASE_HOST_SHA)?;
        for &(target, digest) in BASE_NOTICES.iter().filter(|(p, _)| p.starts_with("licenses/EngineHook/")) {
            let name = Path::new(target).file_name().context("Invalid EngineHook notice pin")?;
            copy_exact(&source.join(name), &staged.runtime.join(target), digest)?;
        }
    }
    let batch = crate::runtimes::InstallBatch::new(false);
    for archive in ARCHIVES {
        let mut missing = Vec::new();
        for m in archive.members {
            if !reuse_if_exact(&classic, &staged.runtime, m)? { missing.push(m); }
        }
        if missing.is_empty() { continue; }
        ensure!(pressure(&p.root)?.free_disk >= RESERVE + 3 * GIB,
            "Not enough Native workspace space for the next prerequisite");
        let verified = crate::runtimes::native_base_archive(app, stage.path(), archive.title, archive.url, archive.sha256, &batch)?;
        extract_missing(verified, &staged.runtime, &missing)?;
    }
    let pkg = Package {
        schema_version: 1, version: VERSION.into(), source_commit: PIN.into(),
        flavour: "nvidia".into(), origin: "pinned-source-build".into(),
        enginehook_sha256: BASE_HOST_SHA.into(), rust_version: "1.100.1".into(),
    };
    write_json(&staged.runtime.join(PACKAGE), &pkg)?;
    scan_tree(&staged.runtime)?;
    verify_payload(&staged.runtime)?;
    check_package(&staged)?;
    // Revalidate current path/title and empty target, then commit only this
    // exact base directory. No owner, READY, cache or settings receipt.
    let _transaction = crate::updater::begin_file_transaction()?;
    check_paths(base, c, &options)?;
    check_title(&p)?;
    empty_root(&p.root)?;
    fs::create_dir_all(&p.root)?;
    fixed_local_root(&p.root)?;
    empty_root(&p.root)?;
    no_reparse(&p.runtime)?;
    ensure!(!p.runtime.try_exists()?, "Native runtime appeared during prerequisite staging");
    // Windows-only fixed_local_root above and Windows directory rename
    // refuses an existing destination. Never overwrite/merge an installation.
    fs::rename(&staged.runtime, &p.runtime).context("Activating verified Native base directory")?;
    Ok(Some(Outcome { root, already_installed: false }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_archive_catalog_matches_stock_provider_and_notice_pins() {
        let mut ids = BTreeSet::new();
        for archive in ARCHIVES {
            assert!(archive.url.starts_with("https://"));
            assert!(super::super::valid_review_sha(archive.sha256));
            for member in archive.members {
                assert!(ids.insert(member.target));
                assert!(super::super::valid_review_sha(member.sha256));
                let expected = super::super::VENDORS.iter().chain(BASE_NOTICES.iter())
                    .find(|(path, _)| *path == member.target).unwrap();
                assert_eq!(expected.1, member.sha256);
            }
        }
        assert_eq!(ids.len(), 10);
    }

    #[test]
    fn an_existing_nonempty_root_is_never_a_setup_target() {
        let temp = tempfile::tempdir().unwrap();
        empty_root(temp.path()).unwrap();
        fs::write(temp.path().join("saved.txt"), b"keep").unwrap();
        assert!(empty_root(temp.path()).is_err());
        assert_eq!(fs::read(temp.path().join("saved.txt")).unwrap(), b"keep");
    }

    #[test]
    fn copy_exact_refuses_mismatch_and_existing_destination() {
        let temp = tempfile::tempdir().unwrap();
        let from = temp.path().join("source");
        let to = temp.path().join("destination");
        fs::write(&from, b"abc").unwrap();
        const EXPECTED: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(copy_exact(&from, &to, BASE_HOST_SHA).is_err());
        assert!(!to.exists());
        copy_exact(&from, &to, EXPECTED).unwrap();
        assert!(copy_exact(&from, &to, EXPECTED).is_err());
        assert_eq!(fs::read(&to).unwrap(), b"abc");
    }

    #[test]
    fn extraction_cannot_place_an_unlisted_or_wrong_hash_member() {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        zip.start_file("expected", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"abc").unwrap();
        zip.start_file("unlisted", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"extra").unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        let m = Member { archive_path:"expected", target:"actual", sha256:"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", reusable:None };
        let t = tempfile::tempdir().unwrap();
        extract_missing(io::Cursor::new(&bytes), t.path(), &[&m]).unwrap();
        assert_eq!(fs::read(t.path().join("actual")).unwrap(), b"abc");
        assert!(!t.path().join("unlisted").exists());
        let bad = Member { archive_path:"expected", target:"tampered", sha256:BASE_HOST_SHA, reusable:None };
        assert!(extract_missing(io::Cursor::new(&bytes), t.path(), &[&bad]).is_err());
        let missing = Member { archive_path:"absent", target:"absent", sha256:BASE_HOST_SHA, reusable:None };
        assert!(extract_missing(io::Cursor::new(&bytes), t.path(), &[&missing]).is_err());
        assert!(!t.path().join("absent").exists());
    }
}

#[cfg(test)]
mod dual_stock_setup_tests {
    use super::*;
    #[test]
    fn fresh_setup_prefers_neutral_stock_without_revoking_legacy() {
        assert_eq!(BASE_HOST_SHA, "c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343");
        assert_ne!(BASE_HOST_SHA, super::super::LEGACY_BASE_HOST_SHA);
        assert!(super::super::stock_host_matches(super::super::LEGACY_BASE_HOST_SHA, super::super::LEGACY_BASE_HOST_SHA));
        assert!(!super::super::stock_host_matches(BASE_HOST_SHA, super::super::LEGACY_BASE_HOST_SHA));
    }
}
