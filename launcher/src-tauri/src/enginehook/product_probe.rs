//! Parser for an actual owned, pinned product capability probe. No
//! serialized receipt can construct this token. Exit zero alone is insufficient.
use super::{Resolution,product_graphics::ProductQuality};
use anyhow::{Result, ensure, Context};
use sha2::{Digest,Sha256};
use std::collections::BTreeMap;

#[derive(Clone,Debug,PartialEq,Eq)]
pub(super) struct ProbeProof { quality:ProductQuality,resolution:Resolution, adapter_key:String, luid:String, receipt_sha:String }
impl ProbeProof {
    pub(super) fn quality(&self)->ProductQuality{self.quality}
    pub(super) fn resolution(&self)->Resolution{self.resolution}
    pub(super) fn adapter_key(&self)->&str{&self.adapter_key}
    pub(super) fn luid(&self)->&str{&self.luid}
    pub(super) fn receipt_sha(&self)->&str{&self.receipt_sha}
}
fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|b.is_ascii_hexdigit())}
fn one<'a>(lines:&[&'a str],prefix:&str)->Result<(usize,&'a str)>{
    let mut rows=lines.iter().enumerate().filter(|(_,line)|line.starts_with(prefix));
    let Some((i,row))=rows.next()else{anyhow::bail!("Missing actual product capability evidence: {prefix}")};
    ensure!(rows.next().is_none(),"Duplicate product capability evidence: {prefix}");
    Ok((i,*row))
}
fn fields(row:&str,prefix:&str)->Result<BTreeMap<String,String>>{
    let mut out=BTreeMap::new();
    for word in row.strip_prefix(prefix).context("Wrong probe row prefix")?.split_whitespace(){
        let (k,v)=word.split_once('=').context("Malformed probe field")?;
        ensure!(!k.is_empty()&&!v.is_empty()&&out.insert(k.to_owned(),v.to_owned()).is_none(),"Duplicate or empty probe field");
    }
    Ok(out)
}
fn dim(text:&str)->Option<(u32,u32)>{
    let (w,h)=text.split_once('x')?;let (w,h)=(w.parse().ok()?,h.parse().ok()?);
    (w>0&&h>0).then_some((w,h))
}
fn budget(row:&str,prefix:&str)->Result<()>{
    let f=fields(row,prefix)?;
    ensure!(f.len()==2,"Unexpected budget fields");
    let usage=f.get("video_usage").context("Missing budget usage")?.parse::<u64>()?;
    let budget=f.get("budget").context("Missing video budget")?.parse::<u64>()?;
    ensure!(budget>0&&usage<=budget,"Invalid actual video budget");
    Ok(())
}
pub(super) fn parse_owned_probe(quality:ProductQuality,success:bool,owned_remaining:u32,
    stdout:&[u8],stderr:&[u8])->Result<ProbeProof>{
    parse_owned_probe_for(quality,Resolution::P1440,success,owned_remaining,stdout,stderr)
}
pub(super) fn parse_owned_probe_for(quality:ProductQuality,resolution:Resolution,success:bool,owned_remaining:u32,stdout:&[u8],stderr:&[u8])->Result<ProbeProof>{
    ensure!(success&&owned_remaining==0&&stdout.is_empty()&&stderr.len()<=64*1024,
        "Owned product capability probe failed, left children, or returned unexpected output");
    let text=std::str::from_utf8(stderr)?;let lines:Vec<_>=text.lines().collect();
    ensure!(!lines.iter().any(|l|l.starts_with("CAPABILITY-PROBE refused")
        ||l.contains("honest-no-provider")||l.contains("actual-evaluate")||l.contains("FG bridge")),
        "Probe refused or ran an unexpected workload");
    let (i0,identity)=one(&lines,"CAPABILITY-PROBE input=")?;
    let f=fields(identity,"CAPABILITY-PROBE ")?;
    let field=|k:&str|f.get(k).map(String::as_str).unwrap_or("");
    ensure!(f.len()==10&&field("input")=="verbatim"&&field("reported_verbatim")=="1"
        &&["wrapper_volume","effect_volume","model_volume"].iter().all(|k|hex(field(k),8))
        &&["wrapper_index","effect_index","model_index"].iter().all(|k|hex(field(k),16)),
        "Probe module file identities not independently proven");
    let idx=|n:&str|format!("{}:{}",field(&format!("{n}_volume")),field(&format!("{n}_index")));
    ensure!(idx("wrapper")!=idx("effect")&&idx("wrapper")!=idx("model")&&idx("effect")!=idx("model"),
        "Provider modules share an unexpected file identity");
    let adapter=field("adapter");let luid=field("luid");
    ensure!(adapter.strip_prefix("10de:").is_some_and(|d|hex(d,4))&&hex(luid,16)
        &&luid.bytes().any(|b|b!=b'0'),"Actual unique NVIDIA adapter identity missing");
    let (i1,before)=one(&lines,"CAPABILITY-PROBE before-device ")?;budget(before,"CAPABILITY-PROBE before-device ")?;
    let (i2,normalized)=one(&lines,"REBORN_PUBLIC_DLSS_SR sdk-path-normalized")?;
    ensure!(normalized=="REBORN_PUBLIC_DLSS_SR sdk-path-normalized mapped_verbatim=1 sdk_verbatim=0 verified_file_ids=4","Actual path normalization proof differs");
    let (i3,path)=one(&lines,"REBORN_PUBLIC_DLSS_SR sdk-path-form")?;
    ensure!(path=="REBORN_PUBLIC_DLSS_SR sdk-path-form feature_verbatim=0 data_verbatim=0 model_file_verified=1 data_directory_verified=1","Model/data path proof differs");
    let (i4,cap)=one(&lines,"REBORN_PUBLIC_DLSS_SR capability-values")?;
    ensure!(cap=="REBORN_PUBLIC_DLSS_SR capability-values reads_ok=1 available=1 needs_driver=0 init_result=0x00000001 expected_success=0x00000001","Actual DLSS capability not admitted");
    let (i5,mode)=one(&lines,"REBORN_PUBLIC_DLSS_SR mode-settings ")?;
    let m=fields(mode,"REBORN_PUBLIC_DLSS_SR mode-settings ")?;
    let mv=|k:&str|m.get(k).map(String::as_str).unwrap_or("");
    let (name,mode_enum)=quality.actual_mode();let enum_value=mode_enum.to_string();
    let (_,w,h)=quality.dimensions_for(resolution);let render=format!("{w}x{h}"); let (ow,oh)=resolution.dimensions(); let output=format!("{ow}x{oh}");
    ensure!(m.len()==9&&mv("mode")==name&&mv("enum")==enum_value.as_str()&&mv("render")==render
        &&mv("output")==output.as_str()&&mv("bounds_verified")=="1"&&mv("admitted")=="1",
        "Requested typed product SR mode was not admitted");
    let min=dim(mv("min")).context("Missing actual min size")?;let max=dim(mv("max")).context("Missing actual max size")?;
    let optimal=dim(mv("optimal")).context("Missing actual optimal size")?;
    ensure!(quality!=ProductQuality::Dlaa||optimal==(ow,oh),"DLAA must report native optimal extent");
    ensure!(min.0<=w&&w<=max.0&&min.1<=h&&h<=max.1&&min.0<=optimal.0&&optimal.0<=max.0
        &&min.1<=optimal.1&&optimal.1<=max.1,"Actual provider render bounds differ");
    let (i6,result)=one(&lines,"CAPABILITY-PROBE result=")?;
    ensure!(result==format!("CAPABILITY-PROBE result=0 context_present=1 flags=0x29 render={render} output={output} no_dispatch=1"),"Actual context result differs");
    let (i7,outcome)=one(&lines,"CAPABILITY-PROBE admitted ")?;
    ensure!(outcome=="CAPABILITY-PROBE admitted provider_id=0x5245424f524e5301 destroy=0 handle_cleared=1 no_evaluation=1","Exact provider admission/cleanup not proved");
    let (i8,after)=one(&lines,"CAPABILITY-PROBE after-capability ")?;budget(after,"CAPABILITY-PROBE after-capability ")?;
    ensure!([i0,i1,i2,i3,i4,i5,i6,i7,i8].windows(2).all(|q|q[0]<q[1]),"Actual capability evidence sequence differs");
    Ok(ProbeProof{quality,resolution,adapter_key:adapter.to_owned(),luid:luid.to_owned(),receipt_sha:format!("{:x}",Sha256::digest(stderr))})
}

