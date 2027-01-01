//! Explicit optional full-known static shader / recorded PSO precompile.
//! Only an exact independently reviewed, selected managed Native artifact may
//! run this mode, and only against already prepared, verified reusable data.
//! No settings, conversion owner, runtime activation or rollback writes.
use super::*;
use super::native_update::{self, ReuseProof, Snapshot};

const FULL_SENTINEL: &str = "REBORN_PREWARM_FULL_KNOWN_V1 ";
const MAX_REPORT: usize = 32 * 1024;

fn reviewed(own: &Owner, selected: &SelectedNativeRuntime) -> Result<(ApprovedNativeVariant, native_update::ManagedRelease, &'static str)> {
    let variant = selected.variant.context("Full-known precompile needs a verified, selected Reborn Native runtime")?;
    let release = native_update::compatible(own, &variant)?;
    // The compiled entry is an independent approval of the actual V1 flag
    // and format on these exact bytes, not a claim from the running child.
    let runtime_blake3 = release.prewarm_full_known_v1
        .filter(|v| valid_review_sha(v))
        .context("This verified Native runtime has no reviewed full-known V1 capability")?;
    Ok((variant, release, runtime_blake3))
}
pub(super) fn available(t: &Checked) -> bool {
    t.prepared && reviewed(&t.own, &t.selected_runtime).is_ok()
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Outcome { Complete, Partial }

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Coverage {
    result: Outcome,
    dynamic_unknown: bool,
    verified_asset_reuse: bool,
    title_image: String,
    runtime_image_blake3: String,
    adapter: String,
    adapter_tag: String,
    driver_version: String,
    driver_generation: String,
    shader_identity: String,
    pipeline_identity: String,
    walk_tag: String,
    static_containers: u64,
    static_distinct: u64,
    static_translated: u64,
    static_known: u64,
    static_refused: BTreeMap<String,u64>,
    static_present_refused: u64,
    mesh_built: u64,
    mesh_missing: u64,
    form_built: u64,
    form_missing: u64,
    derive_missing: u64,
    // Exact backend V1 uses either the three effect counters or
    // effect_stage_needed:false, never both.
    effect_translated: Option<u64>,
    effect_known: Option<u64>,
    effect_refused: Option<BTreeMap<String,u64>>,
    effect_stage_needed: Option<bool>,
    shipped_list: bool,
    extra_lists: u64,
    extra_refused: u64,
    extra_records_added: u64,
    list_records: u64,
    listed: u64,
    derived: u64,
    created: u64,
    known: u64,
    duplicate: u64,
    unasked: u64,
    skipped: u64,
    refused_before: u64,
    refused_this_walk: u64,
    unfinished: u64,
    policy_excluded: u64,
    skipped_by: BTreeMap<String,u64>,
}
fn hex_len(s: &str,n:usize) -> bool {
    s.len()==n && s.bytes().all(|b|b.is_ascii_hexdigit())
}
fn identity(s:&str)->bool {
    !s.is_empty() && s.len()<=256 && !s.chars().any(char::is_control)
}
fn actual_adapter(s:&str)->bool {
    let fields:Vec<_>=s.split('-').collect();
    fields.len()==4 && fields[0].eq_ignore_ascii_case("10de")
        && hex_len(fields[1],4)&&hex_len(fields[2],8)&&hex_len(fields[3],2)
}
fn sum_map(values:&BTreeMap<String,u64>)->Result<u64>{
    ensure!(values.len()<=128,"Oversized full-known coverage reason map");
    values.iter().try_fold(0u64, |total,(reason,count)| {
        ensure!(identity(reason)&&*count>0,"Malformed full-known coverage reason");
        total.checked_add(*count).context("Full-known coverage count overflow")
    })
}
impl Coverage {
    fn totals(&self)->Result<(u64,u64)> {
        let total=self.listed.checked_add(self.derived).context("Full-known list count overflow")?;
        let covered=self.created.checked_add(self.known).and_then(|n|n.checked_add(self.duplicate))
            .context("Full-known covered count overflow")?;
        ensure!(covered<=total,"Full-known coverage exceeds actual listed entries");
        Ok((covered,total))
    }
    fn verify(&self,runtime_blake3:&str)->Result<()> {
        ensure!(self.dynamic_unknown&&self.verified_asset_reuse&&self.title_image==BLAKE
            &&self.runtime_image_blake3.eq_ignore_ascii_case(runtime_blake3)
            &&hex_len(runtime_blake3,64)&&actual_adapter(&self.adapter)
            &&hex_len(&self.adapter_tag,16)&&hex_len(&self.driver_version,16)
            &&hex_len(&self.walk_tag,16)
            &&[&self.driver_generation,&self.shader_identity,&self.pipeline_identity].into_iter().all(|v|identity(v)),
            "Full-known coverage does not match the reviewed runtime, title, and actual cache identity");
        let static_refused=sum_map(&self.static_refused)?;
        ensure!(self.static_present_refused<=static_refused,"Invalid full-known static refusal count");
        sum_map(&self.skipped_by)?;
        let effect_refused=match (&self.effect_stage_needed,&self.effect_translated,&self.effect_known,&self.effect_refused) {
            (Some(false),None,None,None)=>0,
            (None,Some(_),Some(_),Some(refused))=>sum_map(refused)?,
            _=>anyhow::bail!("Invalid full-known effect-stage report"),
        };
        let (covered,total)=self.totals()?;
        // Check the backend's visible whole-known completion predicate. The
        // runtime additionally checks actual driver/lost state and shader
        // derived/effect reports before emitting this line; the launcher must
        // not infer completion from arithmetic alone or reject honest partials.
        if self.result==Outcome::Complete {
            ensure!(self.static_containers>0&&self.static_distinct>0
                && static_refused==0&&effect_refused==0
                && self.mesh_missing==0&&self.form_missing==0&&self.derive_missing==0
                && self.extra_refused==0&&self.unasked==0&&self.skipped==0
                && self.refused_before==0&&self.refused_this_walk==0&&self.unfinished==0
                &&total>0&&covered==total,
                "Full-known result claims complete but leaves known coverage unfinished");
        }
        Ok(())
    }
    fn summary(&self)->Result<String>{
        let (covered,total)=self.totals()?;
        // These are entry counts, not unique PSOs. Duplicates count as
        // covered. Do not treat skip and refusal counts as disjoint totals.
        let static_refused=sum_map(&self.static_refused)?;
        let effect_refused=self.effect_refused.as_ref().map(sum_map).transpose()?.unwrap_or(0);
        let state=if self.result==Outcome::Complete{"Complete known coverage"}else{"Partial known coverage"};
        Ok(format!("{state}: {covered}/{total} applicable pipeline entries ({} created, {} cached, {} duplicates); {} skipped, {} prior refusals, {} new refusals, {} unfinished, {} policy-excluded. Static shaders: {} distinct from {} containers, {} translated, {} cached, {static_refused} refused ({} cached refusals); mesh {} built/{} missing, forms {} built/{} missing, {} missing derived stages. Effects: {} translated, {} cached, {effect_refused} refused. Recorded list: {} entries, {} extra lists/{} refused/{} records added, shipped list {}. Future dynamic combinations can still compile.",
            self.created,self.known,self.duplicate,self.skipped,self.refused_before,self.refused_this_walk,self.unfinished,self.policy_excluded,
            self.static_distinct,self.static_containers,self.static_translated,self.static_known,self.static_present_refused,
            self.mesh_built,self.mesh_missing,self.form_built,self.form_missing,self.derive_missing,
            self.effect_translated.unwrap_or(0),self.effect_known.unwrap_or(0),
            self.list_records,self.extra_lists,self.extra_refused,self.extra_records_added,if self.shipped_list{"loaded"}else{"absent"}))
    }
}

/// Per-operation only; not a launch preference, cache marker, approval record,
/// or persistent capability receipt.
pub(super) struct Session {
    selected: SelectedNativeRuntime,
    approved: ApprovedNativeVariant,
    rules: &'static str,
    runtime_blake3: &'static str,
    marker: Option<ActiveNativeVariant>,
    snapshot: Option<Snapshot>,
    config_sha256: Option<String>,
    coverage: Option<Coverage>,
    saw_summary: bool,
    reuse: Option<ReuseProof>,
}
impl Session {
    pub(super) fn plan(t:&Checked)->Result<Self>{
        ensure!(t.prepared,"Prepare Native data before optional full-known precompile");
        let (approved,release,runtime_blake3)=reviewed(&t.own,&t.selected_runtime)?;
        Ok(Self{selected:t.selected_runtime.clone(),approved,rules:release.piece_rules_line,runtime_blake3,
            marker:None,snapshot:None,config_sha256:None,coverage:None,saw_summary:false,reuse:None})
    }
    /// Only under the existing installation/runner lease. Record actual
    /// metadata/size/hash fingerprints as for the verified managed update,
    /// before the exact child starts; the renderer independently validates
    /// the real converted store contents and input archives.
    pub(super) fn arm(&mut self,p:&Paths,own:&Owner)->Result<()>{
        ensure!(self.snapshot.is_none(),"Full-known precompile already started");
        ensure!(selected_native_runtime(p,own,true,false)?==self.selected,"Native runtime changed before full-known precompile");
        let marker=native_update::marker(p)?.context("Full-known Native selection is absent")?;
        ensure!(approved_native_variant(&marker,APPROVED_NATIVE_VARIANTS)?==self.approved,
            "Full-known runtime is no longer the reviewed selection");
        self.marker=Some(marker);
        self.snapshot=Some(Snapshot::capture(p,own,self.rules)?);
        self.config_sha256=Some(sha(&p.config)?);
        Ok(())
    }
    pub(super) fn consume(&mut self,line:&str)->Result<()>{
        if let Some(json)=line.strip_prefix(FULL_SENTINEL) {
            ensure!(self.snapshot.is_some()&&self.coverage.is_none()&&!self.saw_summary&&json.len()<=MAX_REPORT,
                "Unexpected, duplicate or oversized full-known coverage report");
            let coverage:Coverage=serde_json::from_str(json).context("Invalid full-known V1 coverage report")?;
            coverage.verify(self.runtime_blake3)?;
            self.coverage=Some(coverage);
        } else if prewarm_done(line) {
            ensure!(self.coverage.as_ref().is_some_and(|r|r.result==Outcome::Complete)&&!self.saw_summary,
                "Full-known ordinary warm summary lacks its actual complete coverage report");
            self.saw_summary=true;
        } else if let Some(json)=line.strip_prefix(native_update::REUSE_SENTINEL) {
            ensure!(self.saw_summary&&self.reuse.is_none()&&json.len()<=16384,
                "Unexpected, duplicate or oversized full-known data reuse report");
            let proof:ReuseProof=serde_json::from_str(json).context("Invalid full-known read-only reuse report")?;
            proof.verify(self.snapshot.as_ref().context("Full-known data was not checked before launch")?)?;
            self.reuse=Some(proof);
        }
        Ok(())
    }
    pub(super) fn unchanged(&self,p:&Paths,own:&Owner)->Result<()>{
        let snap=self.snapshot.as_ref().context("Full-known data was not checked before launch")?;
        ensure!(Snapshot::capture(p,own,self.rules)?==*snap
            && Some(sha(&p.config)?)==self.config_sha256
            && native_update::marker(p)?==self.marker
            &&selected_native_runtime(p,own,true,false)?==self.selected,
            "Prepared Native data, settings or selected runtime changed during full-known precompile; no success recorded");
        Ok(())
    }
    pub(super) fn finish(&self,p:&Paths,own:&Owner,success:bool,done:bool,cancelled:bool,
        mut check_cancelled:impl FnMut()->Result<()>)->Result<()>{
        self.unchanged(p,own)?;
        let snap=self.snapshot.as_ref().context("Full-known data was not checked before launch")?;
        // Optional warm never creates/replaces launcher owner, ready, active
        // runtime or rollback receipts. Preserve valid pre-existing markers.
        ensure!(!cancelled,"Full-known precompile stopped; successfully compiled keys may be retained");
        check_cancelled()?;
        let r=self.coverage.as_ref().context("Native did not emit an actual full-known coverage report")?;
        r.verify(self.runtime_blake3)?;
        if r.result==Outcome::Partial {
            ensure!(!success&&!done&&!self.saw_summary&&self.reuse.is_none(),
                "Native full-known partial report contradicts its completion/exit");
            anyhow::bail!("{}. Existing converted data and runtime selection retained; successful shader/pipeline keys may be reused.",r.summary()?);
        }
        ensure!(success&&done&&self.saw_summary,"Full-known precompile did not finish successfully");
        self.reuse.as_ref().context("Missing actual completed read-only data reuse report")?.verify(snap)?;
        let _=r.summary()?;
        check_cancelled()?;
        Ok(())
    }
    pub(super) fn summary(&self)->Option<String>{self.coverage.as_ref()?.summary().ok()}
}

#[cfg(test)]
mod tests {
    use super::*;
    const RUNTIME:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    // Synthetic parser fixtures only; no compiled entry, receipt or child
    // process is generated/admitted by these tests.
    fn fixture()->serde_json::Value{
        serde_json::from_str(&r#"{
          "result":"complete","dynamic_unknown":true,"verified_asset_reuse":true,
          "title_image":"TITLE_FIXTURE","runtime_image_blake3":"RUNTIME_FIXTURE",
          "adapter":"10de-0123-01234567-01","adapter_tag":"0123456789abcdef",
          "driver_version":"0123456789abcdef","driver_generation":"none",
          "shader_identity":"s1","pipeline_identity":"p1","walk_tag":"0123456789abcdef",
          "static_containers":2,"static_distinct":2,"static_translated":1,"static_known":1,
          "static_refused":{},"static_present_refused":0,
          "mesh_built":0,"mesh_missing":0,"form_built":0,"form_missing":0,"derive_missing":0,
          "effect_stage_needed":false,"shipped_list":true,"extra_lists":0,"extra_refused":0,
          "extra_records_added":0,"list_records":4,"listed":4,"derived":1,"created":2,
          "known":2,"duplicate":1,"unasked":0,"skipped":0,"refused_before":0,
          "refused_this_walk":0,"unfinished":0,"policy_excluded":0,"skipped_by":{}
        }"#.replace("TITLE_FIXTURE",BLAKE).replace("RUNTIME_FIXTURE",RUNTIME)).unwrap()
    }
    fn verify(v:serde_json::Value)->Result<Coverage>{
        let c:Coverage=serde_json::from_value(v)?;c.verify(RUNTIME)?;Ok(c)
    }
    #[test]fn capability_is_independent_of_stock_and_plain_reuse(){
        use super::native_update::{ManagedRelease,CONVERSION_CONTRACT};
        let own=Owner{schema_version:1,source_commit:PIN.into(),enginehook_sha256:RUNTIME.into(),
            game_dir:PathBuf::from("fixture-only"),title_sha256:SHA.into()};
        let mut selected=SelectedNativeRuntime{path:PathBuf::from("fixture-only"),variant:None};
        assert!(reviewed(&own,&selected).is_err());
        let mut release=ManagedRelease{delivery:native_update::PackageDelivery::FullArchive,tag:"fixture-only",archive_sha256:RUNTIME,archive_bytes:1,stock_sha256:RUNTIME,
            conversion_contract:CONVERSION_CONTRACT,piece_rules_line:"cpu-stores 01 facts-stores 02",
            prewarm_reuse_existing_v1:false,reuse_verify_only_v1:false,prewarm_full_known_v1:Some(RUNTIME)};
        let mut v=ApprovedNativeVariant{activation_scheme:variant_revision::Scheme::Legacy2,commit:"0123456789abcdef0123456789abcdef01234567",
            source_tree:"0123456789abcdef0123456789abcdef01234567",sha256:RUNTIME,
            native_profile:NativeBuildProfile::Release,build_marker:"fixture-only",build_receipt_sha256:RUNTIME,
            package_receipt_sha256:RUNTIME,vendor_manifest_sha256:RUNTIME,vendor_files:&[],
            heap_headroom:false,dropped_headroom:false,ram_scratch:false,managed:Some(release),managed_latest:false};
        selected.variant=Some(v);assert!(reviewed(&own,&selected).is_err(),"both capabilities required");
        release.prewarm_reuse_existing_v1=true;release.prewarm_full_known_v1=None;
        v.managed=Some(release);selected.variant=Some(v);assert!(reviewed(&own,&selected).is_err());
        release.prewarm_full_known_v1=Some("bad");
        v.managed=Some(release);selected.variant=Some(v);assert!(reviewed(&own,&selected).is_err());
        // Shape-only synthetic test; actual selection separately requires a
        // verified compiled artifact, and no fixture is inserted there.
        release.prewarm_full_known_v1=Some(RUNTIME);
        v.managed=Some(release);selected.variant=Some(v);
        assert_eq!(reviewed(&own,&selected).unwrap().2,RUNTIME);
        assert_eq!(serde_json::to_string(&Action::FullKnown).unwrap(),"\"full-known\"");
        assert_eq!(serde_json::from_str::<Action>("\"full-known\"").unwrap(),Action::FullKnown);
    }
    #[test]fn coverage_requires_exact_identity_counts_and_strict_reuse(){
        let c=verify(fixture()).unwrap();
        assert!(c.summary().unwrap().contains("5/5 applicable pipeline entries"));
        for (key,value) in [
            ("verified_asset_reuse",serde_json::json!(false)),("dynamic_unknown",serde_json::json!(false)),
            ("runtime_image_blake3",serde_json::json!("wrong")),("title_image",serde_json::json!("wrong")),
            ("adapter",serde_json::json!("1002-0123-01234567-01")),("created",serde_json::json!(3)),
            ("skipped",serde_json::json!(1)),("unfinished",serde_json::json!(1)),("extra_refused",serde_json::json!(1)),
            ("static_refused",serde_json::json!({"failed":1})),("mesh_missing",serde_json::json!(1)),
            ("effect_stage_needed",serde_json::json!(true)),
        ]{
            let mut f=fixture();f[key]=value;assert!(verify(f).is_err(),"{key}");
        }
    }
    #[test]fn actual_partial_counts_are_not_promoted_to_complete(){
        let mut f=fixture();f["result"]=serde_json::json!("partial");
        f["created"]=serde_json::json!(1);f["skipped"]=serde_json::json!(1);
        let c=verify(f).unwrap();assert_eq!(c.result,Outcome::Partial);
        assert!(c.summary().unwrap().contains("Partial known coverage: 4/5"));
    }
    #[test]fn exact_v1_shape_and_effect_modes(){
        let mut f=fixture();f.as_object_mut().unwrap().remove("static_refused");assert!(verify(f).is_err());
        let mut f=fixture();f["unexpected"]=serde_json::json!(1);assert!(verify(f).is_err());
        let mut f=fixture();f["effect_known"]=serde_json::json!(1);assert!(verify(f).is_err());
        let mut f=fixture();f.as_object_mut().unwrap().remove("effect_stage_needed");
        f["effect_translated"]=serde_json::json!(1);f["effect_known"]=serde_json::json!(1);f["effect_refused"]=serde_json::json!({});
        assert!(verify(f).is_ok());
    }
}
