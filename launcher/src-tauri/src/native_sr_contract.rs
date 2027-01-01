//! Exact SOURCE-only private DLSS SR recipe; a verified local build is NOT a
//! managed provider approval, a GPU test, or redistribution clearance.
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, io::{Read, Write}, path::Path};

pub const SOURCE: &str = "d488987e4b77f1274dd5cc1bf762109adb6067e1";
pub const NVIDIA: &str = "9981c6350dc58c0ce21f024fd65e31e851c31689";
pub const AMD: &str = "7539ae8b6568ad29ed78a753404351daf3b5cca7";
pub const MANIFEST_HASH: &str = "E396FE64852944F2AD9C55F9E02984F55D1406419F4D7E3CD34E49A4D9CB1F8C";
const LICENSE_HASH: &str = "D4216E39EBEF5F9B50A6712EBB37BEEB5379862A67733A9999C651F21592AAF0";
const SCRIPT_HASH: &str = "BEBE8FDE6F841F433FB868D99C9E890C87E2A9ADB5D1CE64FAA24155BF2CD2CB";
const CONTRACT_HASH: &str = "73BE4F6C295857DE8BC255FC752777BE83B99E785E45176BD283BFD924802270";
const MANIFEST: &[u8] = include_bytes!("../native-sr-private-review/native-sr-inputs.json");
const PREPARE: &[u8] = include_bytes!("../native-sr-private-review/prepare-native-sr-private.ps1");
const CONTRACT: &[u8] = include_bytes!("../native-sr-private-review/private-setup-contract.ps1");
const RECIPE: &[(&str,&[u8])] = &[
 ("CMakeLists.txt",include_bytes!("../native-sr-private-review/recipe/CMakeLists.txt")),
 ("provider.cpp",include_bytes!("../native-sr-private-review/recipe/provider.cpp")),
 ("policy.hpp",include_bytes!("../native-sr-private-review/recipe/policy.hpp")),
 ("guide_contract.hpp",include_bytes!("../native-sr-private-review/recipe/guide_contract.hpp")),
 ("depth_contract.hpp",include_bytes!("../native-sr-private-review/recipe/depth_contract.hpp")),
 ("policy_test.cpp",include_bytes!("../native-sr-private-review/recipe/policy_test.cpp")),
 ("guide_contract_test.cpp",include_bytes!("../native-sr-private-review/recipe/guide_contract_test.cpp")),
 ("depth_contract_test.cpp",include_bytes!("../native-sr-private-review/recipe/depth_contract_test.cpp")),
 ("ffx_abi_test.cpp",include_bytes!("../native-sr-private-review/recipe/ffx_abi_test.cpp")),
 ("LICENSE",include_bytes!("../native-sr-private-review/recipe/LICENSE")),
 ("NOTICE",include_bytes!("../native-sr-private-review/recipe/NOTICE")),
 ("THIRD-PARTY-NOTICES.txt",include_bytes!("../native-sr-private-review/recipe/THIRD-PARTY-NOTICES.txt")),
];

