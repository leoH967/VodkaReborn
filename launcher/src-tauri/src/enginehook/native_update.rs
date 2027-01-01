//! Managed Native upgrades: immutable, exact-pinned packages and explicit
//! two-phase activation. The stock conversion owner is never migrated.
use super::*;
use std::{fs::File, io::Write, time::SystemTime};
use tempfile::Builder;
use zip::ZipArchive;

const CACHE_RECEIPT: &str = "reborn-compatible-cache-verified.json";
const ROLLBACK_DIR: &str = "reborn-native-rollback";
const MAX_UNPACKED: u64 = 1024 * 1024 * 1024;
const MAX_MEMBER: u64 = 256 * 1024 * 1024;

// This contract identifies the *reviewed* converter/title/cache combination,
// not the candidate executable identity. Adding an entry with this contract
// requires real cross-image prewarm + gameplay evidence on the same stores;
// changing either title or converter format/rules requires a new contract,
// not copying an old proof. No release is enabled by this change alone.
pub(super) const CONVERSION_CONTRACT: &str =
    "enginehook-3.2-title-1.0.2.1-texture-units-2-coarsest-stream-and-reviewed-piece-store-v1";

/// Archive delivery is an exact compiled pin, never a user option or receipt claim.
/// FullArchive preserves all reviewed historical and local-candidate archives.
/// LocalStockVendorsV1 excludes only the six stock SDK DLLs; the installed
/// runtime still contains and verifies every original compiled member.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PackageDelivery {
    FullArchive,
    LocalStockVendorsV1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ManagedRelease {
    pub delivery: PackageDelivery,
    pub tag: &'static str,
    pub archive_sha256: &'static str,
    pub archive_bytes: u64,
    pub stock_sha256: &'static str,
    pub conversion_contract: &'static str,
    pub piece_rules_line: &'static str,
    // Must be independently verified against the exact artifact. Ordinary
    // prewarm may repair stale data and is NOT permitted for managed updates.
    pub prewarm_reuse_existing_v1: bool,
    // Distinct actual read-only compatibility verification, *without*
    // shader/pipeline prewarm. Exactly one of the two protocols is pinned.
    pub reuse_verify_only_v1: bool,
    // None unless explicitly reviewed on these exact executable bytes with
    // both CLI flags, V1 coverage, read-only reuse and cancellation proof.
    // Some carries the independently recorded runtime BLAKE3 report pin.
    pub prewarm_full_known_v1: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Previous {
    schema_version: u32,
    // A failed activation cannot make this record applicable to the old
    // marker. Bind recovery to the exact marker that was installed.
    activated: ActiveNativeVariant,
    previous: Option<ActiveNativeVariant>,
    stock_owner_sha256: String,
    stock_ready_sha256: String,
}

fn request_for(approved: &ApprovedNativeVariant) -> ActiveNativeVariant {
    ActiveNativeVariant {
        schema_version: approved.activation_scheme.schema(),
        source_commit: approved.commit.into(),
        enginehook_sha256: approved.sha256.into(),
        native_profile: approved.native_profile,
        package_receipt_sha256:(approved.activation_scheme==variant_revision::Scheme::Package3)
            .then(||approved.package_receipt_sha256.into()),
    }
}

pub(super) fn marker(p: &Paths) -> Result<Option<ActiveNativeVariant>> {
    let path = p.root.join(ACTIVE_VARIANT);
    no_reparse(&path)?;
    if path.try_exists()? {
        Ok(Some(read_json(&path)?))
    } else {
        Ok(None)
    }
}

fn read_small(path: &Path, limit: u64) -> Result<Vec<u8>> {
    no_reparse(path)?;
    let file = File::open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() <= limit, "Oversized Native transaction input");
    let mut data = Vec::with_capacity(meta.len() as usize);
    file.take(limit + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 == meta.len(), "Native transaction input changed while reading");
    Ok(data)
}
fn receipt_hashes(p: &Paths) -> Result<(String, String)> {
    let digest = |path: &Path| -> Result<String> {
        Ok(format!("{:x}", Sha256::digest(read_small(path, 65536)?)))
    };
    Ok((digest(&p.root.join(OWNER))?, digest(&p.root.join(READY))?))
}

// The URL and compatibility tuple derive only from the exact reviewed
// converter identity in the actual owner; never take an asset from the UI.
fn stock_asset(stock_sha256: &str) -> Option<&'static str> {
    match stock_sha256 {
        LEGACY_BASE_HOST_SHA => Some(crate::updater::NATIVE_LEGACY_ASSET_NAME),
        BASE_HOST_SHA => Some(crate::updater::NATIVE_ASSET_NAME),
        _ => None,
    }
}

pub(super) fn compatible(own: &Owner, approved: &ApprovedNativeVariant) -> Result<ManagedRelease> {
    let release = approved.managed.context("No managed Native package is available in this launcher")?;
    ensure!(
        (release.prewarm_reuse_existing_v1 ^ release.reuse_verify_only_v1)
            && release.conversion_contract == CONVERSION_CONTRACT
            && own.schema_version == 1
            && own.source_commit == PIN
            && own.title_sha256 == SHA
            && own.enginehook_sha256 == release.stock_sha256
            && stock_asset(release.stock_sha256).is_some()
            && valid_review_sha(release.stock_sha256)
            && valid_review_sha(release.archive_sha256)
            && release.archive_bytes > 0 && release.archive_bytes <= 512 * 1024 * 1024
            && release.piece_rules_line.starts_with("cpu-stores ")
            && release.piece_rules_line.contains(" facts-stores "),
        "Native converter/title compatibility is not reviewed for this workspace; keep its data and use the existing runtime."
    );
    // Validate the exact delivery subset before exposing a split update.
    // Historical full-archive compatibility semantics remain unchanged.
    if release.delivery == PackageDelivery::LocalStockVendorsV1 {
        archive_expected_files(approved)?;
    }
    Ok(release)
}

// The separately compiled distribution target selects exactly one actual
// archive. Historical pins are retained for safe rollback, never sorted by
// untrusted receipt content.
pub(super) fn target(allowed: &[ApprovedNativeVariant], stock_sha256: &str) -> Result<Option<ApprovedNativeVariant>> {
    ensure!(stock_asset(stock_sha256).is_some(), "Unreviewed stock host cannot select a managed Native release");
    let mut choices: Vec<(ApprovedNativeVariant, ManagedRelease)> = Vec::new();
    for choice in allowed.iter().copied().filter(|a| a.managed_latest) {
        let release = choice.managed.context("Managed Native release has no pinned archive")?;
        ensure!(stock_asset(release.stock_sha256).is_some(), "Unreviewed managed stock identity");
        ensure!(release.stock_sha256 != BASE_HOST_SHA || choice.activation_scheme == variant_revision::Scheme::Package3,
            "Neutral stock requires the stock-bound Package3 receipt");
        for (prior, prior_release) in &choices {
            ensure!(prior_release.stock_sha256 != release.stock_sha256, "Ambiguous managed Native release for this stock");
            ensure!(prior.activation_scheme == variant_revision::Scheme::Package3 &&
                choice.activation_scheme == variant_revision::Scheme::Package3 &&
                prior.package_receipt_sha256 != choice.package_receipt_sha256 &&
                prior_release.archive_sha256 != release.archive_sha256,
                "Different stock hosts require distinct exact Package3 and archive receipts");
        }
        choices.push((choice, release));
    }
    Ok(choices.into_iter().find(|(_, release)| release.stock_sha256 == stock_sha256).map(|(choice, _)| choice))
}

/// Only a compiled exact compatible target for the already-prepared
/// owner can select the narrow verification-only update resource policy.
/// Never derive that policy from the frontend, file name or user opt-in.
pub(super) fn available_release(c: &Checked) -> Option<ManagedRelease> {
    let a = target(launch_variants(c.candidate_test), &c.own.enginehook_sha256).ok().flatten()?;
    if !c.prepared || c.selected_runtime.variant == Some(a) { return None; }
    compatible(&c.own, &a).ok()
}
pub(super) fn update_available(c: &Checked) -> bool {
    available_release(c).is_some()
}

fn previous(p: &Paths, own: &Owner, verify: bool,candidate_test:bool) -> Result<Previous> {
    ensure!(prepared(p, own), "Native data must still be prepared before rollback");
    let current = marker(p)?.context("No managed Native runtime is active")?;
    let active = approved_rollback_variant(&current,candidate_test)?;
    let dir = p.root.join(ROLLBACK_DIR);
    no_reparse(&dir)?;
    let record: Previous = read_json(&dir.join(format!("{}.json", variant_dir_name(&active)?)))?;
    let (owner, ready) = receipt_hashes(p)?;
    ensure!(record.schema_version == 1 && record.activated == current
        && record.stock_owner_sha256 == owner && record.stock_ready_sha256 == ready,
        "Previous Native selection is absent or stale");
    if let Some(prior) = &record.previous {
        let approved = approved_rollback_variant(prior,candidate_test)?;
        if verify { verify_variant_selection(p, own, &approved)?; }
    }
    Ok(record)
}

pub(super) fn rollback_available(p: &Paths, own: &Owner,candidate_test:bool) -> bool {
    previous(p, own, false,candidate_test).is_ok()
}

