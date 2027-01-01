//! Local Native menu startup-intent handoff. Must enter ordinary managed Play
//! and actual provider capability admission; this file is never an approval.
use super::*;
#[path="restart_wire.rs"] mod wire;

#[derive(Clone,Copy,Debug,Deserialize,Serialize,PartialEq,Eq)]
#[serde(rename_all="kebab-case")]
pub(crate) enum Decision { Apply, Revalidate, Discard }
impl Decision{pub fn applies(self)->bool{matches!(self,Self::Apply|Self::Revalidate)}}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(crate) struct Choice { pub decision:Decision, pub request_sha256:String,
    // FG is session-only, never inferred from the saved INI. Exact frontend
    // user choice is independently re-admitted for the requested target mode.
    pub frame_generation:Option<product_graphics::ProductFrameGeneration> }
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub(super) struct View { pub quality:ProductQuality, pub request_sha256:String, pub valid:bool, pub can_revalidate:bool }
#[derive(Clone,Debug)]
pub(super) struct Pending { raw:String, request:wire::Request, sha256:String, quality:ProductQuality }

impl Pending {
    pub fn load(p:&Paths)->Result<Option<Self>>{
        let path=p.data.join(wire::FILE);no_reparse(&path)?;
        let m=match path.metadata(){
            Ok(m)=>m,Err(e) if e.kind()==ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(e.into())
        };
        ensure!(m.is_file()&&m.len()<=wire::MAX_RECORD as u64,"Invalid Native next-launch quality request; preserved");
        // Exact sidecar file must be independent; the existing candidate
        // inspector checks the same kernel one-link property for these files.
        candidate_single_link_files(&path)?;
        let raw=fs::read_to_string(&path)?;
        let request=wire::Request::parse(&raw).context("Invalid Native next-launch quality request; preserved")?;
        let quality=match request.mode.as_str(){
            "performance"=>ProductQuality::Performance,"balanced"=>ProductQuality::Balanced,
            "quality"=>ProductQuality::Quality,"quality-custom-77"=>ProductQuality::QualityCustom77,
            "dlaa"=>ProductQuality::Dlaa,_=>anyhow::bail!("Unknown Native next-launch quality; preserved")
        };
        Ok(Some(Self{sha256:format!("{:x}",Sha256::digest(raw.as_bytes())),raw,request,quality}))
    }
    pub fn view(&self,p:&Paths,scope:&str,ini:Option<&str>)->View{
        let can_revalidate=self.request.scope==scope&&ini.is_some_and(|text|product_graphics::configured_owned_quality(p,text).is_some());
        let valid=can_revalidate&&ini.is_some_and(|text|self.request.valid_for(scope,text));
        View{quality:self.quality,request_sha256:self.sha256.clone(),valid,can_revalidate}
    }
    pub fn quality(&self)->ProductQuality{self.quality}
    pub fn verify(&self,p:&Paths,scope:&str,ini:Option<&str>,choice:&Choice)->Result<()> {
        ensure!(choice.decision.applies()==choice.frame_generation.is_some(),
            "Queued quality requires an explicit session Frame Generation selection");
        ensure!(valid_review_sha(&choice.request_sha256)&&choice.request_sha256==self.sha256,
            "Native next-launch quality request changed; review it again");
        ensure!(Self::load(p)?.is_some_and(|now|now.raw==self.raw),
            "Native next-launch quality request changed; review it again");
        match choice.decision{
            Decision::Apply=>ensure!(self.view(p,scope,ini).valid,
                "Native next-launch quality request is stale; explicitly review the current revision before retrying"),
            Decision::Revalidate=>ensure!(self.view(p,scope,ini).can_revalidate,
                "Queued Native mode belongs to a different workspace/runtime, or the configured provider changed; discard and queue a fresh request"),
            Decision::Discard=>{},
        }
        Ok(())
    }
    // Called only after the exact validated settings transaction succeeded
    // under the ordinary installation runner lease. A failure preserves the
    // sidecar until explicit review; there is no automatic second apply.
    pub fn consume(&self,p:&Paths,choice:&Choice)->Result<()> {
        ensure!(choice.request_sha256==self.sha256&&Self::load(p)?.is_some_and(|now|now.raw==self.raw),
            "Native next-launch quality request changed after commit; preserved");
        let path=p.data.join(wire::FILE);no_reparse(&path)?;
        fs::remove_file(path).context("Settings transaction completed, but the Native next-launch request could not be cleared. Review the pending request again")?;
        Ok(())
    }
}
