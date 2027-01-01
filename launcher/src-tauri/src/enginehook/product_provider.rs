//! Read-only verification of a user-local, licensed distinct-provider stage.
//! This is actual byte/closure validation, not GPU or product approval.
//! The old private setup, arbitrary external DLL paths and private receipts
//! are deliberately not accepted. No vendor bytes are embedded.
use super::{Paths, no_reparse, valid_review_sha};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::Read, path::{Path, PathBuf}};

#[path="product_provider_prebuilt.rs"]
pub(super) mod prebuilt;
const MANIFEST: &[u8] = include_bytes!("../../native-product-provider/recipe-manifest.json");
pub(super) const HISTORICAL_BASE_DIR:&str="distinct-sr-v1";
const HISTORICAL_BASE_MANIFEST:&[u8]=include_bytes!("../../native-product-provider/legacy-base-recipe-manifest.json");
const HISTORICAL_BASE_SHA:&str="89C7CD5A418D74ED56168521A247AC1F73785ADDD8E381BCC4DE8BEF210D3105";
const HISTORICAL_BASE_ID:&str="distinct-sr-v1-30cb";
const MANIFEST_SHA: &str = "5AD85DB92825040651BE08EEBF49CF75A441F5C5775530D8A22A39B63E7591A1";
const EXTENDED_MANIFEST:&[u8]=include_bytes!("../../native-product-provider/extended-recipe-manifest.json");
pub(super) const EXTENDED_MANIFEST_SHA:&str="1E131161B1DABC6F3A02D5D73FE55F86E3C8EA738EBE8235AF435BDAB3A6FBAE";
pub(super) const EXTENDED_DYNAMIC_MANIFEST_SHA:&str="DE6AFBB7CC2F0D123E30C472F97F946A4A067480111BF34FCF12408D5C4E8577";
pub(super) const EXTENDED_DYNAMIC_DIR:&str="distinct-sr-v2-extended-dynamic-d19541";
const EXTENDED_DYNAMIC_MANIFEST:&[u8]=include_bytes!("../../native-product-provider/extended-dynamic-recipe-manifest.json");
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum ProviderFamily{Base,Extended}
impl ProviderFamily{
    pub(super) fn dir(self)->&'static str{match self{Self::Base=>"distinct-sr-v1-0663ff",Self::Extended=>"distinct-sr-v2-extended"}}
    fn recipe_id(self)->&'static str{match self{Self::Base=>"distinct-sr-v1-0663ff",Self::Extended=>"distinct-sr-v2-extended-6a289"}}
    fn manifest(self)->(&'static [u8],&'static str){match self{Self::Base=>(MANIFEST,MANIFEST_SHA),Self::Extended=>(EXTENDED_MANIFEST,EXTENDED_MANIFEST_SHA)}}
}

#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct SourcePin { path: String, bytes: u64, sha256: String }
#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct SdkPin { family: String, path: String, bytes: u64, sha256: String }
#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct BinaryPin {
    name: String, bytes: u64, sha256: String,
    #[serde(default)] blake3: Option<String>,
    #[serde(default)] publisher: Option<String>,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct Manifest {
    schema_version: u32, recipe_id: String, source_only: bool, local_use_only: bool,
    nvidia_commit: String, amd_commit: String, nvidia_license_url: String,
    amd_license_url: String, nvidia_license_sha256: String,
    recipe_files: Vec<SourcePin>, sdk_inputs: Vec<SdkPin>,
    reviewed_wrapper: BinaryPin, sr_effect: BinaryPin, model: BinaryPin,
    fg_loader: BinaryPin, fg_effect: BinaryPin, expected_exports: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct Consent {
    schema_version:u32, recipe_sha256:String, recipe_id:String,
    nvidia_commit:String, amd_commit:String, nvidia_license_sha256:String,
    nvidia_license_url:String, amd_license_url:String,
    user_attested:bool, local_use_only:bool, may_redistribute:bool,
}
#[derive(Deserialize)]
#[serde(rename_all="camelCase", deny_unknown_fields)]
struct Receipt {
    schema_version:u32, recipe_sha256:String, recipe_id:String, consent_sha256:String,
    wrapper_sha256:String, wrapper_blake3:String, wrapper_bytes:u64,
    effect_sha256:String, effect_blake3:String, effect_bytes:u64,
    model_sha256:String, model_bytes:u64, fg_installed:bool,
    fg_loader_sha256:Option<String>, fg_effect_sha256:Option<String>,
}