// Called with the same runner/install lease as Play. No writes to runtime,
// stock receipts, settings, saves, game files or converted data.
pub(super) fn rollback(p: &Paths, own: &Owner,candidate_test:bool) -> Result<()> {
    let prior = previous(p, own, true,candidate_test)?;
    let active = p.root.join(ACTIVE_VARIANT);
    ensure!(marker(p)?.as_ref() == Some(&prior.activated), "Native selection changed");
    if let Some(ref previous_marker) = prior.previous {
        let stage = crate::settings::stage_write(&active, &serde_json::to_vec_pretty(previous_marker)?)?;
        crate::settings::persist_staged(stage, &active, || {
            ensure!(marker(p)?.as_ref() == Some(&prior.activated), "Native selection changed during rollback");
            let (owner, ready) = receipt_hashes(p)?;
            ensure!(owner == prior.stock_owner_sha256 && ready == prior.stock_ready_sha256,
                "Native readiness changed during rollback");
            Ok(())
        })?;
    } else {
        // Stock is represented by absence of a marker. Removal is atomic;
        // no runtime directory or prior package is removed.
        let (owner, ready) = receipt_hashes(p)?;
        ensure!(owner == prior.stock_owner_sha256 && ready == prior.stock_ready_sha256
            && marker(p)?.as_ref() == Some(&prior.activated),
            "Native readiness or selection changed during rollback");
        fs::remove_file(&active)?;
    }
    Ok(())
}

// The archive carries no local readiness proof; only exact files named by
// compiled pins are accepted, including license/receipt hashes.
fn expected_files(a: &ApprovedNativeVariant) -> Result<BTreeMap<&str, &str>> {
    let mut files = BTreeMap::from([
        ("enginehook.exe", a.sha256),
        ("reborn-native-candidate.json", a.package_receipt_sha256),
        ("reborn-native-build-receipt.json", a.build_receipt_sha256),
        ("reborn-native-vendors.json", a.vendor_manifest_sha256),
    ]);
    for &(name, hash) in a.vendor_files {
        ensure!(safe_relative(name) && valid_review_sha(hash) && files.insert(name, hash).is_none(),
            "Invalid/duplicate compiled Native package file");
    }
    let mut folded = BTreeSet::new();
    for (&name, &hash) in &files {
        ensure!(safe_relative(name) && valid_review_sha(hash)
            && folded.insert(name.to_ascii_lowercase()), "Unsafe/aliased compiled Native file identity");
    }
    Ok(files)
}
/// Only the compiled six stock vendor paths can be omitted, and only when the
/// exact bytes in the variant pin equal the compiled stock vendor hash.
/// Keep all licenses, receipts, probes, menu files and source-owned binaries
/// inside the archive. This is distinct from the installed allowlist.
fn archive_expected_files(a: &ApprovedNativeVariant) -> Result<BTreeMap<&str, &str>> {
    let mut files = expected_files(a)?;
    if a.managed.is_some_and(|r| r.delivery == PackageDelivery::LocalStockVendorsV1) {
        ensure!(a.activation_scheme == variant_revision::Scheme::Package3,
            "Local stock vendor delivery requires a package-qualified managed runtime");
        for &(name, digest) in VENDORS {
            ensure!(files.remove(name) == Some(digest),
                "Native local stock vendor pin does not match: {name}");
        }
    }
    Ok(files)
}

/// A regular file is copied into the freshly owned stage, never linked or
/// moved. Check every existing ancestor for reparse points and hash exactly
/// the bytes written. Any failure leaves the stage unapproved and unselected.
fn copy_stock_vendor(source: &Path, dest: &Path, digest: &str,
    mut cancellation: impl FnMut() -> Result<()>) -> Result<()> {
    cancellation()?;
    for path in source.ancestors().chain(dest.ancestors()) { no_reparse(path)?; }
    ensure!(valid_review_sha(digest), "Invalid compiled Native vendor digest");
    let metadata = fs::symlink_metadata(source)?;
    ensure!(metadata.is_file() && metadata.len() > 0 && metadata.len() <= MAX_MEMBER,
        "Invalid local stock vendor file");
    let mut input = File::open(source)?;
    let parent = dest.parent().context("No staged vendor parent")?;
    fs::create_dir_all(parent)?;
    for path in parent.ancestors() { no_reparse(path)?; }
    cancellation()?;
    let mut output = fs::OpenOptions::new().write(true).create_new(true).open(dest)?;
    let mut count = 0u64;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        cancellation()?;
        let n = input.read(&mut buf)?;
        if n == 0 { break; }
        count = count.checked_add(n as u64).context("Native vendor length overflow")?;
        ensure!(count <= metadata.len(), "Native stock vendor grew while reading");
        hash.update(&buf[..n]);
        output.write_all(&buf[..n])?;
    }
    ensure!(count == metadata.len() && format!("{:x}", hash.finalize()) == digest,
        "Native local stock vendor hash mismatch");
    output.sync_all()?;
    cancellation()?;
    Ok(())
}

/// Recheck the exact stock package and owner before and after hydration. No
/// user-selected SDK paths, activation marker, conversion stores, or stock
/// runtime files are written. The caller retains full installed verification.
fn hydrate_stock_vendors(p: &Paths, own: &Owner, stage: &Path, a: &ApprovedNativeVariant,
    mut cancellation: impl FnMut() -> Result<()>) -> Result<()> {
    let release = compatible(own, a)?;
    if release.delivery != PackageDelivery::LocalStockVendorsV1 { return Ok(()); }
    cancellation()?;
    ensure!(owner(p, &check_package(p)?) == *own && existing_owner(p, own)?,
        "Native stock vendor source package or owner changed");
    for &(name, digest) in VENDORS {
        cancellation()?;
        ensure!(safe_relative(name), "Unsafe compiled stock vendor path");
        copy_stock_vendor(&p.runtime.join(name), &stage.join(name), digest, &mut cancellation)?;
    }
    cancellation()?;
    ensure!(owner(p, &check_package(p)?) == *own && existing_owner(p, own)?,
        "Native stock vendor source package or owner changed during staging");
    Ok(())
}

fn safe_relative(name: &str) -> bool {
    !name.is_empty() && name.split('/').all(|part| {
        !part.is_empty() && part != "." && part != ".."
            && !part.ends_with(['.', ' '])
            && part.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
            && !matches!(part.split('.').next().unwrap_or("").to_ascii_uppercase().as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" |
                "COM6" | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" |
                "LPT6" | "LPT7" | "LPT8" | "LPT9")
    })
}
fn allowed_directory(name: &str, expected: &BTreeMap<&str, &str>) -> bool {
    safe_relative(name) && expected.keys().any(|file| {
        file.strip_prefix(name).is_some_and(|rest| rest.starts_with('/'))
    })
}
fn unpack(
    archive_file: File, output: &Path, a: &ApprovedNativeVariant,
    mut cancellation: impl FnMut() -> Result<()>,
) -> Result<()> {
    let expected = archive_expected_files(a)?;
    let mut zip = ZipArchive::new(archive_file)?;
    ensure!(zip.len() <= expected.len() * 4, "Too many Native archive entries");
    let mut names = BTreeSet::new();
    let mut files = BTreeSet::new();
    let mut expanded = 0u64;
    for i in 0..zip.len() {
        cancellation()?;
        let mut member = zip.by_index(i)?;
        // Require native portable paths, never normalize a hostile path.
        let name = member.name().to_owned();
        ensure!(names.insert(name.trim_end_matches('/').to_ascii_lowercase()), "Duplicate Native ZIP entry");
        let kind = member.unix_mode().unwrap_or(0) & 0o170000;
        if member.is_dir() {
            let dir = name.strip_suffix('/').context("Invalid directory entry")?;
            ensure!(kind == 0 || kind == 0o040000, "Non-directory Native ZIP entry");
            ensure!(allowed_directory(dir, &expected), "Unexpected Native directory {dir}");
            continue;
        }
        ensure!(kind == 0 || kind == 0o100000, "Non-regular Native ZIP entry");
        let hash = expected.get(name.as_str()).context("Unexpected Native ZIP file")?;
        ensure!(safe_relative(&name) && files.insert(name.clone()), "Invalid Native ZIP path");
        let size = member.size();
        expanded = expanded.checked_add(size).context("Native package size overflow")?;
        ensure!(size > 0 && size <= MAX_MEMBER && expanded <= MAX_UNPACKED, "Native package exceeds size limit");
        let path = output.join(&name);
        fs::create_dir_all(path.parent().context("No package parent")?)?;
        let mut dest = fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        let mut h = Sha256::new();
        let mut actual = 0u64;
        let mut buf = [0u8; 64 * 1024];
        loop {
            cancellation()?;
            let n = member.read(&mut buf)?;
            if n == 0 { break; }
            actual = actual.checked_add(n as u64).context("Native file size overflow")?;
            ensure!(actual <= size, "Unexpected Native member expansion");
            h.update(&buf[..n]);
            dest.write_all(&buf[..n])?;
        }
        ensure!(actual == size && format!("{:x}", h.finalize()) == *hash, "Native package file hash mismatch: {name}");
        dest.sync_all()?;
    }
    ensure!(files.len() == expected.len(), "Native package missing required files");
    Ok(())
}