fn digest(bytes: &[u8]) -> String {format!("{:X}",Sha256::digest(bytes))}
fn valid_sha(s:&str)->bool{s.len()==64&&s.bytes().all(|b| b.is_ascii_hexdigit())}
fn string<'a>(v:&'a Value,key:&str)->Result<&'a str>{v[key].as_str().with_context(||format!("Missing private receipt field: {key}"))}
fn safe_relative(s:&str)->bool {
 !s.is_empty() && s.split('/').all(|n|{
  !n.is_empty() && n != "." && n != ".." && !n.ends_with('.') &&
  n.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-.".contains(&b)) &&
  {let stem=n.split('.').next().unwrap().to_ascii_uppercase();!["CON","PRN","AUX","NUL","COM1","COM2","COM3","COM4","COM5","COM6","COM7","COM8","COM9","LPT1","LPT2","LPT3","LPT4","LPT5","LPT6","LPT7","LPT8","LPT9"].contains(&stem.as_str())}
 })
}
pub fn valid_attempt_id(id:&str)->bool {
 id.strip_prefix("launcher-").is_some_and(|s|s.len()==12&&s.bytes().all(|b|b.is_ascii_alphanumeric()))
}
fn manifest()->Result<Value>{
 ensure!(digest(MANIFEST)==MANIFEST_HASH && digest(PREPARE)==SCRIPT_HASH && digest(CONTRACT)==CONTRACT_HASH,"Private source recipe integrity failed");
 let m:Value=serde_json::from_slice(MANIFEST)?;
 ensure!(m["schema"]==1&&m["providerSourceCommit"]==SOURCE&&m["nvidiaCommit"]==NVIDIA&&m["amdCommit"]==AMD&&m["licenseSha256"]==LICENSE_HASH&&m["managedProviderApproved"]==false&&m["publicationEligible"]==false,"Unexpected private source manifest");
 let recipe=m["recipeFiles"].as_array().context("Missing recipe inventory")?;
 ensure!(recipe.len()==RECIPE.len(),"Unexpected recipe size");
 for (path,bytes) in RECIPE {
  let matching:Vec<_>=recipe.iter().filter(|r|r["path"]==*path).collect();
  ensure!(matching.len()==1&&matching[0]["bytes"]==bytes.len() as u64&&matching[0]["sha256"]==digest(bytes)&&safe_relative(path),"Private recipe file differs: {path}");
 }
 let rows=m["acquisitions"].as_array().context("Missing official acquisitions")?;
 ensure!(rows.len()==15,"Unexpected acquisition count");
 let mut seen=BTreeSet::new();
 for r in rows{
  let path=string(r,"relativePath")?;let url=string(r,"url")?;
  ensure!(safe_relative(path)&&seen.insert(path.to_ascii_lowercase())&&valid_sha(string(r,"sha256")?),"Invalid official input");
  let prefix=match string(r,"publisher")?{"NVIDIA"=>format!("https://github.com/NVIDIA/DLSS/raw/{NVIDIA}/"),"AMD"=>format!("https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/{AMD}/"),_=>anyhow::bail!("Unknown SDK publisher")};
  ensure!(url.starts_with(&prefix)&&r["maxBytes"].as_u64().is_some_and(|n|n>0&&n<=60_000_000),"Unpinned acquisition");
 }
 Ok(m)
}
fn ordinary(path:&Path,is_dir:bool)->Result<fs::Metadata>{
 let meta=fs::symlink_metadata(path)?;
 ensure!(!meta.file_type().is_symlink() && ((is_dir&&meta.is_dir())||(!is_dir&&meta.is_file())),"Unexpected private path type");
 #[cfg(windows)] { use std::os::windows::fs::MetadataExt;ensure!(meta.file_attributes()&0x400==0,"Private path reparse point refused"); }
 Ok(meta)
}
pub fn ordinary_ancestors(path:&Path)->Result<()>{
 ensure!(path.is_absolute(),"Private stage path must be absolute");
 for a in path.ancestors(){ordinary(a,true)?;}
 Ok(())
}
fn checked_file(root:&Path,relative:&str)->Result<std::path::PathBuf>{
 ensure!(safe_relative(relative),"Invalid private relative path");
 let p=root.join(relative);
 ordinary_ancestors(p.parent().context("No private parent")?)?;
 ordinary(&p,false)?;
 Ok(p)
}
fn read_json(root:&Path,path:&str)->Result<(Value,String)>{
 let p=checked_file(root,path)?;let n=ordinary(&p,false)?.len();
 ensure!(n<=256*1024,"Private receipt oversized");
 let b=fs::read(p)?;
 Ok((serde_json::from_slice(&b)?,digest(&b)))
}
fn file_digest(root:&Path,path:&str,max:u64)->Result<(u64,String)>{
 let p=checked_file(root,path)?;
 let meta=ordinary(&p,false)?;ensure!(meta.len()>0&&meta.len()<=max,"Private file size refused");
 let mut f=fs::File::open(&p)?;let mut h=Sha256::new();
 let mut buf=[0u8;64*1024];let mut total=0u64;
 loop{let n=f.read(&mut buf)?;if n==0{break}total+=n as u64;ensure!(total<=max,"Private input grew");h.update(&buf[..n]);}
 ensure!(total==meta.len(),"Private input changed length");Ok((total,format!("{:X}",h.finalize())))
}
fn new_file(root:&Path,relative:&str,bytes:&[u8])->Result<()>{
 ensure!(safe_relative(relative),"Invalid embedded relative path");
 let p=root.join(relative);ordinary_ancestors(p.parent().context("No private parent")?)?;
 let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
 f.write_all(bytes)?;f.sync_all()?;Ok(())
}
/// Only the pinned project source, scripts and notices are materialized.
/// No downloaded proprietary SDK or model is embedded, even in a review build.
pub fn extract_source(root:&Path)->Result<()>{
 manifest()?;ordinary_ancestors(root)?;
 fs::create_dir(root.join("recipe"))?;
 new_file(root,"native-sr-inputs.json",MANIFEST)?;
 new_file(root,"prepare-native-sr-private.ps1",PREPARE)?;
 new_file(root,"private-setup-contract.ps1",CONTRACT)?;
 for (name,data) in RECIPE{new_file(root,&format!("recipe/{name}"),data)?;}
 Ok(())
}
fn verify_metadata(m:&Value,r:&Value,consent:&Value,consent_hash:&str)->Result<()>{
 ensure!(r["schema"]==1&&r["state"]=="LOCAL_BUILD_COMPLETE_NOT_GPU_OR_GAME_TESTED"&&r["sourceCommit"]==SOURCE&&r["manifestSha256"]==MANIFEST_HASH&&r["nvidiaCommit"]==NVIDIA&&r["amdCommit"]==AMD&&r["consentSha256"]==consent_hash&&r["cpuTestsExpectedAndPassed"]==3&&r["ffxAbiObjectBuilt"]==true,"Private build receipt identity invalid");
 ensure!(r["managedProviderApproved"]==false&&r["publicationEligible"]==false&&r["directGpuProbeVerified"]==false&&r["actualTitleEvaluationVerified"]==false,"Local receipt may not approve a runtime");
 ensure!(consent["schema"]==1&&consent["userAttested"]==true&&consent["nvidiaCommit"]==NVIDIA&&consent["amdCommit"]==AMD&&consent["licenseSha256"]==LICENSE_HASH&&consent["licenseUrl"]==m["licenseUrl"]&&consent["privateLocalUseOnly"]==true&&consent["mayRedistribute"]==false,"Private user attestation invalid");
 ensure!(r["providerBytes"].as_u64().is_some_and(|n|(4096..=5_000_000).contains(&n))&&valid_sha(string(r,"providerSha256")?),"Private local build artifact identity missing");
 let rows=m["acquisitions"].as_array().context("Missing manifest input list")?;
 let observed=r["verifiedInputs"].as_array().context("Missing actual inputs")?;
 ensure!(rows.len()==observed.len(),"Private input list length differs");
 let mut seen=BTreeSet::new();
 for row in rows{
  let path=string(row,"relativePath")?;let list:Vec<_>=observed.iter().filter(|x|x["path"]==path).collect();
  ensure!(list.len()==1&&seen.insert(path.to_ascii_lowercase()),"Duplicated or missing input");
  let x=list[0];let n=x["bytes"].as_u64().context("Missing actual input length")?;
  ensure!(n>0&&n<=row["maxBytes"].as_u64().context("Missing maximum")?&&(row["bytes"].is_null()||row["bytes"]==n)&&x["sha256"]==row["sha256"]&&x["signer"]==row["signer"],"Private input receipt differs: {path}");
 }
 Ok(())
}
/// Independent rehash of all fixed official inputs and recipe plus the local
/// artifact identity. This remains preparation evidence ONLY, not a trust pin.
pub fn inspect_attempt(root:&Path,id:&str)->Result<String>{
 ensure!(valid_attempt_id(id)&&root.file_name().and_then(|n|n.to_str())==Some(id),"Wrong private attempt");
 ordinary_ancestors(root)?;
 let m=manifest()?;
 let (_,actual_manifest)=read_json(root,"native-sr-inputs.json")?;
 ensure!(actual_manifest==MANIFEST_HASH,"Copied manifest differs");
 let (r,_)=read_json(root,"private-preparation-receipt.json")?;
 let (consent,consent_hash)=read_json(root,"consent.json")?;
 verify_metadata(&m,&r,&consent,&consent_hash)?;
 for row in m["recipeFiles"].as_array().unwrap(){
  let path=format!("recipe/{}",string(row,"path")?);let size=row["bytes"].as_u64().unwrap();
  let (n,h)=file_digest(root,&path,size)?;ensure!(n==size&&row["sha256"]==h,"Private recipe changed: {path}");
 }
 for row in m["acquisitions"].as_array().unwrap(){
  let path=string(row,"relativePath")?;
  let (n,h)=file_digest(root,path,row["maxBytes"].as_u64().unwrap())?;
  let rec=r["verifiedInputs"].as_array().unwrap().iter().find(|x|x["path"]==path).unwrap();
  ensure!(rec["bytes"]==n&&row["sha256"]==h,"Private official input changed: {path}");
 }
 let provider=root.join("provider");ordinary_ancestors(&provider)?;
 let names=fs::read_dir(&provider)?.map(|e|e.map(|e|e.file_name().to_string_lossy().into_owned())).collect::<std::io::Result<BTreeSet<_>>>()?;
 ensure!(names==["amd_fidelityfx_loader_dx12.dll","amd_fidelityfx_upscaler_dx12.dll","ngx-data","nvngx_dlss.dll"].into_iter().map(str::to_owned).collect(),"Unexpected private provider files");
 ordinary(&provider.join("ngx-data"),true)?;
 // Nothing executable may have been introduced through the data folder.
 ensure!(fs::read_dir(provider.join("ngx-data"))?.next().is_none(),"Unexpected private model data contents");
 let (n,h)=file_digest(root,"provider/amd_fidelityfx_loader_dx12.dll",5_000_000)?;
 ensure!(r["providerBytes"]==n&&r["providerSha256"]==h,"Local provider changed");
 Ok(h)
}