/// Deliberately no GPU/approval fields in the accepted receipt. Prepared
/// means only exact input/closure verification and user-local attestation.
#[derive(Debug, Serialize)]
#[serde(rename_all="camelCase")]
pub(super) struct LocalProviderStatus {
    state: &'static str,
    detail: String,
    sr_files_verified: bool,
    fg_files_verified: bool,
    gpu_capability_verified: bool,
    product_approved: bool,
    pub(super) alias_needs_apply: bool,
}
impl LocalProviderStatus {
    fn make(state:&'static str,detail:impl Into<String>,sr:bool,fg:bool)->Self {
        Self { state,detail:detail.into(),sr_files_verified:sr,fg_files_verified:fg,
            gpu_capability_verified:false,product_approved:false,alias_needs_apply:false }
    }
}

fn digest(bytes:&[u8])->String { format!("{:X}",Sha256::digest(bytes)) }
fn eq_sha(a:&str,b:&str)->bool { valid_review_sha(a)&&a.eq_ignore_ascii_case(b) }

fn safe_relative(path:&str)->bool {
    !path.is_empty() && path.split('/').all(|part|{
        !part.is_empty()&&!matches!(part,"."|"..")&&!part.ends_with('.')
            &&part.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))
            &&!["CON","PRN","AUX","NUL","COM1","COM2","COM3","COM4","COM5","COM6","COM7","COM8","COM9",
                 "LPT1","LPT2","LPT3","LPT4","LPT5","LPT6","LPT7","LPT8","LPT9"]
                .contains(&part.split('.').next().unwrap_or("").to_ascii_uppercase().as_str())
    })
}

fn ordinary_dir(path:&Path)->Result<()> {
    no_reparse(path)?;
    ensure!(fs::symlink_metadata(path)?.is_dir(),"Expected ordinary local provider directory");
    Ok(())
}

fn checked_path(root:&Path,relative:&str)->Result<PathBuf> {
    ensure!(safe_relative(relative),"Unsafe local provider relative path");
    let path=root.join(relative);
    for ancestor in path.ancestors().take_while(|a|a.starts_with(root)) {
        no_reparse(ancestor)?;
    }
    Ok(path)
}

fn read_small(root:&Path,relative:&str,limit:u64)->Result<Vec<u8>> {
    let path=checked_path(root,relative)?;
    let file=fs::File::open(&path)?;
    let metadata=file.metadata()?;
    ensure!(metadata.is_file()&&metadata.len()<=limit,"Unexpected local provider receipt length");
    let mut bytes=Vec::new();file.take(limit+1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==metadata.len(),"Local provider receipt changed while read");
    no_reparse(&path)?;
    Ok(bytes)
}

pub(super) fn verify_file(root:&Path,relative:&str,size:u64,expected:&str)->Result<()> {
    ensure!(size>0&&size<=256*1024*1024&&valid_review_sha(expected),"Invalid compile-pinned local provider file");
    let path=checked_path(root,relative)?;
    let mut file=fs::File::open(&path)?;
    let metadata=file.metadata()?;
    ensure!(metadata.is_file()&&metadata.len()==size,"Local provider file length differs: {relative}");
    let mut hash=Sha256::new();let mut buffer=[0u8;128*1024];let mut remaining=size;
    while remaining!=0 {
        let n=remaining.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..n])?;hash.update(&buffer[..n]);remaining-=n as u64;
    }
    let mut extra=[0u8;1];ensure!(file.read(&mut extra)?==0,"Local provider file grew: {relative}");
    ensure!(format!("{:X}",hash.finalize()).eq_ignore_ascii_case(expected),"Local provider file hash differs: {relative}");
    no_reparse(&path)?;
    ensure!(file.metadata()?.len()==size&&fs::symlink_metadata(&path)?.len()==size,"Local provider file changed");
    Ok(())
}

