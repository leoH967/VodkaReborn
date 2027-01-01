//! Optional ordinary local-only distinct SR setup. No vendor binary or SDK
//! is embedded; user personally accepts exact terms in an owned visible
//! console, then ordinary verification checks the resulting local closure.
use serde::{Deserialize,Serialize};
/// Closed IPC selector, no path or consent supplied by webview.
#[derive(Clone,Copy,Debug,Default,Deserialize,PartialEq,Eq)]
#[serde(rename_all="camelCase")]
pub(crate) enum SetupRecipe { #[default] Base, ExtendedDynamic }
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub struct Status{pub setup_enabled:bool,pub phase:&'static str,pub detail:String,pub managed_provider_approved:bool,pub prebuilt:bool}
impl Status{
    pub fn initial()->Self{Self::make("review","Review the exact official licences and personally accept the visible local setup terms. No SDK or model is bundled.")}
    pub fn make(phase:&'static str,detail:impl Into<String>)->Self{Self{setup_enabled:cfg!(all(windows,target_arch="x86_64")),phase,detail:detail.into(),managed_provider_approved:false,prebuilt:crate::enginehook::prebuilt_provider_setup_enabled()}}
    pub fn busy(&self)->bool{self.phase=="preparing"}
}
#[cfg(all(windows,target_arch="x86_64"))]
mod windows_setup{
use super::{Status,SetupRecipe};
use anyhow::{Context,Result,ensure};
use sha2::{Digest,Sha256};
use std::{fs,io::Write,path::{Path,PathBuf},process::Command,thread,time::{Duration,Instant}};
const BASE_SOURCE:&[(&str,&str,&[u8])]=&[
    ("Prepare-Ordinary-Base-Provider-R4.review.ps1","40d435a6b2f9c08aeb2e4e1696dbc8ccb4a0edd9e9c5b50805c324ea1a5f5d67",include_bytes!("../native-product-provider/ordinary/Prepare-Ordinary-Base-Provider-R4.review.ps1")),
    ("recipe-manifest.json","5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",include_bytes!("../native-product-provider/recipe-manifest.json")),
    ("admitted-build-toolchain.json","77ebb51daf3c9667ed530ee0adf13421e8bb71aa97059d3af90b1a90ed031279",include_bytes!("../native-product-provider/ordinary/admitted-build-toolchain.json")),
    ("official-acquisitions.json","c84572e0390ddef66ede8f385f9a524d788401b6465f0841e8d64392d0f0f965",include_bytes!("../native-product-provider/ordinary/official-acquisitions.json")),
    ("LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986",include_bytes!("../native-product-provider/ordinary/LICENSE")),
    ("NOTICE","1d563a966ca5d826c049dfd4927e2f489573f09e3f304a0005c53e29e6c547cd",include_bytes!("../native-product-provider/ordinary/NOTICE")),
    ("THIRD-PARTY-NOTICES.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357",include_bytes!("../native-product-provider/ordinary/THIRD-PARTY-NOTICES.txt")),
    ("recipe/provider-sdk-path-compat.cpp","588f2362c4e3f3077d0bb9978a705607bb0db9efbb640e5954413a5801bb6c02",include_bytes!("../native-product-provider/ordinary/recipe/provider-sdk-path-compat.cpp")),
    ("recipe/sdk_path_compat.hpp","fe8735102df879b6ea334f740d3470daf0df8d1b5f1ca2823fe6209b1ee0a0c3",include_bytes!("../native-product-provider/ordinary/recipe/sdk_path_compat.hpp")),
    ("recipe/sdk-path-compat-fixture.cpp","e1fac8e78714731adfa9d44c011acd6a096e6892ff0c495ded83229a65816258",include_bytes!("../native-product-provider/ordinary/recipe/sdk-path-compat-fixture.cpp")),
    ("recipe/distinct_sr_identity.cpp","1d5908c1ec8df4b0f1555c8e441d7a5eb42ae121455a250386d3d461bbc9e867",include_bytes!("../native-product-provider/ordinary/recipe/distinct_sr_identity.cpp")),
    ("recipe/policy.hpp","a60e859b4d82acb21e70d07451973376cb52a0c911beb378124cdcfffd908044",include_bytes!("../native-product-provider/ordinary/recipe/policy.hpp")),
    ("recipe/guide_contract.hpp","0d67927cada531dffd35d9c26f5b74983f37abbea65ed5aaaf9b56c84989da63",include_bytes!("../native-product-provider/ordinary/recipe/guide_contract.hpp")),
    ("recipe/depth_contract.hpp","1e1a61f05d396821ce4ab3c80497f139fcd2c89aa150e2e87868cdf64f60bc69",include_bytes!("../native-product-provider/ordinary/recipe/depth_contract.hpp")),
    ("recipe/nr_shared_v1.hpp","ad299b0fb4496bb29810b3e26f28c90f8e8c0084f0505f47b0ec42d7be86af83",include_bytes!("../native-product-provider/ordinary/recipe/nr_shared_v1.hpp")),
];
const BASE_SCRIPT:&str="Prepare-Ordinary-Base-Provider-R4.review.ps1";
const EXTENDED_SCRIPT:&str="Prepare-Extended-Dynamic-Provider.review.ps1";
const EXTENDED_SOURCE:&[(&str,&str,&[u8])]=&[
    (EXTENDED_SCRIPT,"70fe8ff0339f20b91edee93c11d215979355e32247c375fa4668aa6496acf92f",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/Prepare-Extended-Dynamic-Provider.review.ps1")),
    ("recipe-manifest.json","de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",include_bytes!("../native-product-provider/extended-dynamic-recipe-manifest.json")),
    ("admitted-build-toolchain.json","77ebb51daf3c9667ed530ee0adf13421e8bb71aa97059d3af90b1a90ed031279",include_bytes!("../native-product-provider/ordinary/admitted-build-toolchain.json")),
    ("official-acquisitions.json","c84572e0390ddef66ede8f385f9a524d788401b6465f0841e8d64392d0f0f965",include_bytes!("../native-product-provider/ordinary/official-acquisitions.json")),
    ("LICENSE","3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986",include_bytes!("../native-product-provider/ordinary/LICENSE")),
    ("NOTICE","1d563a966ca5d826c049dfd4927e2f489573f09e3f304a0005c53e29e6c547cd",include_bytes!("../native-product-provider/ordinary/NOTICE")),
    ("THIRD-PARTY-NOTICES.txt","4eb4526ef544dea2d8542a8d8b2822d4e7bcd5a1b1b045996d34ff1e559ff357",include_bytes!("../native-product-provider/ordinary/THIRD-PARTY-NOTICES.txt")),
    ("recipe/provider-sdk-path-compat.cpp","1c15c05364eab3891495b7f7a497fe01804feefb1080b58a5af02660b079ea11",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/provider-sdk-path-compat.cpp")),
    ("recipe/sdk_path_compat.hpp","fe8735102df879b6ea334f740d3470daf0df8d1b5f1ca2823fe6209b1ee0a0c3",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/sdk_path_compat.hpp")),
    ("recipe/sdk-path-compat-fixture.cpp","e1fac8e78714731adfa9d44c011acd6a096e6892ff0c495ded83229a65816258",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/sdk-path-compat-fixture.cpp")),
    ("recipe/distinct_sr_identity.cpp","1d5908c1ec8df4b0f1555c8e441d7a5eb42ae121455a250386d3d461bbc9e867",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/distinct_sr_identity.cpp")),
    ("recipe/policy.hpp","529b8b380b80975ee98ae313ed4d1a4721d32254f6dcc7f51db1a690f49ae329",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/policy.hpp")),
    ("recipe/guide_contract.hpp","0d67927cada531dffd35d9c26f5b74983f37abbea65ed5aaaf9b56c84989da63",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/guide_contract.hpp")),
    ("recipe/depth_contract.hpp","1e1a61f05d396821ce4ab3c80497f139fcd2c89aa150e2e87868cdf64f60bc69",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/depth_contract.hpp")),
    ("recipe/nr_shared_v1.hpp","ad299b0fb4496bb29810b3e26f28c90f8e8c0084f0505f47b0ec42d7be86af83",include_bytes!("../native-product-provider/dynamic-review-source/extended-recipe/recipe/nr_shared_v1.hpp")),
];
fn source_for(recipe:SetupRecipe)->(&'static str,&'static [(&'static str,&'static str,&'static [u8])]){
    match recipe {SetupRecipe::Base=>(BASE_SCRIPT,BASE_SOURCE),SetupRecipe::ExtendedDynamic=>(EXTENDED_SCRIPT,EXTENDED_SOURCE)}
}
fn verify_setup(p:&crate::enginehook::Paths,recipe:SetupRecipe)->Result<Option<bool>> {
    match recipe {SetupRecipe::Base=>crate::enginehook::verify_ordinary_provider_setup(p),
        SetupRecipe::ExtendedDynamic=>crate::enginehook::verify_extended_dynamic_provider_setup(p)}
}
fn digest(b:&[u8])->String{format!("{:x}",Sha256::digest(b))}
fn ordinary_ancestors(path:&Path)->Result<()> {
    use std::os::windows::fs::MetadataExt;
    ensure!(path.is_absolute(),"Local source directory must be absolute");
    for p in path.ancestors(){
        let m=fs::symlink_metadata(p)?;
        ensure!(m.is_dir()&&!m.file_type().is_symlink()&&m.file_attributes()&0x400==0,"Redirected local provider path refused");
    }
    Ok(())
}
fn source_extract(root:&Path,recipe:SetupRecipe)->Result<()> { let (_,source)=source_for(recipe);
    ordinary_ancestors(root)?;
    ensure!(source.len()==15&&source.iter().all(|(n,h,b)|!n.is_empty()
        &&n.split('/').all(|p|!p.is_empty()&&p!="."&&p!=".."&&p.bytes().all(|v|v.is_ascii_alphanumeric()||b"._-".contains(&v)))
        &&digest(b)==*h),"Exact ordinary source recipe differs");
    fs::create_dir(root.join("recipe"))?;
    for (name,_,bytes) in source{
        let path=root.join(name);ordinary_ancestors(path.parent().context("No source parent")?)?;
        let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&path)?;
        f.write_all(bytes)?;f.sync_all()?;
    }
    Ok(())
}
fn exact_source_again(root:&Path,recipe:SetupRecipe)->Result<()> { let (_,source)=source_for(recipe);
    use std::os::windows::fs::MetadataExt;
    for (name,sha,bytes) in source{
        let path=root.join(name);ordinary_ancestors(path.parent().context("No source parent")?)?;
        let m=fs::symlink_metadata(&path)?;
        ensure!(m.is_file()&&!m.file_type().is_symlink()&&m.file_attributes()&0x400==0
            &&m.len()==bytes.len() as u64&&digest(&fs::read(path)?)==*sha,"Extracted source recipe changed");
    }
    Ok(())
}
pub(super) fn run(local:&Path,base:&Path,c:&crate::config::Config,p:&crate::enginehook::Paths,
    classic_runtime:&Path,include_fsr2x:bool,recipe:SetupRecipe,installation:&mut crate::instance::Installation)->Result<Status>{
    use std::os::windows::fs::MetadataExt;
    ordinary_ancestors(&p.root)?;ordinary_ancestors(classic_runtime)?;ordinary_ancestors(local)?;
    // Do not duplicate/rewrite an already-owned local stage. An old or
    // incomplete setup stays intact and must be explicitly resolved.
    match verify_setup(p,recipe)?{
        Some(fg) if !include_fsr2x||fg=>return Ok(Status::make("prepared","Existing exact local provider files and personal receipt verified. No files changed; actual GPU and title checks still required.")),
        Some(_)=>anyhow::bail!("Existing versioned SR setup has no optional FG pair. It is preserved; automatic replacement is not supported."),
        None=>{}
    }
    let src=tempfile::Builder::new().prefix("native-local-provider-source-").tempdir_in(local)?;
    source_extract(src.path(),recipe)?;exact_source_again(src.path(),recipe)?; let (script,_)=source_for(recipe);
    let system=unsafe{
        let mut b=[0u16;32768];
        let n=windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) as usize;
        ensure!(n>0&&n<b.len(),"Windows system directory unavailable");
        PathBuf::from(String::from_utf16(&b[..n])?)
    };
    let system_drive=system.ancestors().last().context("No Windows system drive")?;
    let powershell=system_drive.join("Program Files").join("PowerShell").join("7").join("pwsh.exe");
    ensure!(powershell.try_exists()?,"Install official Microsoft PowerShell 7 in its standard Program Files location. The existing execution policy must permit local scripts; no policy change is made.");
    ordinary_ancestors(powershell.parent().context("No PowerShell 7 parent")?)?;
    let meta=fs::symlink_metadata(&powershell)?;
    ensure!(meta.is_file()&&meta.file_attributes()&0x400==0,"Official PowerShell 7 executable missing or redirected");
    // Check signed Microsoft identity via the fixed Windows utility only.
    // This reads signature metadata, does not execute the provider script
    // and does not change or bypass either PowerShell execution policy.
    let system_ps=system.join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    ordinary_ancestors(system_ps.parent().context("No system signature utility parent")?)?;
    let sm=fs::symlink_metadata(&system_ps)?;
    ensure!(sm.is_file()&&sm.file_attributes()&0x400==0,"System signature utility missing or redirected");
    use std::os::windows::process::CommandExt;
    let signature=Command::new(system_ps).args(["-NoLogo","-NoProfile","-NonInteractive","-Command",
        "$s=Get-AuthenticodeSignature -LiteralPath $env:REBORN_LOCAL_PROVIDER_PWSH; if($s.Status -ne 'Valid' -or !$s.SignerCertificate.Subject.StartsWith('CN=Microsoft Corporation',[StringComparison]::Ordinal)){exit 1}; exit 0"])
        .env("REBORN_LOCAL_PROVIDER_PWSH",&powershell).creation_flags(0x08000000).output()?;
    ensure!(signature.status.success(),"Official Microsoft PowerShell 7 signature not verified");
    let mut cmd=Command::new(powershell);
    cmd.current_dir(src.path()).args(["-NoLogo","-NoProfile","-File"]).arg(src.path().join(script))
       .arg("-Workspace").arg(&p.root);
    if include_fsr2x{cmd.arg("-IncludeFsr2x");}
    // The previous exact reviewed base stage (if present) is only an
    // independently verified read-only SDK/model/effect source. The new
    // versioned setup still requires personal new recipe attestation.
    let historical=crate::enginehook::verified_historical_provider_inputs(p).ok().flatten();
    if let Some(old)=historical.filter(|h|!include_fsr2x||(h.fg_loader.is_some()&&h.fg_effect.is_some())){
        cmd.arg("-NvidiaSdkRoot").arg(old.nvidia_sdk)
            .arg("-AmdSdkRoot").arg(old.amd_sdk)
            .arg("-LocalDlssModel").arg(old.model)
            .arg("-LocalAmdSrEffect").arg(old.effect);
        if include_fsr2x{
            cmd.arg("-LocalFsrLoader").arg(old.fg_loader.context("Verified historical FG loader absent")?)
                .arg("-LocalFsrEffect").arg(old.fg_effect.context("Verified historical FG effect absent")?);
        }
    }else{
        cmd.arg("-AcquireOfficialInputs");
        // Only derived Classic subfolders; the helper independently pins
        // each available signed file and falls back to official inputs.
        for (folder,arg) in [("fsr","-ClassicRuntimeFsrDir"),("dlss","-ClassicRuntimeDlssDir")]{
            let dir=classic_runtime.join(folder);
            if dir.try_exists()?{ordinary_ancestors(&dir)?;cmd.arg(arg).arg(dir);}
        }
    }
    for (key,_) in std::env::vars_os(){
        let k=key.to_string_lossy().to_ascii_uppercase();
        if ["ENGINEHOOK_","REBORN_NATIVE_","LARP_","VODKA_","VISE_","SL_","NVSDK_","NGX_"].iter().any(|p|k.starts_with(p)){
            cmd.env_remove(key);
        }
    }
    // No acceptance string, redirected stdin, policy bypass, elevation or
    // detached background child. The owner personally reads and types.
    let (job,mut child)=crate::enginehook::Job::spawn_local_provider_console(cmd,installation)?;
    let deadline=Instant::now()+Duration::from_secs(45*60);
    let status=loop{
        if let Some(status)=child.try_wait()?{break status;}
        if Instant::now()>=deadline{
            job.kill()?;child.wait()?;
            let reap=Instant::now()+Duration::from_secs(5);
            while job.active()?&&Instant::now()<reap{thread::sleep(Duration::from_millis(50));}
            ensure!(!job.active()?,"Local setup job did not exit after timeout");
            installation.reaped();
            return Ok(Status::make("failed","Local setup timed out. No renderer was activated; partial attempts are preserved."));
        }
        thread::sleep(Duration::from_millis(100));
    };
    if job.active()?{
        job.kill()?;
        let reap=Instant::now()+Duration::from_secs(5);
        while job.active()?&&Instant::now()<reap{thread::sleep(Duration::from_millis(50));}
        ensure!(!job.active()?,"Local setup job did not exit");
        installation.reaped();
        return Ok(Status::make("failed","Setup console ended with a child tool still running. No renderer was activated."));
    }
    installation.reaped();exact_source_again(src.path(),recipe)?;
    let now=crate::enginehook::validate_ordinary_provider_workspace(base,c,p.root.clone())?;
    ensure!(now.root==p.root,"Native workspace identity changed during setup");
    if !status.success(){return Ok(Status::make("failed","Local setup stopped or failed. Existing files are preserved; no renderer was activated. Check the visible console and current PowerShell execution policy; no policy change was made."));}
    match verify_setup(&now,recipe)?{
        None=>Ok(Status::make("cancelled","No accepted local setup was installed. No renderer was activated.")),
        Some(fg) if !include_fsr2x||fg=>Ok(Status::make("prepared","Exact local provider, signed inputs and personal consent verified. Actual GPU and managed-title validation still required.")),
        Some(_)=>anyhow::bail!("Optional FG files requested but exact pair not verified; no renderer activated"),
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn exact_source_only_extraction_and_refuses_existing_member(){
        for recipe in [SetupRecipe::Base,SetupRecipe::ExtendedDynamic] {
            let t=tempfile::tempdir().unwrap();
            let (script,source)=source_for(recipe);
            source_extract(t.path(),recipe).unwrap();exact_source_again(t.path(),recipe).unwrap();
            assert!(source_extract(t.path(),recipe).is_err());
            assert_eq!(source.len(),15);
            assert!(source.iter().all(|(n,_,_)|![".dll",".lib",".exe",".obj"].iter().any(|ext|n.to_ascii_lowercase().ends_with(*ext))));
            fs::write(t.path().join(script),b"changed").unwrap();
            assert!(exact_source_again(t.path(),recipe).is_err());
        }
    }
}
}
#[cfg(all(windows,target_arch="x86_64"))]
pub(crate) fn run(local:&std::path::Path,base:&std::path::Path,c:&crate::config::Config,p:&crate::enginehook::Paths,
    classic_runtime:&std::path::Path,include_fsr2x:bool,recipe:SetupRecipe,installation:&mut crate::instance::Installation)->anyhow::Result<Status>{
    windows_setup::run(local,base,c,p,classic_runtime,include_fsr2x,recipe,installation)
}
#[cfg(not(all(windows,target_arch="x86_64")))]
pub(crate) fn run(_: &std::path::Path,_:&std::path::Path,_:&crate::config::Config,_:&crate::enginehook::Paths,
    _:&std::path::Path,_:bool,_:SetupRecipe,_:&mut crate::instance::Installation)->anyhow::Result<Status>{
    anyhow::bail!("Ordinary local provider setup requires Windows x64")
}
#[cfg(test)]
#[test]fn every_ordinary_setup_status_remains_unapproved(){
    for phase in ["review","preparing","prepared","cancelled","failed"]{
        assert!(!Status::make(phase,"fixture").managed_provider_approved);
    }
    assert!(Status::make("preparing","fixture").busy());
}
