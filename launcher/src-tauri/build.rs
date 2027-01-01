use std::{env, fs, path::PathBuf};
#[path = "src/hotkey_pin_build.rs"]
mod hotkey_pin_build;
#[path = "src/private_hotkey_pin_build.rs"]
mod private_hotkey_pin_build;

include!("../../crates/larp-gpu/src/retired_shaders.rs");

const PACK_EXTENSIONS: &[&str] = &["dxil", "views", "interface", "cbvs", "srvs", "tsrvs", "tuavs"];

fn emit_shipped_shaders() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let shaders_dir = manifest_dir.join("../../shaders/replace");
    println!("cargo:rerun-if-changed=../../crates/larp-gpu/src/retired_shaders.rs");
    println!("cargo:rerun-if-changed={}", shaders_dir.display());

    let mut names: Vec<String> = Vec::new();
    if let Ok(entries) = fs::read_dir(&shaders_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            let shipped = match ext.to_ascii_lowercase().as_str() {
                "hlsl" => path.with_extension("dxil"),
                ext if ext != "dxil" && PACK_EXTENSIONS.contains(&ext) => path,
                _ => continue,
            };
            if let Some(name) = shipped.file_name().and_then(|n| n.to_str()) {
                names.push(name.to_ascii_lowercase());
            }
        }
    }
    // Retired sources may already be gone. Recognize their old files for
    // cleanup without requiring them in the current release pack.
    for stem in RETIRED {
        for ext in PACK_EXTENSIONS {
            names.push(format!("{stem}.{ext}"));
        }
    }
    names.sort();
    names.dedup();

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let mut code = format!("pub(crate) const PACK_EXTENSIONS: &[&str] = &{PACK_EXTENSIONS:?};\n");
    code.push_str("pub(crate) const SHIPPED_SHADERS: &[&str] = &[\n");
    for name in &names {
        code.push_str(&format!("    {name:?},\n"));
    }
    code.push_str("];\n");
    code.push_str("pub(crate) const RELEASE_SHADERS: &[&str] = &[\n");
    for name in &names {
        if let Some((stem, _)) = name.rsplit_once('.') && !RETIRED.contains(&stem) {
            code.push_str(&format!("    {name:?},\n"));
        }
    }
    code.push_str("];\n");
    fs::write(out_dir.join("shipped_shaders.rs"), code).unwrap();
}

/// Loads every static import from System32 (`LOAD_LIBRARY_SEARCH_SYSTEM32`),
/// never from the launcher's folder, where game mods may have left their own
/// `winmm.dll` or `dxgi.dll`. Windows applies it before `main`, which limits
/// later loads itself (see src/platform/windows/dll_search.rs).
fn limit_imports_to_system32() {
    let target = |key: &str| env::var(key).unwrap_or_default();
    if target("CARGO_CFG_TARGET_OS") == "windows" && target("CARGO_CFG_TARGET_ENV") == "msvc" {
        println!("cargo:rustc-link-arg-bin=larp-launcher=/DEPENDENTLOADFLAG:0x800");
    }
}

// Build-time receipt only. A normal/dev build always embeds an empty pin table.
fn emit_hotkey_pins(commit: &str, build_id: &str) {
    const RECEIPT: &str = "VODKA_VERIFIED_HOTKEY_RECEIPT";
    const DIGEST: &str = "VODKA_VERIFIED_HOTKEY_RECEIPT_SHA256";
    println!("cargo:rerun-if-env-changed={RECEIPT}");
    println!("cargo:rerun-if-env-changed={DIGEST}");
    println!("cargo:rerun-if-changed=src/hotkey_pin_build.rs");
    let path = env::var_os(RECEIPT).map(PathBuf::from);
    let digest = match env::var(DIGEST) {
        Ok(v) => Some(v),
        Err(env::VarError::NotPresent) => None,
        Err(_) => panic!("invalid hotkey receipt SHA256 encoding"),
    };
    let generated = hotkey_pin_build::generate(path.as_deref(), digest.as_deref(), commit, build_id)
        .unwrap_or_else(|e| panic!("Refused hotkey runtime pins: {e}"));
    for input in generated.inputs {
        let display = input.display().to_string();
        assert!(!display.contains(['\r','\n']), "Invalid hotkey receipt path");
        println!("cargo:rerun-if-changed={display}");
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("approved_hotkey_runtimes.rs"), generated.code).unwrap();
}