fn names(path:&Path)->Result<BTreeSet<String>> {
    ordinary_dir(path)?;
    let mut names=BTreeSet::new();
    for item in fs::read_dir(path)? {
        let item=item?; let name=item.file_name().into_string().map_err(|_|anyhow::anyhow!("Non-Unicode local provider filename"))?;
        ensure!(safe_relative(&name)&&!name.contains('/')&&names.insert(name),"Unexpected local provider entry");
        no_reparse(&item.path())?;
    }
    Ok(names)
}

fn expect_names(path:&Path,expected:&[&str])->Result<()> {
    ensure!(names(path)?==expected.iter().map(|s|s.to_string()).collect::<BTreeSet<_>>(),
        "Local provider directory inventory differs");
    Ok(())
}

pub(super) fn tree_files(root:&Path,dir:&Path,out:&mut BTreeSet<String>)->Result<()> {
    ordinary_dir(dir)?;
    for entry in fs::read_dir(dir)? {
        let path=entry?.path();no_reparse(&path)?;
        let meta=fs::symlink_metadata(&path)?;
        if meta.is_dir(){tree_files(root,&path,out)?;}
        else {
            ensure!(meta.is_file(),"Unexpected local provider file type");
            let relative=path.strip_prefix(root)?.to_str().context("Non-Unicode input path")?.replace('\\',"/");
            ensure!(safe_relative(&relative)&&out.insert(relative),"Unsafe or duplicate provider input");
        }
    }
    Ok(())
}

fn allow_runtime_data(dir:&Path)->Result<()> {
    // The SDK may write ordinary data/cache after launch. Never require it
    // to stay empty, but forbid reparse points or loadable executable files.
    let mut files=BTreeSet::new();tree_files(dir,dir,&mut files)?;
    for file in files {
        let ext=Path::new(&file).extension().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
        ensure!(!["dll","exe","asi","sys","ocx","com","scr","msi","bat","cmd","ps1","vbs","js","lib"]
            .contains(&ext.as_str()),"Unexpected loadable file in local NGX data");
    }
    Ok(())
}

fn loaded_manifest_for(family:ProviderFamily)->Result<Manifest> {
    let (bytes,sha)=family.manifest();
    parse_manifest(bytes,sha,family.recipe_id())
}
fn parse_manifest(bytes:&[u8],sha:&str,recipe_id:&str)->Result<Manifest>{
    ensure!(digest(bytes)==sha,"Embedded distinct provider source recipe differs");
    let m:Manifest=serde_json::from_slice(bytes)?;
    ensure!(m.schema_version==1&&m.recipe_id==recipe_id&&m.source_only&&m.local_use_only
        &&m.recipe_files.len()==8&&m.sdk_inputs.len()==12&&m.expected_exports.len()==6,
        "Unknown distinct provider source recipe");
    ensure!(m.reviewed_wrapper.name=="reborn_native_dlss_sr_dx12.dll"
        &&m.sr_effect.name=="amd_fidelityfx_upscaler_dx12.dll"&&m.model.name=="nvngx_dlss.dll"
        &&m.fg_loader.name=="amd_fidelityfx_loader_dx12.dll"&&m.fg_effect.name=="amd_fidelityfx_framegeneration_dx12.dll",
        "Wrong distinct provider file identity");
    ensure!(m.reviewed_wrapper.blake3.as_deref().is_some_and(valid_review_sha)
        &&m.sr_effect.blake3.as_deref().is_some_and(valid_review_sha)&&m.reviewed_wrapper.publisher.is_none()
        &&[&m.sr_effect,&m.model,&m.fg_loader,&m.fg_effect].iter().all(|p|p.publisher.is_some()),
        "Missing exact local provider pins");
    Ok(m)
}

fn verify_consent(m:&Manifest,c:&Consent,manifest_sha:&str)->Result<()> {
    ensure!(c.schema_version==1&&eq_sha(&c.recipe_sha256,manifest_sha)&&c.recipe_id==m.recipe_id
        &&c.nvidia_commit==m.nvidia_commit&&c.amd_commit==m.amd_commit
        &&eq_sha(&c.nvidia_license_sha256,&m.nvidia_license_sha256)
        &&c.nvidia_license_url==m.nvidia_license_url&&c.amd_license_url==m.amd_license_url
        &&c.user_attested&&c.local_use_only&&!c.may_redistribute,
        "New local SDK user attestation differs or is incomplete");
    Ok(())
}

