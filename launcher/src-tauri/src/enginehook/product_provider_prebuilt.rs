//! Exact separately packaged adapter. The opt-in is not a distribution grant.
use super::*;
use serde::{Deserialize,Serialize};
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt,MessageDialogButtons,MessageDialogKind};
const DELIVERY:&[u8]=include_bytes!("../../native-product-provider/prebuilt-delivery-v1.json");
const DELIVERY_SHA:&str="8b508b15e39c9423309d06495563aa853d24476345557fcbab2013bec35085b3";
const NOTICE:&[u8]=include_bytes!("../../native-product-provider/prebuilt-NOTICE.txt");
const NOTICE_SHA:&str="7170e58bbc1551f573e107ed4ed0dbc1c9298e6e223a10aca70c91bd8627a261";
pub(in crate::enginehook) const ID:&str="distinct-sr-v1-0663ff-prebuilt-v1";
const ACQUISITIONS:&[u8]=include_bytes!("../../native-product-provider/ordinary/official-acquisitions.json");
const ACQ_SHA:&str="c84572e0390ddef66ede8f385f9a524d788401b6465f0841e8d64392d0f0f965";
pub(in crate::enginehook) fn enabled()->bool{
    cfg!(all(windows,target_arch="x86_64",not(feature="native-menu-private-review")))
        &&option_env!("VODKA_PREBUILT_PROVIDER_DELIVERY_SHA256").is_some_and(|s|eq_sha(s,DELIVERY_SHA))
}
pub(in crate::enginehook) fn supported_delivery(p:&PreparedLocalProvider)->bool{
    p.delivery_manifest_sha256.as_deref().is_none_or(|s|enabled()&&p.family==ProviderFamily::Base&&eq_sha(s,DELIVERY_SHA)&&eq_sha(&p.recipe_sha256,MANIFEST_SHA))
}
#[derive(Clone,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Acquisition{relative_path:String,publisher:String,url:String,bytes:Option<u64>,max_bytes:u64,sha256:String,signer:Option<String>}
struct Row{a:Acquisition,target:&'static str,n:u64,reuse:&'static [&'static str]}
fn rows()->Result<Vec<Row>>{
    ensure!(eq_sha(&digest(DELIVERY),DELIVERY_SHA)&&eq_sha(&digest(NOTICE),NOTICE_SHA)&&eq_sha(&digest(ACQUISITIONS),ACQ_SHA),"Exact packaging/source manifest differs");
    let json:serde_json::Value=serde_json::from_slice(ACQUISITIONS)?;
    let a:Vec<Acquisition>=serde_json::from_value(json["acquisitions"].clone())?;
    const SPECS:&[(&str,&str,u64,&[&str])]=&[
        ("sdk/nvidia/LICENSE.txt","licenses/NVIDIA-LICENSE.txt",26620,&[]),
        ("sdk/amd/docs/license.md","licenses/AMD-LICENSE.md",65770,&["licenses/FidelityFX/license.md"]),
        ("runtime/amd_fidelityfx_upscaler_dx12.dll","sr/amd_fidelityfx_upscaler_dx12.dll",57664272,&["amd_fidelityfx_upscaler_dx12.dll","fsr/amd_fidelityfx_upscaler_dx12.dll","sr/amd_fidelityfx_upscaler_dx12.dll"]),
        ("runtime/nvngx_dlss.dll","sr/nvngx_dlss.dll",58956912,&["nvngx_dlss.dll","dlss/nvngx_dlss.dll","sr/nvngx_dlss.dll"]),
        ("fg/amd_fidelityfx_loader_dx12.dll","fg/amd_fidelityfx_loader_dx12.dll",39184,&["amd_fidelityfx_loader_dx12.dll","fsr/amd_fidelityfx_loader_dx12.dll","fg/amd_fidelityfx_loader_dx12.dll"]),
        ("fg/amd_fidelityfx_framegeneration_dx12.dll","fg/amd_fidelityfx_framegeneration_dx12.dll",29679376,&["amd_fidelityfx_framegeneration_dx12.dll","fsr/amd_fidelityfx_framegeneration_dx12.dll","fg/amd_fidelityfx_framegeneration_dx12.dll"]),
    ];
    let m=loaded_manifest_for(ProviderFamily::Base)?;
    let expected=[m.nvidia_license_sha256.as_str(),"32357259B965D6A8001E9E508BA60EDA6034027C5923A7D226FFBAFF813C2BFB",m.sr_effect.sha256.as_str(),m.model.sha256.as_str(),m.fg_loader.sha256.as_str(),m.fg_effect.sha256.as_str()];
    SPECS.iter().enumerate().map(|(i,&(rel,target,n,reuse))|{
        let mut x=a.iter().filter(|x|x.relative_path==rel);let pin=x.next().context("Missing official acquisition")?;
        ensure!(x.next().is_none()&&eq_sha(&pin.sha256,expected[i])&&pin.max_bytes>=n&&pin.bytes.is_none_or(|v|v==n)&&matches!(pin.publisher.as_str(),"AMD"|"NVIDIA")&&pin.signer.is_some()==target.ends_with(".dll"),"Official acquisition identity differs");
        Ok(Row{a:pin.clone(),target,n,reuse})
    }).collect()
}
#[derive(Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct PrebuiltConsent{schema_version:u32,delivery_id:String,delivery_sha256:String,source_recipe_sha256:String,nvidia_license_sha256:String,amd_license_sha256:String,user_attested:bool,local_use_only:bool,may_redistribute:bool}
#[derive(Serialize,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct PrebuiltReceipt{schema_version:u32,delivery_id:String,delivery_sha256:String,source_recipe_sha256:String,consent_sha256:String,wrapper_sha256:String,wrapper_blake3:String,wrapper_bytes:u64,effect_sha256:String,model_sha256:String,fg_installed:bool,fg_loader_sha256:Option<String>,fg_effect_sha256:Option<String>}
fn consent_valid(c:&PrebuiltConsent,rows:&[Row])->bool{
    c.schema_version==2&&c.delivery_id==ID&&eq_sha(&c.delivery_sha256,DELIVERY_SHA)&&eq_sha(&c.source_recipe_sha256,MANIFEST_SHA)&&eq_sha(&c.nvidia_license_sha256,&rows[0].a.sha256)&&eq_sha(&c.amd_license_sha256,&rows[1].a.sha256)&&c.user_attested&&c.local_use_only&&!c.may_redistribute
}
fn dest(p:&Paths)->PathBuf{p.root.join("local-providers").join(ID)}
fn verify_at(root:&Path)->Result<PreparedLocalProvider>{
    let m=loaded_manifest_for(ProviderFamily::Base)?;let rows=rows()?;
    ensure!(read_small(root,"prebuilt-delivery-v1.json",64*1024)?==DELIVERY&&read_small(root,"NOTICE.txt",64*1024)?==NOTICE,"Prebuilt delivery/notice differs");
    let cb=read_small(root,"consent.json",64*1024)?;let c:PrebuiltConsent=serde_json::from_slice(&cb)?;ensure!(consent_valid(&c,&rows),"Distinct personal prebuilt consent missing or differs");
    let consent_sha=digest(&cb);let r:PrebuiltReceipt=serde_json::from_slice(&read_small(root,"setup-receipt.json",64*1024)?)?;
    ensure!(r.schema_version==2&&r.delivery_id==ID&&eq_sha(&r.delivery_sha256,DELIVERY_SHA)&&eq_sha(&r.source_recipe_sha256,MANIFEST_SHA)&&eq_sha(&r.consent_sha256,&consent_sha)&&eq_sha(&r.wrapper_sha256,&m.reviewed_wrapper.sha256)&&r.wrapper_bytes==m.reviewed_wrapper.bytes&&m.reviewed_wrapper.blake3.as_deref().is_some_and(|h|eq_sha(&r.wrapper_blake3,h))&&eq_sha(&r.effect_sha256,&m.sr_effect.sha256)&&eq_sha(&r.model_sha256,&m.model.sha256),"Prebuilt setup receipt differs");
    ensure!(if r.fg_installed{r.fg_loader_sha256.as_deref().is_some_and(|h|eq_sha(h,&m.fg_loader.sha256))&&r.fg_effect_sha256.as_deref().is_some_and(|h|eq_sha(h,&m.fg_effect.sha256))}else{r.fg_loader_sha256.is_none()&&r.fg_effect_sha256.is_none()},"Prebuilt optional FG pair differs");
    let mut top=vec!["prebuilt-delivery-v1.json","NOTICE.txt","consent.json","setup-receipt.json","licenses","sr"];if r.fg_installed{top.push("fg");}
    expect_names(root,&top)?;expect_names(&root.join("licenses"),&["NVIDIA-LICENSE.txt","AMD-LICENSE.md"])?;expect_names(&root.join("sr"),&[&m.reviewed_wrapper.name,&m.sr_effect.name,&m.model.name,"ngx-data"])?;
    verify_file(root,&format!("sr/{}",m.reviewed_wrapper.name),m.reviewed_wrapper.bytes,&m.reviewed_wrapper.sha256)?;
    for row in &rows[..if r.fg_installed{6}else{4}]{verify_file(root,row.target,row.n,&row.a.sha256)?;}allow_runtime_data(&root.join("sr/ngx-data"))?;
    let fg_dir=if r.fg_installed{let fg=root.join("fg");expect_names(&fg,&[&m.fg_loader.name,&m.fg_effect.name])?;Some(fg)}else{None};
    Ok(PreparedLocalProvider{family:ProviderFamily::Base,sr_dir:root.join("sr"),fg_dir,recipe_sha256:MANIFEST_SHA.into(),delivery_manifest_sha256:Some(DELIVERY_SHA.into()),consent_sha256:consent_sha,license_sha256:m.nvidia_license_sha256,wrapper_sha256:r.wrapper_sha256,wrapper_blake3:r.wrapper_blake3,wrapper_bytes:r.wrapper_bytes,effect_sha256:r.effect_sha256,effect_blake3:m.sr_effect.blake3.context("Missing exact effect")?,effect_bytes:m.sr_effect.bytes,model_sha256:r.model_sha256})
}
pub(in crate::enginehook) fn verify(p:&Paths)->Result<Option<PreparedLocalProvider>>{
    if !enabled(){return Ok(None);}let root=dest(p);for a in root.ancestors(){no_reparse(a)?;}if !root.try_exists()?{return Ok(None);}verify_at(&root).map(Some)
}
fn write_new(path:&Path,mut from:impl Read,exact:u64)->Result<()>{
    for a in path.ancestors(){no_reparse(a)?;}let mut f=fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    ensure!(std::io::copy(&mut from.by_ref().take(exact+1),&mut f)?==exact,"Staged input length differs");f.sync_all()?;Ok(())
}
fn write_small(path:&Path,b:&[u8])->Result<()>{write_new(path,b,b.len() as u64)}
#[cfg(windows)]
fn signed(path:&Path,signer:&str)->Result<()>{
    // Inbox Windows signature metadata utility, no PS7/script/policy change.
    use std::os::windows::process::CommandExt;
    let system=unsafe{let mut b=[0u16;32768];let n=windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) as usize;ensure!(n>0&&n<b.len(),"Windows system directory unavailable");PathBuf::from(String::from_utf16(&b[..n])?)};
    let exe=system.join("WindowsPowerShell/v1.0/powershell.exe");for a in exe.ancestors().chain(path.ancestors()){no_reparse(a)?;}ensure!(exe.is_file(),"Windows signature utility unavailable");
    let status=std::process::Command::new(exe).args(["-NoLogo","-NoProfile","-NonInteractive","-Command","$s=Get-AuthenticodeSignature -LiteralPath $env:REBORN_SIGN_FILE; $c='CN='+$env:REBORN_SIGN_CN; if($s.Status -ne 'Valid' -or !$s.SignerCertificate -or !(($s.SignerCertificate.Subject -eq $c) -or $s.SignerCertificate.Subject.StartsWith($c+',',[StringComparison]::OrdinalIgnoreCase))){exit 1}; exit 0"])
        .env("REBORN_SIGN_FILE",path).env("REBORN_SIGN_CN",signer).creation_flags(0x08000000).output()?;
    ensure!(status.status.success(),"Exact vendor signature not verified");Ok(())
}
#[cfg(not(windows))]
fn signed(_:&Path,_:&str)->Result<()>{anyhow::bail!("Windows signature verification unavailable")}
fn acquire(app:&AppHandle,row:&Row,root:&Path,reuse:&[PathBuf],batch:&crate::runtimes::InstallBatch)->Result<()>{
    for base in reuse{for &rel in row.reuse{if verify_file(base,rel,row.n,&row.a.sha256).is_ok(){let source=base.join(rel);if let Some(cn)=&row.a.signer{signed(&source,cn)?;}write_new(&root.join(row.target),fs::File::open(source)?,row.n)?;return verify_file(root,row.target,row.n,&row.a.sha256);}}}
    let f=crate::runtimes::native_prebuilt_provider_file(app,root,&row.a.url,&row.a.sha256,row.n,batch)?;
    write_new(&root.join(row.target),f,row.n)?;verify_file(root,row.target,row.n,&row.a.sha256)?;if let Some(cn)=&row.a.signer{signed(&root.join(row.target),cn)?;}Ok(())
}
pub(in crate::enginehook) fn install(app:&AppHandle,base:&Path,c:&crate::config::Config,p:&Paths,launcher:&Path,classic:&Path,include_fg:bool)->Result<Option<bool>>{
    ensure!(enabled(),"Prebuilt delivery not enabled");let m=loaded_manifest_for(ProviderFamily::Base)?;let rows=rows()?;
    let now=super::super::validate_ordinary_provider_workspace(base,c,p.root.clone())?;ensure!(now.root==p.root&&now.runtime==p.runtime,"Prepared workspace changed");
    if let Some(old)=verify(p)?{ensure!(!include_fg||old.fg_dir.is_some(),"Existing prebuilt stage lacks optional FG; preserved rather than overwritten");return Ok(Some(old.fg_dir.is_some()));}
    let old=super::verify_installed_for_local_build(p,ProviderFamily::Base)?;
    if let Some(old)=old.as_ref().filter(|old|!include_fg||old.fg_dir.is_some()){return Ok(Some(old.fg_dir.is_some()));}
    let bundle=launcher.parent().context("Launcher folder missing")?.join("native-provider-adapter");for a in bundle.ancestors(){no_reparse(a)?;}
    expect_names(&bundle,&["reborn_native_dlss_sr_dx12.dll","NVIDIA-LICENSE.txt","NOTICE.txt","prebuilt-delivery-v1.json"]).context("The exact adjacent adapter component is missing or incomplete. Download and extract the full 1.2.1 ZIP to a launcher folder; 1.2.0 automatic update cannot install the new component. Existing data and providers are preserved.")?;
    ensure!(read_small(&bundle,"prebuilt-delivery-v1.json",64*1024)?==DELIVERY&&read_small(&bundle,"NOTICE.txt",64*1024)?==NOTICE,"Packaged component notices or identity differ");
    verify_file(&bundle,&m.reviewed_wrapper.name,m.reviewed_wrapper.bytes,&m.reviewed_wrapper.sha256)?;verify_file(&bundle,"NVIDIA-LICENSE.txt",rows[0].n,&rows[0].a.sha256)?;
    ensure!(super::super::pressure(&p.root)?.free_disk>=1024*1024*1024,"Need 1 GiB free for local provider setup");
    let accepted=app.dialog().message(format!("Install the bundled Reborn Native adapter locally?\n\nThe adapter contains NVIDIA NGX SDK object code; no SDK tools are installed. Signed vendor files are reused or obtained from official publishers. Review both original licences linked in System > Runtimes:\n{}\n{}\n\nOnly accept if you personally reviewed and accept these terms for local use, are an adult or authorized guardian/representative, and understand this setup does not give you redistribution rights. No game, save, cache, existing provider or settings is changed.",m.nvidia_license_url,m.amd_license_url))
        .title("Review Native provider licenses").kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom("Accept and install locally".into(),"Cancel".into())).blocking_show();
    if !accepted{return Ok(None);}
    let parent=p.root.join("local-providers");for a in parent.ancestors(){no_reparse(a)?;}fs::create_dir_all(&parent)?;ordinary_dir(&parent)?;let target=dest(p);no_reparse(&target)?;ensure!(!target.try_exists()?,"Existing provider destination preserved");
    let stage=tempfile::Builder::new().prefix(".prebuilt-provider-").tempdir_in(&parent)?;let root=stage.path();for sub in ["licenses","sr","sr/ngx-data"]{fs::create_dir(root.join(sub))?;}if include_fg{fs::create_dir(root.join("fg"))?;}
    write_small(&root.join("prebuilt-delivery-v1.json"),DELIVERY)?;write_small(&root.join("NOTICE.txt"),NOTICE)?;
    write_new(&root.join("sr").join(&m.reviewed_wrapper.name),fs::File::open(bundle.join(&m.reviewed_wrapper.name))?,m.reviewed_wrapper.bytes)?;
    write_new(&root.join(rows[0].target),fs::File::open(bundle.join("NVIDIA-LICENSE.txt"))?,rows[0].n)?;
    let mut reuse=vec![p.runtime.clone(),classic.to_owned()];if let Some(old)=old{reuse.push(old.sr_dir.parent().context("Old provider parent absent")?.to_owned());}
    if let Some(history)=super::verify_historical_base(p).ok().flatten(){reuse.push(history.sr_dir.parent().context("Historical provider parent absent")?.to_owned());}
    let batch=crate::runtimes::InstallBatch::new(false);for row in &rows[1..if include_fg{6}else{4}]{acquire(app,row,root,&reuse,&batch)?;}
    let consent=PrebuiltConsent{schema_version:2,delivery_id:ID.into(),delivery_sha256:DELIVERY_SHA.into(),source_recipe_sha256:MANIFEST_SHA.into(),nvidia_license_sha256:rows[0].a.sha256.clone(),amd_license_sha256:rows[1].a.sha256.clone(),user_attested:true,local_use_only:true,may_redistribute:false};
    let cb=serde_json::to_vec_pretty(&consent)?;write_small(&root.join("consent.json"),&cb)?;
    let r=PrebuiltReceipt{schema_version:2,delivery_id:ID.into(),delivery_sha256:DELIVERY_SHA.into(),source_recipe_sha256:MANIFEST_SHA.into(),consent_sha256:digest(&cb),wrapper_sha256:m.reviewed_wrapper.sha256.clone(),wrapper_blake3:m.reviewed_wrapper.blake3.clone().context("Missing wrapper digest")?,wrapper_bytes:m.reviewed_wrapper.bytes,effect_sha256:m.sr_effect.sha256.clone(),model_sha256:m.model.sha256.clone(),fg_installed:include_fg,fg_loader_sha256:include_fg.then(||m.fg_loader.sha256.clone()),fg_effect_sha256:include_fg.then(||m.fg_effect.sha256.clone())};
    write_small(&root.join("setup-receipt.json"),&serde_json::to_vec_pretty(&r)?)?;verify_at(root)?;
    let now=super::super::validate_ordinary_provider_workspace(base,c,p.root.clone())?;ensure!(now.root==p.root&&now.runtime==p.runtime&&!target.try_exists()?,"Provider workspace/target changed");for a in target.ancestors(){no_reparse(a)?;}fs::rename(root,&target)?;
    Ok(Some(verify(p)?.context("Committed stage did not verify")?.fg_dir.is_some()))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn source_delivery_separate_no_sdk_binary_acquisitions(){let rows=rows().unwrap();assert_ne!(MANIFEST_SHA.to_ascii_lowercase(),DELIVERY_SHA);assert_eq!(rows.len(),6);assert!(rows.iter().all(|r|!r.target.starts_with("sdk/")&&!r.target.ends_with(".lib")));}
    #[test]fn rejects_old_consent_or_missing_acceptance(){let rows=rows().unwrap();let mut c=PrebuiltConsent{schema_version:2,delivery_id:ID.into(),delivery_sha256:DELIVERY_SHA.into(),source_recipe_sha256:MANIFEST_SHA.into(),nvidia_license_sha256:rows[0].a.sha256.clone(),amd_license_sha256:rows[1].a.sha256.clone(),user_attested:false,local_use_only:true,may_redistribute:false};assert!(!consent_valid(&c,&rows));c.user_attested=true;assert!(consent_valid(&c,&rows));c.delivery_sha256=MANIFEST_SHA.into();assert!(!consent_valid(&c,&rows));c.delivery_sha256=DELIVERY_SHA.into();c.may_redistribute=true;assert!(!consent_valid(&c,&rows));}
}