#[cfg(test)]
mod tests{
 use super::*;
 use serde_json::json;
 fn fixture()->(Value,Value,Value){
  let m=manifest().unwrap();let inputs:Vec<_>=m["acquisitions"].as_array().unwrap().iter().map(|row|json!({"path":row["relativePath"],"bytes":row["bytes"].as_u64().unwrap_or(1),"sha256":row["sha256"],"signer":row["signer"]})).collect();
  let c=json!({"schema":1,"userAttested":true,"nvidiaCommit":NVIDIA,"amdCommit":AMD,"licenseSha256":LICENSE_HASH,"licenseUrl":m["licenseUrl"],"privateLocalUseOnly":true,"mayRedistribute":false});
  let r=json!({"schema":1,"state":"LOCAL_BUILD_COMPLETE_NOT_GPU_OR_GAME_TESTED","sourceCommit":SOURCE,"manifestSha256":MANIFEST_HASH,"nvidiaCommit":NVIDIA,"amdCommit":AMD,"consentSha256":"test-consent","cpuTestsExpectedAndPassed":3,"ffxAbiObjectBuilt":true,"managedProviderApproved":false,"publicationEligible":false,"directGpuProbeVerified":false,"actualTitleEvaluationVerified":false,"providerBytes":50000,"providerSha256":"A".repeat(64),"verifiedInputs":inputs});
  (m,r,c)
 }
 #[test]fn exact_embedded_recipe_is_source_only(){assert!(manifest().is_ok());assert!(RECIPE.iter().all(|(n,_)|!n.ends_with(".dll")&&!n.ends_with(".lib")));}
 #[test]fn attempt_and_path_are_bounded(){assert!(valid_attempt_id("launcher-A1234567890b"));assert!(!valid_attempt_id("launcher-../123456789"));assert!(!safe_relative("sdk/../evil"));assert!(!safe_relative("C:/foo"));assert!(!safe_relative("sdk/CON.txt"));assert!(!safe_relative("sdk/foo."));}
 #[test]fn genuine_metadata_shape_is_only_prepared(){let(m,r,c)=fixture();assert!(verify_metadata(&m,&r,&c,"test-consent").is_ok());}
 #[test]fn forged_managed_or_gpu_approval_refused(){let(m,r,c)=fixture();for flag in ["managedProviderApproved","publicationEligible","actualTitleEvaluationVerified","directGpuProbeVerified"]{let mut val=r.clone();val[flag]=json!(true);assert!(verify_metadata(&m,&val,&c,"test-consent").is_err());}}
 #[test]fn missing_or_transferred_acceptance_refused(){let(m,r,c)=fixture();let mut val=c.clone();val["userAttested"]=json!(false);assert!(verify_metadata(&m,&r,&val,"test-consent").is_err());val=c.clone();val["mayRedistribute"]=json!(true);assert!(verify_metadata(&m,&r,&val,"test-consent").is_err());assert!(verify_metadata(&m,&r,&c,"another-consent").is_err());}
 #[test]fn wrong_vendor_pin_or_duplicate_refused(){let(m,r,c)=fixture();let mut val=r.clone();val["verifiedInputs"][0]["sha256"]=json!("bad");assert!(verify_metadata(&m,&val,&c,"test-consent").is_err());val=r.clone();val["verifiedInputs"][1]=val["verifiedInputs"][0].clone();assert!(verify_metadata(&m,&val,&c,"test-consent").is_err());}
 #[test]fn truncated_cpu_or_wrong_source_refused(){let(m,r,c)=fixture();let mut val=r.clone();val["cpuTestsExpectedAndPassed"]=json!(2);assert!(verify_metadata(&m,&val,&c,"test-consent").is_err());val=r.clone();val["sourceCommit"]=json!("other");assert!(verify_metadata(&m,&val,&c,"test-consent").is_err());}
}