fn verify_receipt(m:&Manifest,r:&Receipt,consent_sha:&str,manifest_sha:&str)->Result<()> {
    ensure!(r.schema_version==1&&eq_sha(&r.recipe_sha256,manifest_sha)&&r.recipe_id==m.recipe_id
        &&eq_sha(&r.consent_sha256,consent_sha)
        &&eq_sha(&r.wrapper_sha256,&m.reviewed_wrapper.sha256)&&r.wrapper_bytes==m.reviewed_wrapper.bytes
        &&m.reviewed_wrapper.blake3.as_deref().is_some_and(|x|eq_sha(&r.wrapper_blake3,x))
        &&eq_sha(&r.effect_sha256,&m.sr_effect.sha256)&&r.effect_bytes==m.sr_effect.bytes
        &&m.sr_effect.blake3.as_deref().is_some_and(|x|eq_sha(&r.effect_blake3,x))
        &&eq_sha(&r.model_sha256,&m.model.sha256)&&r.model_bytes==m.model.bytes,
        "Local product provider preparation identity differs");
    if r.fg_installed {
        ensure!(r.fg_loader_sha256.as_deref().is_some_and(|v|eq_sha(v,&m.fg_loader.sha256))
            &&r.fg_effect_sha256.as_deref().is_some_and(|v|eq_sha(v,&m.fg_effect.sha256)),
            "Local FG signed file identity differs");
    } else {
        ensure!(r.fg_loader_sha256.is_none()&&r.fg_effect_sha256.is_none(),"Unexpected FG receipt without installation");
    }
    Ok(())
}

/// Actual verified local preparation. Future ordinary Play must reverify
/// this exact stage under its ownership lease and independently admit the
/// actual adapter/provider probe and reviewed packaged Native runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PreparedLocalProvider {
    pub(super) family:ProviderFamily,
    pub(super) sr_dir: PathBuf,
    pub(super) fg_dir: Option<PathBuf>,
    pub(super) recipe_sha256: String,
    pub(super) delivery_manifest_sha256: Option<String>,
    pub(super) consent_sha256: String,
    pub(super) license_sha256: String,
    pub(super) wrapper_sha256: String,
    pub(super) wrapper_blake3: String,
    pub(super) wrapper_bytes: u64,
    pub(super) effect_sha256: String,
    pub(super) effect_blake3: String,
    pub(super) effect_bytes: u64,
    pub(super) model_sha256: String,
}