#[cfg(test)]
mod tests{
    use super::*;
    fn fixture(quality:ProductQuality)->String{
        let (name,mode)=quality.actual_mode();
        let (_,w,h)=quality.dimensions();
        format!("CAPABILITY-PROBE input=verbatim reported_verbatim=1 wrapper_volume=11111111 wrapper_index=0000000000000001 effect_volume=11111111 effect_index=0000000000000002 model_volume=11111111 model_index=0000000000000003 adapter=10de:2206 luid=0000000000000001\nCAPABILITY-PROBE before-device video_usage=0 budget=1000000000\nREBORN_PUBLIC_DLSS_SR sdk-path-normalized mapped_verbatim=1 sdk_verbatim=0 verified_file_ids=4\nREBORN_PUBLIC_DLSS_SR sdk-path-form feature_verbatim=0 data_verbatim=0 model_file_verified=1 data_directory_verified=1\nREBORN_PUBLIC_DLSS_SR capability-values reads_ok=1 available=1 needs_driver=0 init_result=0x00000001 expected_success=0x00000001\nREBORN_PUBLIC_DLSS_SR mode-settings mode={name} enum={mode} render={w}x{h} output=2560x1440 optimal={w}x{h} min=1280x720 max=2560x1440 bounds_verified=1 admitted=1\nCAPABILITY-PROBE result=0 context_present=1 flags=0x29 render={w}x{h} output=2560x1440 no_dispatch=1\nCAPABILITY-PROBE admitted provider_id=0x5245424f524e5301 destroy=0 handle_cleared=1 no_evaluation=1\nCAPABILITY-PROBE after-capability video_usage=1000 budget=1000000000\n")
    }
    #[test]fn exact_output_extent_is_part_of_probe_identity(){
        let q=ProductQuality::Performance;
        let old=fixture(q);
        let hd=old.replace("1280x720","960x540").replace("2560x1440","1920x1080");
        let uhd=old.replace("2560x1440","3840x2160").replace("1280x720","1920x1080");
        assert!(parse_owned_probe_for(q,Resolution::P1080,true,0,b"",hd.as_bytes()).is_ok());
        assert!(parse_owned_probe_for(q,Resolution::P2160,true,0,b"",uhd.as_bytes()).is_ok());
        assert!(parse_owned_probe_for(q,Resolution::P1440,true,0,b"",hd.as_bytes()).is_err());
        assert!(parse_owned_probe_for(q,Resolution::P1080,true,0,b"",old.as_bytes()).is_err());
        assert!(parse_owned_probe_for(q,Resolution::P2160,true,0,b"",hd.as_bytes()).is_err());
    }
    #[test]fn strict_owned_probe_parser_accepts_only_requested_mode_and_owned_exit(){
        for q in [ProductQuality::Performance,ProductQuality::Balanced,ProductQuality::Quality,ProductQuality::QualityCustom77,ProductQuality::Dlaa]{
            let log=fixture(q);
            let proof=parse_owned_probe(q,true,0,b"",log.as_bytes()).unwrap();
            assert_eq!(proof.quality(),q);
            assert_eq!(proof.adapter_key(),"10de:2206");
            assert!(parse_owned_probe(q,false,0,b"",log.as_bytes()).is_err());
            assert!(parse_owned_probe(q,true,1,b"",log.as_bytes()).is_err());
            assert!(parse_owned_probe(q,true,0,b"unexpected",log.as_bytes()).is_err());
            assert!(parse_owned_probe(q,true,0,b"",log.replace("admitted=1","admitted=0").as_bytes()).is_err());
            assert!(parse_owned_probe(q,true,0,b"",log.replace("provider_id=0x5245424f524e5301","provider_id=0x1").as_bytes()).is_err());
            assert!(parse_owned_probe(q,true,0,b"",format!("{log}CAPABILITY-PROBE honest-no-provider no_evaluation=1\n").as_bytes()).is_err());
        }
        assert!(parse_owned_probe(ProductQuality::Balanced,true,0,b"",fixture(ProductQuality::Performance).as_bytes()).is_err());
        assert!(parse_owned_probe(ProductQuality::QualityCustom77,true,0,b"",fixture(ProductQuality::Quality).as_bytes()).is_err());
        assert!(parse_owned_probe(ProductQuality::Dlaa,true,0,b"",fixture(ProductQuality::Dlaa).replace("optimal=2560x1440","optimal=1706x960").as_bytes()).is_err());
        assert!(parse_owned_probe(ProductQuality::QualityCustom77,true,0,b"",fixture(ProductQuality::QualityCustom77).replace("enum=2","enum=4").as_bytes()).is_err());
    }
}