// Exact allowlist also verified on disk for managed variants. The one extra
// file is the receipt written locally after real candidate prewarm.
pub(super) fn validate_installed_files(runtime: &Path, a: &ApprovedNativeVariant) -> Result<()> {
    let files = expected_files(a)?;
    fn walk(root: &Path, at: &Path, files: &BTreeMap<&str, &str>) -> Result<()> {
        no_reparse(at)?;
        for entry in fs::read_dir(at)? {
            let path = entry?.path();
            no_reparse(&path)?;
            let rel = path.strip_prefix(root)?.to_str().context("Non-Unicode Native path")?.replace('\\', "/");
            let info = fs::symlink_metadata(&path)?;
            if info.is_dir() {
                ensure!(allowed_directory(&rel, files), "Unexpected installed Native directory {rel}");
                walk(root, &path, files)?;
            } else {
                ensure!(info.is_file() && (files.contains_key(rel.as_str()) || rel == CACHE_RECEIPT),
                    "Unexpected installed Native file {rel}");
            }
        }
        Ok(())
    }
    walk(runtime, runtime, &files)?;
    // verify_variant_package checks the hash of every expected file. This
    // additional walk rejects unpinned files in any nested directory.
    Ok(())
}

// Cheap last-moment witness; the full captures also hash both manifests
// and stamps and the renderer independently verifies their real contents.
// File metadata is an ordinary concurrent-edit guard, not a signature.
#[derive(Debug, PartialEq, Eq)]
struct FileWitness {
    bytes: u64,
    modified: SystemTime,
}
impl FileWitness {
    fn capture(path: &Path) -> Result<Self> {
        no_reparse(path)?;
        let meta = fs::metadata(path)?;
        ensure!(meta.is_file(), "Unexpected Native store entry type");
        Ok(Self { bytes: meta.len(), modified: meta.modified()? })
    }
}
#[derive(Debug, PartialEq, Eq)]
struct StoreFingerprint {
    name: String,
    generation: u64,
    stamp_sha256: String,
    manifest_sha256: String,
    stamp: FileWitness,
    manifest: FileWitness,
    data: FileWitness,
}
fn store_data_path(dir: &Path, generation: u64) -> PathBuf {
    dir.join(if generation == 0 { "store.data".into() } else { format!("store-{generation}.data") })
}
impl StoreFingerprint {
    fn verify_unchanged_metadata(&self, converted: &Path) -> Result<()> {
        let dir = converted.join(&self.name);
        no_reparse(&dir)?;
        ensure!(FileWitness::capture(&dir.join("complete.stamp"))? == self.stamp
            && FileWitness::capture(&dir.join("store.manifest"))? == self.manifest
            && FileWitness::capture(&store_data_path(&dir, self.generation))? == self.data,
            "Native converted store changed before final selection");
        Ok(())
    }
}
fn fingerprint_store(dir: &Path, name: &str) -> Result<StoreFingerprint> {
    let stamp = dir.join("complete.stamp");
    let manifest = dir.join("store.manifest");
    no_reparse(dir)?;
    let stamp_meta = FileWitness::capture(&stamp)?;
    let manifest_meta = FileWitness::capture(&manifest)?;
    ensure!(stamp_meta.bytes <= 4 * 1024 * 1024, "Oversized conversion stamp");
    let mut header = [0; 64];
    File::open(&manifest)?.read_exact(&mut header)?;
    let (generation, length) = final_manifest(&header, manifest_meta.bytes)?;
    let data_meta = FileWitness::capture(&store_data_path(dir, generation))?;
    ensure!(data_meta.bytes == length, "Native converted store changed");
    let result = StoreFingerprint { name: name.into(), generation, stamp_sha256: sha(&stamp)?,
        manifest_sha256: sha(&manifest)?, stamp: stamp_meta, manifest: manifest_meta, data: data_meta };
    result.verify_unchanged_metadata(dir.parent().context("Native converted store has no parent")?)?;
    Ok(result)
}
fn piece_dir(s: &str) -> bool {
    s == "pieces" || s.strip_prefix("pieces-").is_some_and(|x|
        x.len() == 16 && x.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}
fn piece_stamp(s: &str, rules: &str) -> bool {
    let mut lines = s.lines();
    lines.next() == Some("version rpf9-pieces-6") && lines.next() == Some(rules)
        && lines.next().is_some_and(|line| line == format!("image {BLAKE}"))
        && lines.any(|line| line.starts_with("archive "))
}
/// Use the genuine compiled managed compatibility pins only as stock
/// executable/converter witnesses. This does not select, activate or grant
/// product entitlement to a candidate, and works before initial READY exists.
pub(super) fn reviewed_stock_setup_rules(own:&Owner)->Option<&'static str> {
    let mut rules=APPROVED_NATIVE_VARIANTS.iter().chain(CANDIDATE_TEST_NATIVE_VARIANTS)
        .filter_map(|a|compatible(own,a).ok().map(|r|r.piece_rules_line));
    let first=rules.next()?;
    rules.all(|line|line==first).then_some(first)
}
/// Historical converted-only receipt. The canonical Prepared record is
/// written last and still contains no claim about pipeline/shader warmth.
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
struct SetupConvertedOnlyReceipt<'a> {
    schema_version:u32,
    result:&'static str,
    reason:&'static str,
    stock_enginehook_sha256:&'a str,
    title_image:&'static str,
    reviewed_piece_rules:&'static str,
    pieces_stamp_sha256:&'a str,
    pieces_manifest_sha256:&'a str,
    texture_stamp_sha256:&'a str,
    texture_manifest_sha256:&'a str,
    prepared_record_sha256:String,
    last_pipeline_done:u64,
    last_pipeline_total:u64,
    warm_complete:bool,
}
pub(super) struct SetupConvertedOnly {
    rules:&'static str,
    config_sha256:String,
    settings_sha256:String,
    pieces:StoreFingerprint,
    texture:StoreFingerprint,
    progress:(u64,u64),
}
impl SetupConvertedOnly {
    pub(super) fn capture(p:&Paths,own:&Owner,ready:&Prepared,progress:(u64,u64))->Result<Self> {
        let rules=reviewed_stock_setup_rules(own).context("Stock setup skip has no exact reviewed converter/runtime pin")?;
        ensure!(progress.1>0&&progress.0<=progress.1,"Invalid optional-pipeline progress");
        ensure!(existing_owner(p,own)?&&marker(p)?.is_none()
            &&ready.owner==*own&&completed_prepared_record(p,own)?==*ready,
            "Native setup ownership or completed texture store changed");
        for path in [&p.root,&p.data,&p.cache,&p.converted()] { no_reparse(path)?; }
        let config=read_small(&p.config,1024*1024)?;
        ensure!(std::str::from_utf8(&config)?==config_text(p)?,
            "Native setup configuration changed");
        let settings=read_small(&p.data.join("enginehook-settings.ini"),1024*1024)?;
        ObservedSettings::parse(std::str::from_utf8(&settings)?)?.require_stock_safe()?;
        let config_sha256=format!("{:x}",Sha256::digest(&config));
        let settings_sha256=format!("{:x}",Sha256::digest(&settings));
        let texture=fingerprint_store(&p.converted().join(&ready.asset_dir),&ready.asset_dir)?;
        ensure!(texture.stamp_sha256==ready.stamp_sha256,"Converted texture stamp changed");
        let mut pieces=Vec::new();
        for entry in fs::read_dir(p.converted())? {
            let entry=entry?;
            let Some(name)=entry.file_name().to_str().map(str::to_owned) else{continue;};
            if !piece_dir(&name){continue;}
            let stamp=entry.path().join("complete.stamp");
            no_reparse(&entry.path())?;
            no_reparse(&stamp)?;
            if !stamp.try_exists()?{continue;}
            let text=String::from_utf8(read_small(&stamp,4*1024*1024)?)?;
            if piece_stamp(&text,rules){pieces.push(fingerprint_store(&entry.path(),&name)?);}
        }
        ensure!(pieces.len()==1,"No unique complete Native piece store matches the reviewed converter rules");
        let proof=Self{rules,config_sha256,settings_sha256,pieces:pieces.pop().expect("one matched store"),texture,progress};
        proof.verify(p,own,ready)?;
        Ok(proof)
    }
    fn verify(&self,p:&Paths,own:&Owner,ready:&Prepared)->Result<()> {
        ensure!(existing_owner(p,own)?&&marker(p)?.is_none()
            &&reviewed_stock_setup_rules(own)==Some(self.rules)
            &&completed_prepared_record(p,own)?==*ready,
            "Converted Native setup inputs changed before final readiness");
        for path in [&p.root,&p.data,&p.cache,&p.converted()] { no_reparse(path)?; }
        ensure!(format!("{:x}",Sha256::digest(read_small(&p.config,1024*1024)?))==self.config_sha256
            &&format!("{:x}",Sha256::digest(read_small(&p.data.join("enginehook-settings.ini"),1024*1024)?))==self.settings_sha256,
            "Native setup configuration or settings changed before final readiness");
        self.texture.verify_unchanged_metadata(&p.converted())?;
        self.pieces.verify_unchanged_metadata(&p.converted())?;
        Ok(())
    }
    pub(super) fn finish(&self,p:&Paths,own:&Owner,ready:&Prepared)->Result<()> {
        self.verify(p,own,ready)?;
        let receipt=SetupConvertedOnlyReceipt{
            schema_version:1,result:"converted-only",reason:"user-skipped-optional-pipelines",
            stock_enginehook_sha256:&own.enginehook_sha256,title_image:BLAKE,
            reviewed_piece_rules:self.rules,
            pieces_stamp_sha256:&self.pieces.stamp_sha256,pieces_manifest_sha256:&self.pieces.manifest_sha256,
            texture_stamp_sha256:&self.texture.stamp_sha256,texture_manifest_sha256:&self.texture.manifest_sha256,
            prepared_record_sha256:format!("{:x}",Sha256::digest(serde_json::to_vec_pretty(ready)?)),
            last_pipeline_done:self.progress.0,last_pipeline_total:self.progress.1,warm_complete:false,
        };
        // Failure here leaves no new readiness record. If READY's atomic
        // write fails, this history alone cannot make the workspace ready.
        write_json(&p.root.join(SETUP_CONVERTED_ONLY),&receipt)?;
        self.verify(p,own,ready)?;
        write_json(&p.root.join(READY),ready)
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum InputPolicy {
    Stock,
    VerifyOnlyOwnedAlias{target:ApprovedNativeVariant,candidate_test:bool},
}
impl InputPolicy{
    fn for_update(target:ApprovedNativeVariant,candidate_test:bool)->Self{
        if target.managed.is_some_and(|release|release.reuse_verify_only_v1){Self::VerifyOnlyOwnedAlias{target,candidate_test}}
        else{Self::Stock}
    }
    fn verify(self,p:&Paths,settings:&str)->Result<Option<super::product_provider::PreparedLocalProvider>>{
        match self{
            Self::Stock=>{ObservedSettings::parse(settings)?.require_stock_safe()?;Ok(None)},
            Self::VerifyOnlyOwnedAlias{target,candidate_test}=>super::product_graphics::require_verify_only_update_settings(p,settings,target,candidate_test),
        }
    }
}
// Configuration and settings are part of the actual prewarm input, not
// just the prepared-data receipt. Hash the exact validated text once.
#[derive(Debug, PartialEq, Eq)]
struct InputIdentity {
    owner: String,
    ready: String,
    settings: String,
    config: String,
    owned_provider:Option<super::product_provider::PreparedLocalProvider>,
}
impl InputIdentity {
    fn capture(p: &Paths,policy:InputPolicy) -> Result<Self> {
        no_reparse(&p.root)?;
        no_reparse(&p.data)?;
        let (owner, ready) = receipt_hashes(p)?;
        let config = String::from_utf8(read_small(&p.config, 1024 * 1024)?)?;
        ensure!(config == config_text(p)?, "Existing isolated Native config differs");
        let settings = String::from_utf8(read_small(&p.data.join("enginehook-settings.ini"), 1024 * 1024)?)?;
        let owned_provider=policy.verify(p,&settings)?;
        let digest = |text: &str| format!("{:x}", Sha256::digest(text.as_bytes()));
        Ok(Self { owner, ready, settings: digest(&settings), config: digest(&config),owned_provider })
    }
}
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Snapshot {
    inputs: InputIdentity,
    texture: StoreFingerprint,
    pieces: StoreFingerprint,
}
impl Snapshot {
    pub(super) fn capture(p: &Paths, own: &Owner, rules: &str) -> Result<Self> {
        Self::capture_with_policy(p,own,rules,InputPolicy::Stock)
    }
    fn capture_with_policy(p:&Paths,own:&Owner,rules:&str,policy:InputPolicy)->Result<Self>{
        ensure!(existing_owner(p, own)? && prepared(p, own), "No verified complete Native data to reuse");
        let inputs = InputIdentity::capture(p,policy)?;
        let r: Prepared = read_json(&p.root.join(READY))?;
        let texture = fingerprint_store(&p.converted().join(&r.asset_dir), &r.asset_dir)?;
        let mut pieces = Vec::new();
        for e in fs::read_dir(p.converted())? {
            let e = e?;
            let Some(name) = e.file_name().to_str().map(str::to_owned) else { continue; };
            if !piece_dir(&name) { continue; }
            let stamp = e.path().join("complete.stamp");
            no_reparse(&e.path())?;
            no_reparse(&stamp)?;
            if !stamp.try_exists()? { continue; }
            ensure!(stamp.metadata()?.len() <= 4 * 1024 * 1024, "Oversized piece stamp");
            if piece_stamp(&fs::read_to_string(&stamp)?, rules) {
                pieces.push(fingerprint_store(&e.path(), &name)?);
            }
        }
        ensure!(pieces.len() == 1, "No unique complete Native piece store matches the reviewed converter rules");
        // The launcher fingerprints both stores' metadata and data size/mtime;
        // actual final-store/payload checks remain the renderer's strict guard.
        let snapshot = Self { inputs, texture, pieces: pieces.pop().unwrap() };
        snapshot.verify_unchanged_inputs_with_policy(p,policy)?;
        Ok(snapshot)
    }

    // A final short transaction must not re-read huge manifests on each
    // atomic replacement retry. The two full captures already checked their
    // hashes. Recheck all small inputs and metadata for the same generations.
    fn verify_unchanged_inputs(&self, p: &Paths) -> Result<()> {
        self.verify_unchanged_inputs_with_policy(p,InputPolicy::Stock)
    }
    fn verify_unchanged_inputs_with_policy(&self,p:&Paths,policy:InputPolicy)->Result<()>{
        ensure!(InputIdentity::capture(p,policy)? == self.inputs,
            "Native owner, readiness, configuration, graphics settings or owned provider identity changed");
        no_reparse(&p.cache)?;
        no_reparse(&p.converted())?;
        self.texture.verify_unchanged_metadata(&p.converted())?;
        self.pieces.verify_unchanged_metadata(&p.converted())?;
        Ok(())
    }
}

// Defined with the renderer worker: this line comes only from its read-only
// title/archive/converted-store verification and completed shader warm.
// Counters/diagnostic fields may be added; these proof fields are mandatory.
pub(super) const REUSE_SENTINEL: &str = "REBORN_PREWARM_REUSE_EXISTING_V1 ";
#[derive(Debug, Deserialize)]
pub(super) struct ReuseProof {
    result: String,
    title_image: String,
    pieces_stamp_sha256: String,
    texture_stamp_sha256: String,
    pieces_manifest_sha256: String,
    texture_manifest_sha256: String,
    piece_conversion_writes: bool,
    texture_conversion_writes: bool,
    warm_complete: bool,
}
impl ReuseProof {
    pub(super) fn verify(&self, snapshot: &Snapshot) -> Result<()> {
        ensure!(self.result == "verified-reused" && self.title_image == BLAKE
            && self.warm_complete && !self.piece_conversion_writes && !self.texture_conversion_writes
            && self.pieces_stamp_sha256 == snapshot.pieces.stamp_sha256
            && self.texture_stamp_sha256 == snapshot.texture.stamp_sha256
            && self.pieces_manifest_sha256 == snapshot.pieces.manifest_sha256
            && self.texture_manifest_sha256 == snapshot.texture.manifest_sha256,
            "Native runtime did not prove read-only reuse of the exact prepared stores");
        Ok(())
    }
}

pub(super) const VERIFY_ONLY_SENTINEL:&str="REBORN_REUSE_EXISTING_VERIFY_ONLY_V1 ";
#[derive(Debug,Deserialize)]
#[serde(deny_unknown_fields)]
struct VerifyOnlyProof {
    result:String,
    title_image:String,
    pieces_stamp_sha256:String,
    texture_stamp_sha256:String,
    pieces_manifest_sha256:String,
    texture_manifest_sha256:String,
    piece_conversion_writes:bool,
    texture_conversion_writes:bool,
    shader_precompile_performed:bool,
    pipeline_prewarm_performed:bool,
    warm_complete:bool,
    review_build_id:String,
    runtime_build:String,
    runtime_commit:String,
}
impl VerifyOnlyProof {
    fn verify(&self,snapshot:&Snapshot,approved:&ApprovedNativeVariant)->Result<()> {
        ensure!(!self.review_build_id.is_empty()&&self.review_build_id==approved.build_marker
            &&self.runtime_build==approved.native_profile.key()
            &&approved.commit.get(..12)==Some(self.runtime_commit.as_str()),
            "Native verify-only report is not from the authenticated exact build identity");
        ensure!(self.result=="verified-existing"&&self.title_image==BLAKE
            &&self.pieces_stamp_sha256==snapshot.pieces.stamp_sha256
            &&self.texture_stamp_sha256==snapshot.texture.stamp_sha256
            &&self.pieces_manifest_sha256==snapshot.pieces.manifest_sha256
            &&self.texture_manifest_sha256==snapshot.texture.manifest_sha256
            &&!self.piece_conversion_writes&&!self.texture_conversion_writes
            &&!self.shader_precompile_performed&&!self.pipeline_prewarm_performed&&!self.warm_complete,
            "Native did not prove exact existing converted stores without shader/pipeline warm");
        Ok(())
    }
}

/// Same ordinary immutable archive/unpack verifier as a download. Copy to
/// owned same-volume staging while hashing; the source is never changed.
fn copy_pinned_local_archive(local:&Path,variants:&Path,release:ManagedRelease,
    cancelled:&mut impl FnMut()->Result<()>)->Result<tempfile::NamedTempFile>{
    ensure!(local.is_absolute(),"Select an absolute local Native candidate archive");
    for p in local.ancestors(){no_reparse(p)?;}
    let metadata=fs::symlink_metadata(local)?;
    ensure!(metadata.is_file()&&metadata.len()==release.archive_bytes,
        "Selected candidate archive size differs from the compiled pin");
    let mut source=File::open(local)?;
    let mut out=Builder::new().prefix("native-local-archive-").tempfile_in(variants)?;
    let mut count=0u64;let mut hash=Sha256::new();let mut buffer=[0u8;128*1024];
    loop{
        cancelled()?;
        let n=source.read(&mut buffer)?;
        if n==0{break;}
        count=count.checked_add(n as u64).context("Candidate archive length overflow")?;
        ensure!(count<=release.archive_bytes,"Selected candidate archive grew while reading");
        hash.update(&buffer[..n]);out.write_all(&buffer[..n])?;
    }
    ensure!(count==release.archive_bytes&&format!("{:x}",hash.finalize()).eq_ignore_ascii_case(release.archive_sha256),
        "Selected candidate archive hash differs from the compiled pin");
    out.as_file().sync_all()?;
    cancelled()?;
    Ok(out)
}

pub(super) struct Migration {
    pub(super) approved: ApprovedNativeVariant,
    pub(super) runtime: PathBuf,
    previous: Option<ActiveNativeVariant>,
    local_archive:Option<PathBuf>,
    candidate_test:bool,
    snapshot: Option<Snapshot>,
    saw_summary: bool,
    reuse_proof: Option<ReuseProof>,
    verify_only_proof:Option<VerifyOnlyProof>,
}
impl Migration {
    pub(super) fn plan(c: &Checked,local_archive:Option<PathBuf>) -> Result<Self> {
        ensure!(update_available(c), "No compatible managed Native update is available; existing data and runtime have been kept");
        let approved = target(launch_variants(c.candidate_test), &c.own.enginehook_sha256)?.context("No managed Native release")?;
        compatible(&c.own, &approved)?;
        let runtime = c.p.root.join("runtime-variants").join(variant_dir_name(&approved)?);
        ensure!(!c.candidate_test||local_archive.is_some()||runtime.try_exists()?,"Select the actual pinned local Native candidate archive; no network download in test scope");
        ensure!(local_archive.is_none()||c.candidate_test,"Local import requires candidate test scope");
        Ok(Self { approved, runtime, previous: marker(&c.p)?, local_archive,candidate_test:c.candidate_test, snapshot: None, saw_summary: false, reuse_proof: None, verify_only_proof:None })
    }
    fn input_policy(&self)->InputPolicy{InputPolicy::for_update(self.approved,self.candidate_test)}
    pub(super) fn require_saved_settings(&self,p:&Paths,settings:&str)->Result<()>{
        self.input_policy().verify(p,settings).map(|_|())
    }
    pub(super) fn stage(&mut self, p: &Paths, own: &Owner, mut cancellation: impl FnMut() -> Result<()>) -> Result<()> {
        let release = compatible(own, &self.approved)?;
        ensure!(marker(p)? == self.previous, "Native selection changed before update");
        self.snapshot = Some(Snapshot::capture_with_policy(p,own,release.piece_rules_line,self.input_policy())?);
        let variants = p.root.join("runtime-variants");
        no_reparse(&variants)?;
        fs::create_dir_all(&variants)?;
        no_reparse(&variants)?;
        no_reparse(&self.runtime)?;
        if self.runtime.try_exists()? {
            // Retained exact package can be reused without public download;
            // never silently accept a different explicitly selected archive.
            if let Some(local)=self.local_archive.as_ref(){
                // Even a retained runtime must preserve the exact workspace
                // reserve for this explicit owned temporary archive copy.
                ensure!(pressure(&p.root)?.free_disk>=RESERVE.saturating_add(release.archive_bytes),
                    "Not enough free disk for the exact local archive while preserving workspace reserve");
                let _verified=copy_pinned_local_archive(local,&variants,release,&mut cancellation)?;
            }
            return self.verify_before_spawn(p, own, &mut cancellation);
        }
        cancellation()?;
        ensure!(pressure(&p.root)?.free_disk >= RESERVE.saturating_add(release.archive_bytes).saturating_add(MAX_UNPACKED),
            "Not enough free disk for the Native package while preserving workspace reserve");
        let archive = if let Some(local)=self.local_archive.as_ref(){
            copy_pinned_local_archive(local,&variants,release,&mut cancellation)?
        }else{
            crate::updater::download_native_package(release.tag, stock_asset(release.stock_sha256).context("Unreviewed stock asset")?, release.archive_sha256,
                release.archive_bytes, &variants, &mut cancellation)?
        };
        let stage = Builder::new().prefix("native-incoming-").tempdir_in(&variants)?;
        unpack(archive.reopen()?, stage.path(), &self.approved, &mut cancellation)?;
        hydrate_stock_vendors(p, own, stage.path(), &self.approved, &mut cancellation)?;
        verify_variant_package(stage.path(), own, &self.approved)?;
        validate_installed_files(stage.path(), &self.approved)?;
        cancellation()?;
        ensure!(marker(p)? == self.previous, "Native selection changed during update");
        // On Windows rename fails for an existing destination. Never replace
        // an existing runtime, which may be a retained rollback target.
        ensure!(!self.runtime.try_exists()?, "Native runtime appeared during staging");
        fs::rename(stage.path(), &self.runtime)?;
        self.verify_before_spawn(p, own, &mut cancellation)
    }
    // Downloads/unpack can take minutes. Never start a child against a
    // different workspace/config/settings than the one originally checked.
    fn verify_before_spawn(&self, p: &Paths, own: &Owner,
        mut cancelled: impl FnMut() -> Result<()>) -> Result<()> {
        cancelled()?;
        let snapshot = self.snapshot.as_ref().context("Native update was not staged")?;
        let release = compatible(own, &self.approved)?;
        ensure!(marker(p)? == self.previous
            && Snapshot::capture_with_policy(p,own,release.piece_rules_line,self.input_policy())? == *snapshot,
            "Native selection, converted data or settings/configuration changed during staging; update not started");
        cancelled()?;
        // Check installed candidate bytes after the full store check as well.
        // A damaged retained artifact is not overwritten automatically.
        verify_variant_package(&self.runtime, own, &self.approved)
            .context("Retained or staged Native runtime failed exact package verification; not overwritten")?;
        validate_installed_files(&self.runtime, &self.approved)?;
        ensure!(marker(p)? == self.previous, "Native selection changed before candidate launch");
        snapshot.verify_unchanged_inputs_with_policy(p,self.input_policy())?;
        cancelled()?;
        Ok(())
    }
    pub(super) fn verify_only(&self)->bool{
        self.approved.managed.is_some_and(|release|release.reuse_verify_only_v1)
    }
    pub(super) fn consume_output(&mut self, line: &str) -> Result<()> {
        if let Some(json)=line.strip_prefix(VERIFY_ONLY_SENTINEL){
            ensure!(self.verify_only()&&!self.saw_summary&&self.reuse_proof.is_none()
                &&self.verify_only_proof.is_none()&&json.len()<=16384,
                "Unexpected, duplicate or oversized Native verify-only report");
            let proof:VerifyOnlyProof=serde_json::from_str(json).context("Invalid Native verify-only report")?;
            proof.verify(self.snapshot.as_ref().context("Native update was not staged")?,&self.approved)?;
            self.verify_only_proof=Some(proof);
            return Ok(());
        }
        ensure!(!line.starts_with("REBORN_REUSE_EXISTING_VERIFY_ONLY_"),"Unknown Native verify-only report version");
        // The exact V1 runtime emits its ordinary completed warm summary
        // once, then the genuine strict-reuse proof. A report without that
        // prior completion or a second summary is a refusal, not readiness.
        if prewarm_done(line) {
            ensure!(!self.verify_only() && self.snapshot.is_some() && !self.saw_summary && self.reuse_proof.is_none(),
                "Unexpected or duplicate Native managed warm completion");
            self.saw_summary = true;
            return Ok(());
        }
        let Some(json) = line.strip_prefix(REUSE_SENTINEL) else { return Ok(()); };
        ensure!(!self.verify_only() && self.saw_summary && self.reuse_proof.is_none() && json.len() <= 16384,
            "Unexpected, duplicate or oversized Native read-only reuse report");
        let proof: ReuseProof = serde_json::from_str(json).context("Invalid Native read-only reuse report")?;
        let snapshot = self.snapshot.as_ref().context("Native update was not staged")?;
        proof.verify(snapshot)?;
        self.reuse_proof = Some(proof);
        Ok(())
    }
    pub(super) fn activate(&self, p: &Paths, own: &Owner,
        mut cancelled: impl FnMut() -> Result<()>, seal_activation: impl FnOnce() -> Result<()>) -> Result<()> {
        let snap = self.snapshot.as_ref().context("Native update was not staged")?;
        let release = compatible(own, &self.approved)?;
        if release.reuse_verify_only_v1{
            ensure!(!self.saw_summary&&self.reuse_proof.is_none(),"Verify-only run reported an unexpected warm completion");
            self.verify_only_proof.as_ref().context("Missing actual Native verify-only store report")?.verify(snap,&self.approved)?;
        }else{
            ensure!(self.saw_summary&&self.verify_only_proof.is_none(),"Missing preceding actual Native warm completion summary");
            self.reuse_proof.as_ref().context("Missing actual Native read-only reuse completion report")?.verify(snap)?;
        }
        ensure!(Snapshot::capture_with_policy(p,own,release.piece_rules_line,self.input_policy())? == *snap,
            "Original Native converted store, configuration or settings changed; update not activated");
        cancelled()?;
        ensure!(marker(p)? == self.previous, "Native selection changed during candidate preparation");
        verify_variant_package(&self.runtime, own, &self.approved)?;
        validate_installed_files(&self.runtime, &self.approved)?;
        let request = request_for(&self.approved);
        // Written only after the real owned process success and exact
        // protocol-specific report, never supplied by the ZIP. Verify-only
        // certifies reusable converted stores, NOT warmed shader pipelines.
        let proof = VerifiedVariantCache { schema_version: 3, commit: self.approved.commit.into(),
            artifact_sha256: self.approved.sha256.into(), native_profile: self.approved.native_profile,
            package_receipt_sha256: self.approved.package_receipt_sha256.into(),
            stock_owner_sha256: snap.inputs.owner.clone(), stock_ready_sha256: snap.inputs.ready.clone(), cache_proof_completed: true,
            proof_kind:Some(if release.reuse_verify_only_v1{NativeCacheProofKind::VerifiedOnly}else{NativeCacheProofKind::Warmed}),
            warm_complete:Some(!release.reuse_verify_only_v1) };
        write_json(&self.runtime.join(CACHE_RECEIPT), &proof)?;
        verify_variant_selection(p, own, &self.approved)?;
        // Write rollback record first; it is applicable only when the new
        // marker is installed. On failure the old marker is still authoritative.
        let rollback_dir = p.root.join(ROLLBACK_DIR);
        no_reparse(&rollback_dir)?;
        fs::create_dir_all(&rollback_dir)?;
        no_reparse(&rollback_dir)?;
        write_json(&rollback_dir.join(format!("{}.json", variant_dir_name(&self.approved)?)),
            &Previous { schema_version: 1, activated: request.clone(),
            previous: self.previous.clone(), stock_owner_sha256: snap.inputs.owner.clone(), stock_ready_sha256: snap.inputs.ready.clone() })?;
        let active = p.root.join(ACTIVE_VARIANT);
        no_reparse(&active)?;
        let stage = crate::settings::stage_write(&active, &serde_json::to_vec_pretty(&request)?)?;
        cancelled()?;
        ensure!(marker(p)? == self.previous, "Native selection changed before activation");
        snap.verify_unchanged_inputs_with_policy(p,self.input_policy())?;
        cancelled()?;
        // Stage and hash first; the runner atomically refuses late Stop only
        // once the tiny final marker transaction begins. Each persist retry
        // must recheck the currently selected marker before replacing it.
        seal_activation()?;
        crate::settings::persist_staged(stage, &active, || {
            ensure!(marker(p)? == self.previous, "Native selection changed during activation");
            snap.verify_unchanged_inputs_with_policy(p,self.input_policy())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_paths_reject_traversal_aliases_and_windows_devices() {
        for bad in ["", "../enginehook.exe", "/enginehook.exe", "D3D12\\D3D12Core.dll",
            "D3D12//D3D12Core.dll", "D3D12/./D3D12Core.dll", "NUL.txt", "COM1",
            "enginehook.exe.", "enginehook.exe ", "D3D12:D3D12Core.dll", "C:/file", "a\0b"] {
            assert!(!safe_relative(bad), "{bad:?}");
        }
        for good in ["enginehook.exe", "D3D12/D3D12Core.dll", "licenses/EngineHook/LICENSE"] {
            assert!(safe_relative(good), "{good:?}");
        }
    }
    #[test]
    fn only_reviewed_piece_format_title_and_rules_match() {
        let rules = "cpu-stores 01,02 facts-stores 03";
        let text = format!("version rpf9-pieces-6\n{rules}\nimage {BLAKE}\narchive 0123456789abcdef a.rpf\n");
        assert!(piece_stamp(&text, rules));
        assert!(!piece_stamp(&text, "cpu-stores 01 facts-stores 03"));
        assert!(!piece_stamp(&text.replace("rpf9-pieces-6", "rpf9-pieces-5"), rules));
        assert!(!piece_stamp(&text.replace(BLAKE, "wrong-title"), rules));
        assert!(piece_dir("pieces-1234567890abcdef"));
        assert!(!piece_dir("pieces-1234567890abcde/"));
    }
    fn fixture_pin() -> ApprovedNativeVariant {
        const X: &str = "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881";
        ApprovedNativeVariant {
            activation_scheme:variant_revision::Scheme::Legacy2,
            commit: "0123456789abcdef0123456789abcdef01234567",
            source_tree: "0123456789abcdef0123456789abcdef01234567",
            sha256: X, native_profile: NativeBuildProfile::Release,
            build_marker: "test", build_receipt_sha256: X,
            package_receipt_sha256: X, vendor_manifest_sha256: X,
            vendor_files: &[], heap_headroom: false, dropped_headroom: false,
            ram_scratch: false, managed: None, managed_latest: false,
        }
    }
    fn local_stock_fixture() -> ApprovedNativeVariant {
        const MEMBERS: &[(&str, &str)] = &[
            VENDORS[0], VENDORS[1], VENDORS[2], VENDORS[3], VENDORS[4], VENDORS[5],
            ("licenses/Microsoft/Agility-SDK.txt", "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881"),
            ("own-menu/VISE/reborn-native-menu.manifest", "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881"),
        ];
        let mut pin = fixture_pin();
        pin.activation_scheme = variant_revision::Scheme::Package3;
        pin.vendor_files = MEMBERS;
        pin.managed = Some(ManagedRelease {
            delivery: PackageDelivery::LocalStockVendorsV1, tag: "fixture-only", archive_sha256: pin.sha256,
            archive_bytes: 1, stock_sha256: pin.sha256, conversion_contract: CONVERSION_CONTRACT,
            piece_rules_line: "fixture", prewarm_reuse_existing_v1: false, reuse_verify_only_v1: true,
            prewarm_full_known_v1: None,
        });
        pin
    }

    #[test]
    fn local_stock_archive_omits_only_six_identical_pinned_dlls() {
        let pin = local_stock_fixture();
        let installed = expected_files(&pin).unwrap();
        let archive = archive_expected_files(&pin).unwrap();
        assert_eq!(installed.len() - archive.len(), 6);
        for &(name, digest) in VENDORS {
            assert_eq!(installed.get(name), Some(&digest));
            assert!(!archive.contains_key(name));
        }
        assert!(archive.contains_key("licenses/Microsoft/Agility-SDK.txt"));
        assert!(archive.contains_key("own-menu/VISE/reborn-native-menu.manifest"));
        let mut old = pin;
        old.managed.as_mut().unwrap().delivery = PackageDelivery::FullArchive;
        assert_eq!(archive_expected_files(&old).unwrap(), installed);
        let mut wrong = pin;
        wrong.vendor_files = &[];
        assert!(archive_expected_files(&wrong).is_err());
        const WRONG: &[(&str, &str)] = &[
            (VENDORS[0].0, "2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881"),
            VENDORS[1], VENDORS[2], VENDORS[3], VENDORS[4], VENDORS[5],
        ];
        wrong.vendor_files = WRONG;
        assert!(archive_expected_files(&wrong).is_err());
        wrong = pin;
        wrong.activation_scheme = variant_revision::Scheme::Legacy2;
        assert!(archive_expected_files(&wrong).is_err());
    }

    #[test]
    fn local_stock_zip_refuses_bundled_vendor_or_missing_nonvendor() {
        use zip::{ZipWriter, write::SimpleFileOptions};
        let pin = local_stock_fixture();
        let names: Vec<_> = archive_expected_files(&pin).unwrap().into_keys().collect();
        for mode in ["valid", "extra-vendor", "missing"] {
            let archive = tempfile::NamedTempFile::new().unwrap();
            let mut writer = ZipWriter::new(archive.reopen().unwrap());
            for (i, name) in names.iter().enumerate() {
                if mode == "missing" && i == 0 { continue; }
                writer.start_file(*name, SimpleFileOptions::default()).unwrap();
                writer.write_all(b"x").unwrap();
            }
            if mode == "extra-vendor" {
                writer.start_file(VENDORS[0].0, SimpleFileOptions::default()).unwrap();
                writer.write_all(b"x").unwrap();
            }
            writer.finish().unwrap();
            let output = tempfile::tempdir().unwrap();
            assert_eq!(unpack(archive.reopen().unwrap(), output.path(), &pin, || Ok(())).is_ok(), mode == "valid");
        }
    }

    #[test]
    fn local_vendor_copy_hashes_bytes_never_overwrites_and_preserves_source() {
        let tmp = tempfile::tempdir().unwrap();
        let source = tmp.path().join("stock.dll");
        fs::write(&source, b"x").unwrap();
        let dest = tmp.path().join("stage").join("copy.dll");
        let digest = fixture_pin().sha256;
        assert!(copy_stock_vendor(&source, &dest, digest, || Ok(())).is_ok());
        assert_eq!(fs::read(&source).unwrap(), b"x");
        assert_eq!(fs::read(&dest).unwrap(), b"x");
        assert!(copy_stock_vendor(&source, &dest, digest, || Ok(())).is_err());
        let bad = tmp.path().join("stage").join("bad.dll");
        fs::write(&source, b"y").unwrap();
        assert!(copy_stock_vendor(&source, &bad, digest, || Ok(())).is_err());
        assert_eq!(fs::read(&source).unwrap(), b"y");
        let cancel = tmp.path().join("stage").join("cancel.dll");
        assert!(copy_stock_vendor(&source, &cancel, digest, || anyhow::bail!("cancelled")).is_err());
    }

    #[test]
    fn same_host_package_revision_markers_are_distinct_and_cached_rollback_paths_do_not_alias(){
        let mut old=fixture_pin();
        old.managed=Some(ManagedRelease{delivery:PackageDelivery::FullArchive,tag:"fixture-only",archive_sha256:old.sha256,archive_bytes:1,
            stock_sha256:old.sha256,conversion_contract:CONVERSION_CONTRACT,piece_rules_line:"fixture",
            prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None});
        let mut new=old;
        new.activation_scheme=variant_revision::Scheme::Package3;
        new.package_receipt_sha256="1111111111111111111111111111111111111111111111111111111111111111";
        let legacy=request_for(&old);let qualified=request_for(&new);
        assert_eq!(legacy.schema_version,2);assert!(legacy.package_receipt_sha256.is_none());
        assert_eq!(qualified.schema_version,3);
        assert_eq!(qualified.package_receipt_sha256.as_deref(),Some(new.package_receipt_sha256));
        assert_ne!(variant_dir_name(&old).unwrap(),variant_dir_name(&new).unwrap());
        assert_eq!(approved_native_variant(&legacy,&[old,new]).unwrap(),old);
        assert_eq!(approved_native_variant(&qualified,&[old,new]).unwrap(),new);
        let read_legacy:ActiveNativeVariant=serde_json::from_value(serde_json::to_value(&legacy).unwrap()).unwrap();
        assert_eq!(read_legacy,legacy);
        let read_qualified:ActiveNativeVariant=serde_json::from_value(serde_json::to_value(&qualified).unwrap()).unwrap();
        assert_eq!(read_qualified,qualified);
        let mut wrong=qualified.clone();wrong.package_receipt_sha256=Some(old.package_receipt_sha256.into());
        assert!(approved_native_variant(&wrong,&[old,new]).is_err());
        wrong.schema_version=2;assert!(approved_native_variant(&wrong,&[old,new]).is_err());
        assert!(approved_native_variant(&qualified,&[old]).is_err());
    }
    #[test]
    fn package_fixture_rejects_extra_missing_duplicate_and_hash_mismatch() {
        use zip::{ZipWriter, write::SimpleFileOptions};
        let pin = fixture_pin();
        let names: Vec<_> = expected_files(&pin).unwrap().into_keys().collect();
        for mode in ["valid", "extra", "missing", "duplicate", "wrong-hash", "cache-receipt", "cancelled"] {
            let archive = tempfile::NamedTempFile::new().unwrap();
            let mut writer = ZipWriter::new(archive.reopen().unwrap());
            for (i, name) in names.iter().enumerate() {
                if mode == "missing" && i == 0 { continue; }
                writer.start_file(*name, SimpleFileOptions::default()).unwrap();
                writer.write_all(if mode == "wrong-hash" && i == 0 { b"y" } else { b"x" }).unwrap();
            }
            if mode == "extra" || mode == "cache-receipt" {
                let name = if mode == "extra" { "unreviewed.dll" } else { CACHE_RECEIPT };
                writer.start_file(name, SimpleFileOptions::default()).unwrap();
                writer.write_all(b"x").unwrap();
            }
            if mode == "duplicate" {
                // Windows aliases are duplicates even if ZIP names are case-sensitive.
                writer.start_file("ENGINEHOOK.EXE", SimpleFileOptions::default()).unwrap();
                writer.write_all(b"x").unwrap();
            }
            writer.finish().unwrap();
            let output = tempfile::tempdir().unwrap();
            let result = unpack(archive.reopen().unwrap(), output.path(), &pin, || {
                ensure!(mode != "cancelled", "fixture cancelled");
                Ok(())
            });
            assert_eq!(result.is_ok(), mode == "valid", "{mode}: {result:?}");
        }
    }
    fn fixture_snapshot() -> Snapshot {
        let meta = || FileWitness { bytes: 1, modified: std::time::UNIX_EPOCH };
        let fixture = |name: &str| StoreFingerprint { name: name.into(),generation:0,
            stamp_sha256: format!("{name}-stamp"), manifest_sha256:format!("{name}-manifest"),
            stamp:meta(),manifest:meta(),data:meta() };
        Snapshot { inputs: InputIdentity { owner:"owner".into(), ready:"ready".into(),
            settings:"settings".into(), config:"config".into(),owned_provider:None }, texture:fixture("texture"), pieces:fixture("pieces") }
    }
    #[test]
    fn reuse_report_requires_exact_stores_and_no_conversion_writes() {
        let snapshot = fixture_snapshot();
        let mut report = ReuseProof { result:"verified-reused".into(), title_image:BLAKE.into(),
            pieces_stamp_sha256:"pieces-stamp".into(), texture_stamp_sha256:"texture-stamp".into(),
            pieces_manifest_sha256:"pieces-manifest".into(), texture_manifest_sha256:"texture-manifest".into(),
            piece_conversion_writes:false, texture_conversion_writes:false, warm_complete:true };
        assert!(report.verify(&snapshot).is_ok());
        report.piece_conversion_writes = true;
        assert!(report.verify(&snapshot).is_err());
        report.piece_conversion_writes = false;
        report.texture_manifest_sha256 = "bad".into();
        assert!(report.verify(&snapshot).is_err());
        report.texture_manifest_sha256 = "texture-manifest".into();
        report.warm_complete = false;
        assert!(report.verify(&snapshot).is_err());
    }
    #[test]
    fn managed_reuse_requires_one_preceding_real_summary() {
        // Synthetic parser state only: no runtime child, approved row,
        // filesystem receipt, download, activation or gameplay.
        let mut migration = Migration { approved:fixture_pin(), runtime:PathBuf::new(),
            previous:None, local_archive:None,candidate_test:false, snapshot:Some(fixture_snapshot()),saw_summary:false,reuse_proof:None,verify_only_proof:None };
        let report = format!("{REUSE_SENTINEL}{}", serde_json::json!({
            "result":"verified-reused","title_image":BLAKE,
            "pieces_stamp_sha256":"pieces-stamp","texture_stamp_sha256":"texture-stamp",
            "pieces_manifest_sha256":"pieces-manifest","texture_manifest_sha256":"texture-manifest",
            "piece_conversion_writes":false,"texture_conversion_writes":false,"warm_complete":true
        }));
        let summary = "prewarm        done in 3.0 s (pieces 0.0 s, textures 0.0 s, shaders 1.0 s, pipelines 2.0 s); stores: 0.00 GiB dead, 0.00 GiB reclaimed";
        assert!(migration.consume_output(&report).is_err(), "reuse proof cannot precede summary");
        assert!(migration.consume_output("unrelated ordinary progress").is_ok());
        assert!(!migration.saw_summary && migration.reuse_proof.is_none());
        assert!(migration.consume_output(summary).is_ok());
        assert!(migration.consume_output(summary).is_err(), "only one completion");
        assert!(migration.consume_output(&report).is_ok());
        assert!(migration.reuse_proof.is_some());
        assert!(migration.consume_output(&report).is_err(), "only one proof");
        assert!(migration.consume_output(summary).is_err(), "no summary after proof");
    }
    #[test]
    fn managed_verify_only_never_requires_or_accepts_warm_summary(){
        let mut approved=fixture_pin();
        approved.build_marker="REBORN-NATIVE-BUILD-ID:0123456789ab-20261231180000;";
        approved.managed=Some(ManagedRelease{delivery:PackageDelivery::FullArchive,tag:"fixture",archive_sha256:"fixture",archive_bytes:1,
            stock_sha256:"fixture",conversion_contract:CONVERSION_CONTRACT,piece_rules_line:"fixture",
            prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None});
        let mut migration=Migration{approved,runtime:PathBuf::new(),previous:None,local_archive:None,candidate_test:false,
            snapshot:Some(fixture_snapshot()),saw_summary:false,reuse_proof:None,verify_only_proof:None};
        let body=serde_json::json!({"result":"verified-existing","title_image":BLAKE,
            "pieces_stamp_sha256":"pieces-stamp","texture_stamp_sha256":"texture-stamp",
            "pieces_manifest_sha256":"pieces-manifest","texture_manifest_sha256":"texture-manifest",
            "piece_conversion_writes":false,"texture_conversion_writes":false,
            "shader_precompile_performed":false,"pipeline_prewarm_performed":false,"warm_complete":false,
            "review_build_id":approved.build_marker,"runtime_build":"release","runtime_commit":"0123456789ab"});
        let row=format!("{VERIFY_ONLY_SENTINEL}{body}");
        assert!(migration.consume_output(&row.replace("\"warm_complete\":false","\"warm_complete\":true")).is_err());
        assert!(migration.consume_output(&row.replace("pieces-manifest","different")).is_err());
        assert!(migration.consume_output(&row.replace("0123456789ab","999999999999")).is_err());
        assert!(migration.consume_output(&row.replace("\"pipeline_prewarm_performed\":false","\"pipeline_prewarm_performed\":true")).is_err());
        assert!(migration.consume_output("prewarm        done in 1.0 s (pieces 0.0 s, textures 0.0 s, shaders 0.0 s, pipelines 0.0 s)").is_err());
        assert!(migration.consume_output(&row).is_ok());
        assert!(migration.verify_only_proof.is_some()&&!migration.saw_summary&&migration.reuse_proof.is_none());
        assert!(migration.consume_output(&row).is_err());
        let mut warm=Migration{approved:fixture_pin(),runtime:PathBuf::new(),previous:None,local_archive:None,candidate_test:false,
            snapshot:Some(fixture_snapshot()),saw_summary:false,reuse_proof:None,verify_only_proof:None};
        assert!(warm.consume_output(&row).is_err());
    }
    #[test]
    fn config_and_settings_inputs_are_bound_to_exact_read_content() {
        // Deliberately synthetic files only; not an admitted owner/cache.
        let tmp = tempfile::tempdir().unwrap();
        let p = Paths::new(tmp.path(), &tmp.path().join("title"));
        fs::create_dir_all(&p.data).unwrap();
        fs::write(p.root.join(OWNER), b"fixture-owner").unwrap();
        fs::write(p.root.join(READY), b"fixture-ready").unwrap();
        let cfg = config_text(&p).unwrap();
        fs::write(&p.config, &cfg).unwrap();
        let ini = p.data.join("enginehook-settings.ini");
        let settings = update_settings("", &Options::default()).unwrap();
        fs::write(&ini, &settings).unwrap();
        let first = InputIdentity::capture(&p,InputPolicy::Stock).unwrap();
        fs::write(&ini, format!("{settings}# deliberate fixture edit\n")).unwrap();
        assert_ne!(InputIdentity::capture(&p,InputPolicy::Stock).unwrap(), first);
        fs::write(&ini, &settings).unwrap();
        assert_eq!(InputIdentity::capture(&p,InputPolicy::Stock).unwrap(), first);
        fs::write(&p.config, format!("{cfg}# changed path premise\n")).unwrap();
        assert!(InputIdentity::capture(&p,InputPolicy::Stock).is_err());
        fs::write(&p.config, &cfg).unwrap();
        assert_eq!(InputIdentity::capture(&p,InputPolicy::Stock).unwrap(), first);
    }
    #[test]
    fn exact_generation_metadata_guard_notices_a_replacement() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("pieces");
        fs::create_dir(&dir).unwrap();
        let stamp = dir.join("complete.stamp");
        let manifest = dir.join("store.manifest");
        let data = store_data_path(&dir, 7);
        for f in [&stamp, &manifest, &data] { fs::write(f, b"x").unwrap(); }
        let snap = StoreFingerprint { name:"pieces".into(), generation:7,
            stamp_sha256:sha(&stamp).unwrap(), manifest_sha256:sha(&manifest).unwrap(),
            stamp:FileWitness::capture(&stamp).unwrap(),manifest:FileWitness::capture(&manifest).unwrap(),
            data:FileWitness::capture(&data).unwrap() };
        assert!(snap.verify_unchanged_metadata(tmp.path()).is_ok());
        fs::write(&data, b"changed length").unwrap();
        assert!(snap.verify_unchanged_metadata(tmp.path()).is_err());
    }
    #[test]
    fn verify_only_update_never_accepts_unrelated_or_unprepared_alias(){
        let tmp=tempfile::tempdir().unwrap();let p=Paths::new(tmp.path(),tmp.path());
        let mut target=fixture_pin();
        target.managed=Some(ManagedRelease{delivery:PackageDelivery::FullArchive,tag:"fixture",archive_sha256:"fixture",archive_bytes:1,
            stock_sha256:"fixture",conversion_contract:CONVERSION_CONTRACT,piece_rules_line:"fixture",
            prewarm_reuse_existing_v1:false,reuse_verify_only_v1:true,prewarm_full_known_v1:None});
        let stock="internal_resolution = 1440p\nupscaler = fsr\nrender_scale = 100\nconversion_threads = 1\nhdr = off\n";
        let policy=InputPolicy::for_update(target,true);
        assert_eq!(policy.verify(&p,stock).unwrap(),None);
        let external=format!("{stock}fsr4_dll_dir = \"/outside/unverified\"\n");
        assert!(InputPolicy::Stock.verify(&p,&external).is_err());assert!(policy.verify(&p,&external).is_err());
        let local=p.root.join("local-providers").join("distinct-sr-v2-extended").join("sr");
        let exact_but_missing=format!("{stock}fsr4_dll_dir = \"{}\"\n",local.to_string_lossy().replace('\\',"/"));
        assert_eq!(super::super::product_graphics::configured_owned_quality(&p,&exact_but_missing),Some(super::super::product_graphics::ProductQuality::Dlaa));
        let saved_custom=exact_but_missing.replace("render_scale = 100","render_scale = 77");
        assert_eq!(super::super::product_graphics::configured_owned_quality(&p,&saved_custom),Some(super::super::product_graphics::ProductQuality::QualityCustom77));
        assert!(policy.verify(&p,&saved_custom).is_err(),"saved 77-percent alias without actual files is not approval");
        assert!(policy.verify(&p,&exact_but_missing).is_err(),"path recognition without actual local files is not approval");
        assert!(InputPolicy::Stock.verify(&p,&exact_but_missing).is_err());
        assert!(matches!(InputPolicy::for_update(fixture_pin(),false),InputPolicy::Stock));
    }
    fn stock_variant(stock: &'static str, package: &'static str, archive: &'static str) -> ApprovedNativeVariant {
        let mut pin = fixture_pin();
        pin.activation_scheme = variant_revision::Scheme::Package3;
        pin.package_receipt_sha256 = package;
        pin.managed_latest = true;
        pin.managed = Some(ManagedRelease {
            delivery: PackageDelivery::FullArchive, tag: "fixture-only", archive_sha256: archive,
            archive_bytes: 1, stock_sha256: stock, conversion_contract: CONVERSION_CONTRACT,
            piece_rules_line: "cpu-stores 01 facts-stores 02",
            prewarm_reuse_existing_v1: false, reuse_verify_only_v1: true, prewarm_full_known_v1: None,
        });
        pin
    }
    #[test]
    fn one_latest_per_actual_stock_never_selects_cross_stock() {
        let old = stock_variant(LEGACY_BASE_HOST_SHA, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let fresh = stock_variant(BASE_HOST_SHA, "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd");
        assert_eq!(old.sha256, fresh.sha256, "same Native host, different stock-bound package receipts");
        assert_eq!(target(&[old, fresh], LEGACY_BASE_HOST_SHA).unwrap(), Some(old));
        assert_eq!(target(&[old, fresh], BASE_HOST_SHA).unwrap(), Some(fresh));
        assert!(target(&[fresh], LEGACY_BASE_HOST_SHA).unwrap().is_none());
        assert!(target(&[old], BASE_HOST_SHA).unwrap().is_none());
        assert!(target(&[old, fresh], "unknown").is_err());
        assert_ne!(stock_asset(LEGACY_BASE_HOST_SHA), stock_asset(BASE_HOST_SHA));
        let owner = Owner { schema_version: 1, source_commit: PIN.into(),
            enginehook_sha256: LEGACY_BASE_HOST_SHA.into(), game_dir: std::path::PathBuf::from("fixture"),
            title_sha256: SHA.into() };
        assert!(compatible(&owner, &old).is_ok());
        assert!(compatible(&owner, &fresh).is_err());
        let neutral_owner = Owner { enginehook_sha256: BASE_HOST_SHA.into(), ..owner };
        assert!(compatible(&neutral_owner, &fresh).is_ok());
        assert!(compatible(&neutral_owner, &old).is_err());
    }
    #[test]
    fn same_stock_duplicate_and_cross_stock_receipt_alias_refused() {
        let old = stock_variant(LEGACY_BASE_HOST_SHA, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let duplicate = stock_variant(LEGACY_BASE_HOST_SHA, "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd");
        assert!(target(&[old, duplicate], LEGACY_BASE_HOST_SHA).is_err());
        let cross = stock_variant(BASE_HOST_SHA, old.package_receipt_sha256, duplicate.managed.unwrap().archive_sha256);
        assert!(target(&[old, cross], BASE_HOST_SHA).is_err());
        let cross_archive = stock_variant(BASE_HOST_SHA, duplicate.package_receipt_sha256, old.managed.unwrap().archive_sha256);
        assert!(target(&[old, cross_archive], BASE_HOST_SHA).is_err());
    }
    #[test]
    fn no_managed_runtime_without_real_compiled_pin() {
        assert!(target(&[], LEGACY_BASE_HOST_SHA).unwrap().is_none());
        assert!(target(&[], BASE_HOST_SHA).unwrap().is_none());
        assert!(target(&[], "unreviewed").is_err());
        assert!(target(APPROVED_NATIVE_VARIANTS, LEGACY_BASE_HOST_SHA).is_ok());
        assert!(target(APPROVED_NATIVE_VARIANTS, BASE_HOST_SHA).is_ok());
    }
}