pub(super) fn verify_installed(p:&Paths)->Result<Option<PreparedLocalProvider>> {
    verify_installed_for(p,ProviderFamily::Base)
}
pub(super) fn verify_installed_for(p:&Paths,family:ProviderFamily)->Result<Option<PreparedLocalProvider>> {
    if family==ProviderFamily::Base{if let Some(v)=prebuilt::verify(p)?{return Ok(Some(v));}}
    verify_installed_for_local_build(p,family)
}
fn verify_installed_for_local_build(p:&Paths,family:ProviderFamily)->Result<Option<PreparedLocalProvider>> {
    // Only the existing validated workspace and new fixed relative layout.
    // A private path, old AMD-named loader or arbitrary external directory
    // can never be selected by a receipt.
    // The public optional source-only setup installs this exact recipe.
    // Product pin and current capability probe still bind host/package/provider.
    if family==ProviderFamily::Extended {
        if let Some(prepared)=verify_extended_dynamic(p)?{
            return Ok(Some(prepared));
        }
    }
    let root=p.root.join("local-providers").join(family.dir());
    let (manifest_bytes,manifest_sha)=family.manifest();
    let m=loaded_manifest_for(family)?;
    verify_provider_at(&root,family,&m,manifest_bytes,manifest_sha)
}
/// Preparation-only verifier for the single exact new stage. No old Extended
/// fallback and no product/adapter admission implied by successful setup.
pub(super) fn verify_extended_dynamic(p:&Paths)->Result<Option<PreparedLocalProvider>>{
    let root=p.root.join("local-providers").join(EXTENDED_DYNAMIC_DIR);
    let m=parse_manifest(EXTENDED_DYNAMIC_MANIFEST,EXTENDED_DYNAMIC_MANIFEST_SHA,EXTENDED_DYNAMIC_DIR)?;
    verify_provider_at(&root,ProviderFamily::Extended,&m,EXTENDED_DYNAMIC_MANIFEST,EXTENDED_DYNAMIC_MANIFEST_SHA)
}
/// Read-only, exact historical source and prior recorded personal consent.
/// Never used for current product admission or new recipe assent; only
/// provides independently verified local inputs to a new explicit setup.
pub(super) fn verify_historical_base(p:&Paths)->Result<Option<PreparedLocalProvider>>{
    let root=p.root.join("local-providers").join(HISTORICAL_BASE_DIR);
    let m=parse_manifest(HISTORICAL_BASE_MANIFEST,HISTORICAL_BASE_SHA,HISTORICAL_BASE_ID)?;
    verify_provider_at(&root,ProviderFamily::Base,&m,HISTORICAL_BASE_MANIFEST,HISTORICAL_BASE_SHA)
}
fn verify_provider_at(root:&Path,family:ProviderFamily,m:&Manifest,manifest_bytes:&[u8],manifest_sha:&str)->Result<Option<PreparedLocalProvider>>{
    let providers=root.parent().context("No local provider parent")?;
    no_reparse(providers)?;no_reparse(root)?;
    if !root.try_exists()? {return Ok(None);}
    ordinary_dir(providers)?;ordinary_dir(root)?;
    ensure!(read_small(&root,"recipe-manifest.json",64*1024)?==manifest_bytes,
        "Local source recipe manifest differs");
    let consent_bytes=read_small(&root,"consent.json",64*1024)?;
    let consent:Consent=serde_json::from_slice(&consent_bytes)?;
    verify_consent(&m,&consent,manifest_sha)?;
    let consent_sha=digest(&consent_bytes);
    let r:Receipt=serde_json::from_slice(&read_small(&root,"setup-receipt.json",64*1024)?)?;
    verify_receipt(&m,&r,&consent_sha,manifest_sha)?;
    let mut top=vec!["recipe-manifest.json","recipe","sdk","sr","consent.json","setup-receipt.json"];
    if r.fg_installed { top.push("fg"); }
    expect_names(&root,&top)?;
    let mut expected_recipe=BTreeSet::new();
    for row in &m.recipe_files {
        ensure!(safe_relative(&row.path)&&expected_recipe.insert(row.path.clone()),"Duplicate recipe source pin");
        verify_file(&root,&format!("recipe/{}",row.path),row.bytes,&row.sha256)?;
    }
    let recipe_dir=root.join("recipe");let mut actual_recipe=BTreeSet::new();
    tree_files(&recipe_dir,&recipe_dir,&mut actual_recipe)?;
    ensure!(actual_recipe==expected_recipe,"Local recipe file closure differs");
    let mut expected_sdk=BTreeSet::new();
    for row in &m.sdk_inputs {
        ensure!(matches!(row.family.as_str(),"amd"|"nvidia")&&safe_relative(&row.path),"Unknown SDK input path");
        let relative=format!("{}/{}",row.family,row.path);
        ensure!(expected_sdk.insert(relative.clone()),"Duplicate SDK input pin");
        verify_file(&root,&format!("sdk/{relative}"),row.bytes,&row.sha256)?;
    }
    let sdk_dir=root.join("sdk");let mut actual_sdk=BTreeSet::new();
    tree_files(&sdk_dir,&sdk_dir,&mut actual_sdk)?;
    ensure!(actual_sdk==expected_sdk,"Local SDK input closure differs");
    let sr=root.join("sr");
    expect_names(&sr,&[&m.reviewed_wrapper.name,&m.sr_effect.name,&m.model.name,"ngx-data"])?;
    for pin in [&m.reviewed_wrapper,&m.sr_effect,&m.model] {
        verify_file(&root,&format!("sr/{}",pin.name),pin.bytes,&pin.sha256)?;
    }
    allow_runtime_data(&sr.join("ngx-data"))?;
    let fg_dir=if r.fg_installed {
        let fg=root.join("fg");
        expect_names(&fg,&[&m.fg_loader.name,&m.fg_effect.name])?;
        for pin in [&m.fg_loader,&m.fg_effect] {
            verify_file(&root,&format!("fg/{}",pin.name),pin.bytes,&pin.sha256)?;
        }
        Some(fg)
    } else { None };
    // Signatures were checked by the local staging helper; here the exact
    // independently reviewed signed file hashes are rechecked from bytes.
    // This does not perform a fresh revocation or GPU capability query.
    Ok(Some(PreparedLocalProvider{family,sr_dir:sr,fg_dir,recipe_sha256:manifest_sha.to_owned(),delivery_manifest_sha256:None,
        consent_sha256:consent_sha,license_sha256:m.nvidia_license_sha256.clone(),wrapper_sha256:r.wrapper_sha256,wrapper_blake3:r.wrapper_blake3,
        wrapper_bytes:r.wrapper_bytes,effect_sha256:r.effect_sha256,effect_blake3:r.effect_blake3,
        effect_bytes:r.effect_bytes,model_sha256:r.model_sha256}))
}