/// Actual owned local probe before ordinary product Play. The 45-second
/// cutoff is solely for this capability subprocess, never user gameplay.
#[cfg(windows)]
pub(super) fn run_owned(exe:std::path::PathBuf,stage:&std::path::Path,quality:ProductQuality,resolution:Resolution,extent_probe:bool,
    installation:&mut crate::instance::Installation,mut cancelled:impl FnMut()->Result<()>)->Result<ProbeProof>{
    use std::{io::Read,thread,time::{Duration,Instant},process::Command};
    let mode=quality.wire_mode();
    let mut cmd=Command::new(&exe);
    cmd.current_dir(exe.parent().context("Product probe directory missing")?)
        .args(["--native-product-capability",mode]).arg(stage);
    if extent_probe {let (w,h)=resolution.dimensions();cmd.arg(w.to_string()).arg(h.to_string());}
    else {ensure!(resolution==Resolution::P1440,"Legacy product probe only authorizes 1440p");}
    for (key,_) in std::env::vars_os(){
        let upper=key.to_string_lossy().to_ascii_uppercase();
        if ["ENGINEHOOK_","REBORN_","VISE_","NGX_","NVSDK_","DLSS_","FFX_","D3D12_","DXVK_"]
            .iter().any(|prefix|upper.starts_with(prefix)){cmd.env_remove(key);}
    }
    cancelled()?;
    let (job,mut child)=super::Job::spawn(cmd,installation)?;
    fn bounded(mut r:impl Read)->Result<Vec<u8>>{
        let mut retained=Vec::new();let mut buffer=[0u8;8192];let mut overflow=false;
        loop{let n=r.read(&mut buffer)?;if n==0{break;}
            if retained.len()+n<=64*1024&&!overflow{retained.extend_from_slice(&buffer[..n]);}else{overflow=true;}
        }
        ensure!(!overflow,"Product capability probe output exceeded bound");
        Ok(retained)
    }
    let stdout=child.stdout.take().context("Missing probe stdout")?;
    let stderr=child.stderr.take().context("Missing probe stderr")?;
    let out=thread::spawn(move||bounded(stdout));let err=thread::spawn(move||bounded(stderr));
    let deadline=Instant::now()+Duration::from_secs(45);
    let result=(||->Result<std::process::ExitStatus>{
        loop{
            cancelled()?;
            if let Some(status)=child.try_wait()?{
                if !job.active()?{return Ok(status);}
            }
            ensure!(Instant::now()<deadline,"Local product capability probe timed out");
            thread::sleep(Duration::from_millis(50));
        }
    })();
    if result.is_err(){
        job.kill()?;child.wait()?;
        let deadline=Instant::now()+Duration::from_secs(5);
        while job.active()?&&Instant::now()<deadline{thread::sleep(Duration::from_millis(50));}
    }
    ensure!(!job.active()?,"Owned capability subprocess still active");
    installation.reaped();
    let stdout=out.join().map_err(|_|anyhow::anyhow!("Probe stdout reader failed"))??;
    let stderr=err.join().map_err(|_|anyhow::anyhow!("Probe stderr reader failed"))??;
    let status=result?;
    parse_owned_probe_for(quality,resolution,status.success(),0,&stdout,&stderr)
}