// Entirely separate, experimental/private-only table. Never alters the normal
// approved_hotkey_runtimes.rs release proof or supplies an ordinary runtime pin.
fn emit_private_hotkey_pins(commit: &str, build_id: &str) {
    const RECEIPT: &str = "VODKA_PRIVATE_VERIFIED_HOTKEY_RECEIPT";
    const DIGEST: &str = "VODKA_PRIVATE_VERIFIED_HOTKEY_RECEIPT_SHA256";
    println!("cargo:rerun-if-env-changed={RECEIPT}");
    println!("cargo:rerun-if-env-changed={DIGEST}");
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_NATIVE_MENU_PRIVATE_REVIEW");
    println!("cargo:rerun-if-changed=src/private_hotkey_pin_build.rs");
    let path = env::var_os(RECEIPT).map(PathBuf::from);
    let digest = match env::var(DIGEST) {
        Ok(v) => Some(v),
        Err(env::VarError::NotPresent) => None,
        Err(_) => panic!("invalid private hotkey receipt SHA256 encoding"),
    };
    let private = env::var_os("CARGO_FEATURE_NATIVE_MENU_PRIVATE_REVIEW").is_some()
        && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let generated = private_hotkey_pin_build::generate(private, path.as_deref(),
        digest.as_deref(), commit, build_id)
        .unwrap_or_else(|e| panic!("Refused private hotkey runtime pins: {e}"));
    for input in generated.inputs {
        let display = input.display().to_string();
        assert!(!display.contains(['\r','\n']), "Invalid private hotkey proof path");
        println!("cargo:rerun-if-changed={display}");
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("approved_private_hotkey_runtimes.rs"), generated.code).unwrap();
}

// Independent normal managed-product input subset. Candidate-only hotkey
// scope never emits this table, and no private review can populate it.
fn emit_product_native_hotkey_pins(commit:&str,build_id:&str){
    const RECEIPT:&str="VODKA_VERIFIED_PRODUCT_NATIVE_HOTKEY_RECEIPT";
    const DIGEST:&str="VODKA_VERIFIED_PRODUCT_NATIVE_HOTKEY_RECEIPT_SHA256";
    for name in [RECEIPT,DIGEST,"CARGO_FEATURE_NATIVE_MENU_PRIVATE_REVIEW"]{
        println!("cargo:rerun-if-env-changed={name}");
    }
    println!("cargo:rerun-if-changed=src/product_hotkey_pin_build.rs");
    let path=env::var_os(RECEIPT).map(PathBuf::from);
    let digest=match env::var(DIGEST){Ok(v)=>Some(v),Err(env::VarError::NotPresent)=>None,Err(_)=>panic!("invalid product Native hotkey review digest")};
    let normal_windows=env::var_os("CARGO_FEATURE_NATIVE_MENU_PRIVATE_REVIEW").is_none()
        &&env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("windows");
    let generated=hotkey_pin_build::generate_product_native(normal_windows,path.as_deref(),digest.as_deref(),commit,build_id)
        .unwrap_or_else(|e|panic!("Refused product Native hotkey pins: {e}"));
    for p in generated.inputs{
        let s=p.display().to_string();
        assert!(!s.contains(['\r','\n']),"Invalid product Native hotkey evidence path");
        println!("cargo:rerun-if-changed={s}");
    }
    let out=PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("approved_product_native_hotkey_runtimes.rs"),generated.code).unwrap();
}