pub(super) fn inspect_status(p:&Paths)->(LocalProviderStatus,Option<PreparedLocalProvider>) {
    inspect_status_for(p,ProviderFamily::Base)
}
pub(super) fn inspect_status_for(p:&Paths,family:ProviderFamily)->(LocalProviderStatus,Option<PreparedLocalProvider>) {
    match verify_installed_for(p,family) {
        Ok(None)=>(LocalProviderStatus::make("missing","No reviewed distinct local provider stage. Prepare your own licensed inputs before product testing.",false,false),None),
        Ok(Some(prepared))=>(LocalProviderStatus::make("verifiedLocalFiles",
            if prepared.delivery_manifest_sha256.is_some(){"Exact prebuilt application adapter, official signed-runtime file hashes and personal local consent verified. Current GPU/title capability and packaged product approval are still required."}else{"Exact reviewed local SR files, source, SDK inputs and local consent verified. Current GPU/title capability and packaged product approval are still required."},
            true,prepared.fg_dir.is_some()),Some(prepared)),
        Err(e)=>(LocalProviderStatus::make("refused",format!("{e:#}"),false,false),None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn exact_source_only_manifest_has_no_legacy_loader_or_private_path(){
        let m=loaded_manifest_for(ProviderFamily::Base).unwrap();
        assert_eq!(m.recipe_files.len(),8);
        assert_eq!(m.sdk_inputs.len(),12);
        assert_eq!(m.reviewed_wrapper.name,"reborn_native_dlss_sr_dx12.dll");
        assert!(m.sdk_inputs.iter().all(|r|safe_relative(&r.path)));
        assert!(m.recipe_files.iter().all(|r|safe_relative(&r.path)));
        assert!(!String::from_utf8_lossy(MANIFEST).contains("VodkaReborn-overnight"));
        for bad in ["../bad","C:/bad","sdk/CON.txt","sdk/file:stream","sdk\\bad","sdk//bad"] {
            assert!(!safe_relative(bad),"{bad}");
        }
        assert!(!LocalProviderStatus::make("verifiedLocalFiles","fixture",true,true).product_approved);
        assert!(!LocalProviderStatus::make("verifiedLocalFiles","fixture",true,true).gpu_capability_verified);
    }
    #[test]fn historical_base_is_a_separate_input_source_not_current_recipe_consent(){
        let old=parse_manifest(HISTORICAL_BASE_MANIFEST,HISTORICAL_BASE_SHA,HISTORICAL_BASE_ID).unwrap();
        let new=loaded_manifest_for(ProviderFamily::Base).unwrap();
        assert_eq!(ProviderFamily::Base.dir(),"distinct-sr-v1-0663ff");
        assert_ne!(ProviderFamily::Base.dir(),HISTORICAL_BASE_DIR);
        assert_ne!(old.reviewed_wrapper.sha256,new.reviewed_wrapper.sha256);
        assert_eq!(old.nvidia_license_sha256,new.nvidia_license_sha256);
        assert_eq!(old.nvidia_commit,new.nvidia_commit);
        assert_eq!(old.amd_commit,new.amd_commit);
        assert_eq!(old.sr_effect.sha256,new.sr_effect.sha256);
        assert_eq!(old.model.sha256,new.model.sha256);
        let consent=Consent{schema_version:1,recipe_sha256:HISTORICAL_BASE_SHA.into(),recipe_id:old.recipe_id.clone(),
            nvidia_commit:old.nvidia_commit.clone(),amd_commit:old.amd_commit.clone(),nvidia_license_sha256:old.nvidia_license_sha256.clone(),
            nvidia_license_url:old.nvidia_license_url.clone(),amd_license_url:old.amd_license_url.clone(),
            user_attested:true,local_use_only:true,may_redistribute:false};
        assert!(verify_consent(&old,&consent,HISTORICAL_BASE_SHA).is_ok());
        assert!(verify_consent(&new,&consent,MANIFEST_SHA).is_err());
    }
    #[test]fn extended_recipe_is_distinct_from_base_and_keeps_same_vendor_identity(){
        let base=loaded_manifest_for(ProviderFamily::Base).unwrap();
        let ext=loaded_manifest_for(ProviderFamily::Extended).unwrap();
        assert_ne!(base.recipe_id,ext.recipe_id);
        assert_ne!(base.reviewed_wrapper.sha256,ext.reviewed_wrapper.sha256);
        assert_eq!(ext.reviewed_wrapper.sha256,"6A289E639EB8513CE34560C9060F394730AA0E5925567CE34EB46589173D8920");
        assert_eq!(base.nvidia_license_sha256,ext.nvidia_license_sha256);
        assert_eq!(base.sr_effect.sha256,ext.sr_effect.sha256);
        assert_eq!(base.model.sha256,ext.model.sha256);
    }
    #[test]fn public_extended_dynamic_recipe_is_exact_and_requires_its_own_consent(){
        let old=loaded_manifest_for(ProviderFamily::Extended).unwrap();
        let m=parse_manifest(EXTENDED_DYNAMIC_MANIFEST,EXTENDED_DYNAMIC_MANIFEST_SHA,EXTENDED_DYNAMIC_DIR).unwrap();
        assert_eq!(m.reviewed_wrapper.sha256,"D19541C941797723A2856A983301732A400BA6C94D7450FE1A9C31144FE8DE58");
        assert_eq!(m.reviewed_wrapper.blake3.as_deref(),Some("51df0c0772208774b7f0f387573f56ff1e745f2c28d6697016f3603f9691df51"));
        assert_eq!(m.reviewed_wrapper.bytes,120320);
        assert_ne!(old.recipe_id,m.recipe_id);
        assert_ne!(old.reviewed_wrapper.sha256,m.reviewed_wrapper.sha256);
        assert_eq!(old.sr_effect.sha256,m.sr_effect.sha256);
        assert_eq!(old.model.sha256,m.model.sha256);
        let consent=Consent{schema_version:1,recipe_sha256:EXTENDED_MANIFEST_SHA.into(),recipe_id:old.recipe_id.clone(),
            nvidia_commit:old.nvidia_commit.clone(),amd_commit:old.amd_commit.clone(),nvidia_license_sha256:old.nvidia_license_sha256.clone(),
            nvidia_license_url:old.nvidia_license_url.clone(),amd_license_url:old.amd_license_url.clone(),
            user_attested:true,local_use_only:true,may_redistribute:false};
        assert!(verify_consent(&old,&consent,EXTENDED_MANIFEST_SHA).is_ok());
        assert!(verify_consent(&m,&consent,EXTENDED_DYNAMIC_MANIFEST_SHA).is_err());
    }
    #[test]fn old_private_receipts_and_forged_product_approval_are_not_accepted(){
        assert!(serde_json::from_value::<Receipt>(serde_json::json!({
            "schema":1,"managedProviderApproved":true,"publicationEligible":true
        })).is_err());
        let m=loaded_manifest_for(ProviderFamily::Base).unwrap();
        let consent=Consent{schema_version:1,recipe_sha256:MANIFEST_SHA.into(),recipe_id:m.recipe_id.clone(),
            nvidia_commit:m.nvidia_commit.clone(),amd_commit:m.amd_commit.clone(),nvidia_license_sha256:m.nvidia_license_sha256.clone(),
            nvidia_license_url:m.nvidia_license_url.clone(),amd_license_url:m.amd_license_url.clone(),
            user_attested:true,local_use_only:true,may_redistribute:false};
        assert!(verify_consent(&m,&consent,MANIFEST_SHA).is_ok());
        let mut bad=consent;bad.may_redistribute=true;
        assert!(verify_consent(&m,&bad,MANIFEST_SHA).is_err());
    }
}