// A 1.1 updater ignores new directories. Carry the reviewed GPL base and
// notices inside the launcher for fresh installs and upgrades alike.
// The opt-in directory is a build input only. No shipping path or vendor SDK.
fn embed_native_base() {
    use sha2::{Digest, Sha256};
    println!("cargo:rustc-check-cfg=cfg(reborn_embedded_base)");
    println!("cargo:rerun-if-env-changed=REBORN_NATIVE_BASE_INPUT");
    let Some(dir) = env::var_os("REBORN_NATIVE_BASE_INPUT") else { return };
    let dir = PathBuf::from(dir);
    assert!(dir.is_absolute(), "Native base input must be absolute");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (name, expected) in [
        ("enginehook.exe", "c4781b74ba03edf65ead8604f05da1f1a02fc609587193ad04eada744e76f343"),
        ("LICENSE", "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986"),
        ("NOTICE", "1d563a966ca5d826c049dfd4927e2f489573f09e3f304a0005c53e29e6c547cd"),
        ("THIRD-PARTY-NOTICES.txt", "4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357"),
    ] {
        let path = dir.join(name);
        let watch = path.to_str().expect("Native base input must be UTF-8");
        assert!(!watch.contains(['\r', '\n']));
        println!("cargo:rerun-if-changed={watch}");
        let meta = fs::symlink_metadata(&path).expect("Missing Native base input");
        assert!(meta.is_file() && meta.len() <= 32 * 1024 * 1024);
        let bytes = fs::read(&path).expect("Read base component");
        assert_eq!(format!("{:x}", Sha256::digest(&bytes)), expected, "Changed Native base component {name}");
        fs::write(out.join(format!("base-{name}")), bytes).expect("Stage verified Native base component");
    }
    println!("cargo:rustc-cfg=reborn_embedded_base");
}

fn main() {
    // Keep private recipe tests in a developer checkout. A public source
    // build has no private recipe. Presence never enables the provider.
    println!("cargo:rustc-check-cfg=cfg(reborn_local_sr_tests)");
    let recipe = PathBuf::from("native-sr-private-review");
    if recipe.exists() {
        println!("cargo:rerun-if-changed=native-sr-private-review");
        println!("cargo:rustc-cfg=reborn_local_sr_tests");
    }
    embed_native_base();
    println!("cargo:rerun-if-changed=icons/icon.ico");
    println!("cargo:rerun-if-changed=icons/icon.png");
    // Release identity checked by scripts/build-release.ps1 (see apps/larp/build.rs).
    for name in ["VODKA_OWNER_TESTED_CLASSIC_HOTKEY_SHA256","VODKA_OWNER_TESTED_NATIVE_HOTKEY_HOST_SHA256","VODKA_OWNER_TESTED_NATIVE_HOTKEY_PACKAGES_SHA256"] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    println!("cargo:rerun-if-env-changed=VODKA_PREBUILT_PROVIDER_DELIVERY_SHA256");
    println!("cargo:rerun-if-env-changed=VODKA_BUILD_ID");
    let id = env::var("VODKA_BUILD_ID").ok().filter(|v| !v.is_empty());
    println!("cargo:rustc-env=VODKA_BUILD_ID={}", id.as_deref().unwrap_or("dev"));
    println!("cargo:rerun-if-env-changed=VODKA_SOURCE_COMMIT");
    let commit = env::var("VODKA_SOURCE_COMMIT").unwrap_or_else(|_| "dev".into());
    println!("cargo:rustc-env=VODKA_SOURCE_COMMIT={commit}");
    emit_hotkey_pins(&commit, id.as_deref().unwrap_or("dev"));
    emit_private_hotkey_pins(&commit, id.as_deref().unwrap_or("dev"));
    emit_product_native_hotkey_pins(&commit,id.as_deref().unwrap_or("dev"));
    emit_shipped_shaders();
    limit_imports_to_system32();
    tauri_build::build();
}
