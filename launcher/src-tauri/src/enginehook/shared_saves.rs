//! Ordinary managed shared saves, independently pinned from graphics and
//! provider choice. Source-only tables stay empty until actual paired
//! Classic/Native builds and disposable bidirectional save proof exist.
use super::*;
const TITLE:&str="7952987A";
const BINDING:&str="shared-classic-binding.v1";
const LIMIT:u64=2<<30;
#[derive(Clone,Copy,Debug,Deserialize,Serialize)]
#[serde(rename_all="kebab-case")]
pub enum Resolution {KeepClassic,UseNative}
impl Resolution{
    fn key(self)->&'static str{match self{Self::KeepClassic=>"keep-classic",Self::UseNative=>"use-native"}}
}
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub(super) struct ConflictInspection{
    pub state:&'static str,
    // Opaque exact comparison identity. Only an actual conflict has a
    // selectable revision; an existing binding is not a new approval.
    pub revision:Option<String>,
}
#[derive(Clone,Copy,Debug)]
struct SharedPin{
    host_sha256:&'static str,
    classic_sha256:&'static str,
    title_sha256:&'static str,
    // Separate candidate-only immutable evidence for an independently
    // copied Classic profile. Production must never supply this field.
    candidate_copy_sha256:Option<&'static str>,
}
// Exact released Classic/Native host and title pair, with actual ordinary
// shared-save binding and loaded existing progress plus prior A/B/C/D proof.
// Candidate and unrelated host pairs remain independently scoped.
const APPROVED_SHARED_SAVE_PINS:&[SharedPin]=&[
    // E5D2 is the C64 host plus presentation/FG-only changes; the save code,
    // title identity, exact Classic core and menu remain byte-identical.
    SharedPin{host_sha256:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",
        classic_sha256:"3c689484ac77067d4f7866e083ee8caefd060bd74888d0fe6c774b1a72087319",
        title_sha256:"e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993",candidate_copy_sha256:None},
    SharedPin{host_sha256:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",
        classic_sha256:"3c689484ac77067d4f7866e083ee8caefd060bd74888d0fe6c774b1a72087319",
        title_sha256:"e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993",candidate_copy_sha256:None},
];
const CANDIDATE_SHARED_SAVE_PINS:&[SharedPin]=&[];
#[derive(Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct ClassicCopyReceipt{
    schema_version:u32,
    host_sha256:String,
    classic_sha256:String,
    title_sha256:String,
    initial_manifest_sha256:String,
    independent_copy:bool,
    source_preserved:bool,
    no_hardlinks:bool,
}
fn selected_pin(selected:&SelectedNativeRuntime,owner:&Owner,candidate:bool)->Result<Option<SharedPin>>{
    let Some(variant)=selected.variant else{return Ok(None)};
    if variant.managed.is_none(){return Ok(None)}
    let table=if candidate{CANDIDATE_SHARED_SAVE_PINS}else{APPROVED_SHARED_SAVE_PINS};
    let mut entries=table.iter().copied().filter(|p|p.host_sha256==variant.sha256);
    let Some(pin)=entries.next()else{return Ok(None)};
    ensure!(entries.next().is_none()&&valid_review_sha(pin.host_sha256)&&valid_review_sha(pin.classic_sha256)
        &&valid_review_sha(pin.title_sha256)&&pin.title_sha256==owner.title_sha256
        &&pin.candidate_copy_sha256.is_some()==candidate
        &&pin.candidate_copy_sha256.is_none_or(valid_review_sha),"Invalid or ambiguous shared-save runtime/title pin");
    Ok(Some(pin))
}
pub(super) fn available(selected:&SelectedNativeRuntime,owner:&Owner,candidate:bool)->bool{
    selected_pin(selected,owner,candidate).ok().flatten().is_some()
}
// The independently staged receipt proves the original copy was unlinked.
// Actual save commits can later create legitimate hard links to immutable
// retained blobs in another version of the SAME connected-save container.
// Do not relax any non-save file or trust a link count alone.
fn linked_blob_version(root:&Path,file:&Path)->Option<(PathBuf,PathBuf)>{
    let rel=file.strip_prefix(root).ok()?;
    let parent=rel.parent()?;
    let container=parent.parent()?;
    // <xuid>/<scid>/<container>/vN/<numeric blob>
    if rel.components().count()!=5||container.components().count()!=3{return None}
    let v=parent.file_name()?.to_str()?.strip_prefix('v')?;
    let v=v.strip_suffix(".new").unwrap_or(v);
    let blob=rel.file_name()?.to_str()?;
    if v.is_empty()||!v.bytes().all(|b|b.is_ascii_digit())||
        blob.is_empty()||!blob.bytes().all(|b|b.is_ascii_digit()){return None}
    let container_name=container.file_name()?.to_str()?;
    let (_,suffix)=container_name.rsplit_once('~')?;
    if suffix.len()!=16||!suffix.bytes().all(|b|b.is_ascii_hexdigit()){return None}
    Some((container.to_owned(),parent.to_owned()))
}
#[cfg(windows)]
fn connected_copy_closed(root:&Path)->Result<u64>{
    use std::os::windows::{fs::OpenOptionsExt,io::AsRawHandle};
    #[repr(C)]
    struct Info{attrs:u32,creation:[u32;2],access:[u32;2],write:[u32;2],
        volume:u32,size_high:u32,size_low:u32,links:u32,index_high:u32,index_low:u32}
    #[link(name="kernel32")]
    unsafe extern "system"{fn GetFileInformationByHandle(handle:*mut std::ffi::c_void,info:*mut Info)->i32;}
    fn identity(file:&fs::File)->Result<((u32,u32,u32),u32,u64)>{
        let mut info=std::mem::MaybeUninit::<Info>::zeroed();
        ensure!(unsafe{GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())}!=0,
            "Cannot verify candidate connected save file identity");
        let i=unsafe{info.assume_init()};
        ensure!(i.attrs&0x410==0&&i.links>0,"Reparse/directory save file or invalid link count");
        Ok(((i.volume,i.index_high,i.index_low),i.links,((i.size_high as u64)<<32)|i.size_low as u64))
    }
    struct Group{handle:fs::File,links:u32,bytes:u64,count:u32,container:Option<PathBuf>,versions:BTreeSet<PathBuf>}
    fn walk(root:&Path,dir:&Path,groups:&mut BTreeMap<(u32,u32,u32),Group>,total:&mut u64,files:&mut usize)->Result<()>{
        no_reparse(dir)?;
        for entry in fs::read_dir(dir)?{
            let path=entry?.path();no_reparse(&path)?;
            let m=fs::symlink_metadata(&path)?;
            if m.is_dir(){walk(root,&path,groups,total,files)?;continue}
            ensure!(m.is_file(),"Unexpected connected save record");
            *files+=1;ensure!(*files<=16384,"Too many connected save names to verify");
            // Keep one read-only handle per physical identity, deny write/delete
            // while verifying all aliases. Managed/runtime/backup participants
            // also hold the same cross-runtime save lease around this scan.
            let file=fs::OpenOptions::new().read(true).share_mode(1).open(&path)?;
            let (id,links,bytes)=identity(&file)?;
            ensure!(m.len()==bytes,"Connected save record changed during verification");
            *total=total.checked_add(bytes).context("Candidate save size overflow")?;
            ensure!(*total<=LIMIT,"Candidate connected saves exceed size limit");
            let mut container=None;let mut version=None;
            if links>1{
                let (c,v)=linked_blob_version(root,&path).context("Only actual numeric blobs in connected save versions may be linked")?;
                container=Some(c);version=Some(v);
            }
            if let Some(g)=groups.get_mut(&id){
                ensure!(g.links==links&&g.bytes==bytes&&links>1&&g.container==container,
                    "Connected save linkage changed or crosses containers");
                ensure!(version.is_some_and(|v|g.versions.insert(v)),"Linked save blobs must belong to distinct versions of one container");
                g.count+=1;
            }else{
                let mut versions=BTreeSet::new();if let Some(v)=version{versions.insert(v);}
                groups.insert(id,Group{handle:file,links,bytes,count:1,container,versions});
            }
        }
        Ok(())
    }
    no_reparse(root)?;
    if !root.try_exists()?{return Ok(0)}
    ensure!(root.is_dir(),"Connected save root not a directory");
    let mut groups=BTreeMap::new();let mut total=0;let mut files=0;
    walk(root,root,&mut groups,&mut total,&mut files)?;
    for (id,g) in groups{
        let actual=identity(&g.handle)?;
        // This is the closure proof: EVERY kernel-reported named hard link
        // must be observed inside this exact owned tree, not a source, backup,
        // another profile, or another container. Never mutate any link.
        ensure!(actual==(id,g.links,g.bytes)&&g.count==g.links,
            "Connected save links are not fully contained in this candidate profile");
    }
    Ok(total)
}
#[cfg(not(windows))]
fn connected_copy_closed(_root:&Path)->Result<u64>{
    anyhow::bail!("Candidate connected-save file identity proof requires Windows")
}
fn candidate_mutable_profile_closed(data:&Path)->Result<u64>{
    let connected=data.join(TITLE).join("saves");
    fn scan(path:&Path,connected:&Path)->Result<u64>{
        no_reparse(path)?;
        if key(path)==key(connected){return connected_copy_closed(path)}
        if !contains(path,connected){return candidate_single_link_files(path)}
        if !path.try_exists()?{return Ok(0)}
        ensure!(path.is_dir(),"Invalid candidate save ancestor");
        let mut size=0u64;
        for entry in fs::read_dir(path)?{
            size=size.checked_add(scan(&entry?.path(),connected)?).context("Candidate profile size overflow")?;
            ensure!(size<=LIMIT,"Candidate profile exceeds independent copy size limit");
        }
        Ok(size)
    }
    // Same canonical mutex as both current renderers and save maintenance.
    // Do not scan a live mutable save tree while its writer owns the lease.
    let _lease=crate::save_import::shared_save_lease::acquire(data)?;
    scan(data,&connected)
}
fn candidate_classic_data(p:&Paths,pin:SharedPin)->Result<PathBuf>{
    let parent=p.root.join("candidate-review").join(&pin.host_sha256[..16]);
    let receipt=parent.join("candidate-classic-save-copy.json");
    ensure!(sha(&receipt)?.eq_ignore_ascii_case(pin.candidate_copy_sha256.context("Missing candidate Classic copy pin")?),
        "The independent candidate Classic save copy receipt differs");
    let copy:ClassicCopyReceipt=read_json(&receipt)?;
    ensure!(copy.schema_version==1&&copy.host_sha256==pin.host_sha256&&copy.classic_sha256==pin.classic_sha256
        &&copy.title_sha256==pin.title_sha256&&copy.independent_copy&&copy.source_preserved&&copy.no_hardlinks
        &&valid_review_sha(&copy.initial_manifest_sha256),"Unverified independent candidate Classic save profile");
    let manifest=parent.join("candidate-classic-save-initial-manifest.json");
    ensure!(sha(&manifest)?==copy.initial_manifest_sha256,"Candidate Classic copy inventory differs");
    let data=parent.join("classic-shared-data");
    ensure!(data.is_dir(),"Candidate Classic save profile missing");
    fixed_local_root(&data)?;
    candidate_single_link_files(&receipt)?;candidate_single_link_files(&manifest)?;
    ensure!(candidate_mutable_profile_closed(&data)?<=LIMIT,"Candidate Classic saves must remain a small independent profile");
    Ok(data)
}
/// Read-only candidate-only Classic hotkey authority. This uses the exact
/// independently staged shared save candidate receipt; it is never a release
/// approval, never accepts the original Classic data path, and cannot be
/// enabled by an arbitrary caller-supplied boolean or frontend receipt.
pub(super) fn classic_hotkey_identity(base:&Path,c:&Config)->Result<Option<String>>{
    let data=&c.paths.data_dir;
    let Some(stage)=data.parent()else{return Ok(None)};
    let Some(review)=stage.parent()else{return Ok(None)};
    let Some(root)=review.parent()else{return Ok(None)};
    let name=|p:&Path,n:&str|p.file_name().and_then(|x|x.to_str()).is_some_and(|s|s.eq_ignore_ascii_case(n));
    if !name(data,"classic-shared-data")||!name(review,"candidate-review"){return Ok(None)}
    let host16=stage.file_name().and_then(|x|x.to_str()).context("Invalid Classic candidate host identity")?;
    ensure!(host16.len()==16&&host16.bytes().all(|b|b.is_ascii_hexdigit()),"Invalid Classic candidate scope");
    let mut matches=CANDIDATE_SHARED_SAVE_PINS.iter().copied().filter(|p|
        valid_review_sha(p.host_sha256)&&p.host_sha256[..16].eq_ignore_ascii_case(host16));
    let pin=matches.next().context("No exact independent Classic candidate copy pin")?;
    ensure!(matches.next().is_none()&&valid_review_sha(pin.classic_sha256)&&valid_review_sha(pin.title_sha256)&&
        pin.candidate_copy_sha256.is_some_and(valid_review_sha)&&CANDIDATE_TEST_NATIVE_VARIANTS.iter().any(|v|v.sha256==pin.host_sha256&&v.managed.is_some()),
        "Unverified or ambiguous Classic candidate runtime/copy identity");
    fixed_local_root(root)?;
    for ancestor in data.ancestors(){no_reparse(ancestor)?;}
    ensure!(c.paths.game_dir.is_absolute()&&c.paths.larp_exe.is_absolute(),"Select actual candidate Classic core and title paths");
    for ancestor in c.paths.larp_exe.ancestors().chain(c.paths.game_dir.ancestors()){no_reparse(ancestor)?;}
    ensure!(sha(&c.paths.larp_exe)?.eq_ignore_ascii_case(pin.classic_sha256),"Select the exact independently built Classic candidate executable");
    let p=Paths::new(root,&c.paths.game_dir);
    check_title(&p)?;
    ensure!(pin.title_sha256.eq_ignore_ascii_case(SHA),"Classic candidate title identity differs");
    let copy=candidate_classic_data(&p,pin)?;
    ensure!(key(&copy)==key(data)&&copy.canonicalize()?==data.canonicalize()?,"Classic candidate data scope differs");
    // candidate_classic_data already proves all names/physical identities,
    // allowing ONLY closed in-container blob links from actual save commits.
    let receipt=stage.join("candidate-classic-save-copy.json");
    let manifest=stage.join("candidate-classic-save-initial-manifest.json");
    candidate_single_link_files(&receipt)?;candidate_single_link_files(&manifest)?;
    let settings=copy.join(TITLE).join("settings.ini");
    ensure!(settings.is_file(),"Copy actual Classic settings into the disposable candidate title profile first");
    let bindings=crate::bindings::resolve_path(&c.paths.bindings,&c.paths.game_dir,&c.paths.data_dir,base);
    for ancestor in bindings.ancestors(){no_reparse(ancestor)?;}
    ensure!(bindings.is_absolute()&&bindings.is_file()&&contains(stage,&bindings)&&
        contains(&stage.canonicalize()?,&bindings.canonicalize()?),"Use an independent copied Classic bindings file in this candidate scope");
    candidate_single_link_files(&bindings)?;
    Ok(Some(format!("classic-candidate-test:{}:{}:{}",pin.host_sha256,pin.classic_sha256,pin.candidate_copy_sha256.expect("checked candidate copy"))))
}
#[derive(Debug)]
pub(super) struct Scope{
    pin:SharedPin,
    classic_core:PathBuf,
    classic_data:PathBuf,
    resolution:Option<Resolution>,
    resolution_revision:Option<String>,
}
impl Scope{
    pub(super) fn plan(p:&Paths,owner:&Owner,selected:&SelectedNativeRuntime,c:&Config,o:&Options)->Result<Option<Self>>{
        let Some(pin)=selected_pin(selected,owner,o.candidate_test)?else{
            ensure!(o.native_shared_save_resolution.is_none(),"No verified shared-save runtime is selected");
            return Ok(None)
        };
        let data=if o.candidate_test{candidate_classic_data(p,pin)?}
            else{crate::config::data_dir(&c.paths.data_dir)?};
        let scope=Self{pin,classic_core:c.paths.larp_exe.clone(),classic_data:data,resolution:o.native_shared_save_resolution,
            resolution_revision:o.native_shared_save_resolution_revision.clone()};
        scope.verify_current(p,selected)?;
        Ok(Some(scope))
    }
    fn verify_current(&self,p:&Paths,selected:&SelectedNativeRuntime)->Result<()>{
        ensure!(selected.variant.is_some_and(|v|v.sha256==self.pin.host_sha256),
            "Selected Native shared-save runtime changed");
        ensure!(self.classic_core.is_absolute(),"Select the current Classic Reborn core");
        for a in self.classic_core.ancestors(){no_reparse(a)?;}
        ensure!(sha(&self.classic_core)?.eq_ignore_ascii_case(self.pin.classic_sha256),
            "Update or select the exact verified Classic core before sharing saves; older unmanaged Classic builds do not participate in the shared-save lease.");
        fixed_local_root(&self.classic_data)?;
        for private in [&p.data,&p.cache,&p.temp,&p.game]{
            ensure!(!intersects(&self.classic_data,private),"Shared Classic saves overlap Native or title data");
        }
        if self.pin.candidate_copy_sha256.is_some(){
            ensure!(candidate_classic_data(p,self.pin)?==self.classic_data,
                "Candidate Classic copy changed during preflight");
        }else{
            ensure!(!intersects(&self.classic_data,&p.root),"Classic saves overlap the Native workspace");
        }
        Ok(())
    }
    /// The already-admitted pairing's title directory, read-only. A missing
    /// or malformed connected-save binding cannot grant a shared trophy view.
    pub(super) fn with_trophy_parent<T>(&self,p:&Paths,selected:&SelectedNativeRuntime,
        read:impl FnOnce(PathBuf)->Result<T>)->Result<Option<T>>{
        self.verify_current(p,selected)?;
        let _lease=crate::save_import::shared_save_lease::acquire(&self.classic_data)?;
        let binding=p.data.join("saves").join(TITLE).join(BINDING);
        for ancestor in binding.ancestors(){no_reparse(ancestor)?;}
        if !binding.try_exists()?{return Ok(None)}
        let m=fs::symlink_metadata(&binding)?;
        ensure!(m.is_file()&&m.len()<=1024,"Shared save binding is not an ordinary receipt");
        candidate_single_link_files(&binding)?;
        let text=fs::read_to_string(&binding)?;
        let lines:Vec<_>=text.lines().collect();
        let hex=|v:&str|v.len()==64&&v.bytes().all(|b|b.is_ascii_hexdigit());
        ensure!(lines.len()==4&&lines[0]=="REBORN-SHARED-SAVES-V1"
            &&lines[1].strip_prefix("classic=").is_some_and(hex)&&lines[2]=="title=7952987A"
            &&lines[3].strip_prefix("legacy=").is_some_and(|v|v=="none"||hex(v))
            &&text.ends_with('\n'),"Shared save binding format differs");
        // The Native recorder's immutable current-build canonical path receipt
        // below proves this actual scope was used; binding existence alone does not.
        read(self.classic_data.join(TITLE)).map(Some)
    }
    fn conflict_revision(&self,old:&str,current:&str)->Result<String>{
        let mut h=Sha256::new();
        for value in [self.pin.host_sha256,self.pin.classic_sha256,self.pin.title_sha256,
            self.pin.candidate_copy_sha256.unwrap_or("production"),
            self.classic_data.to_str().context("Non-Unicode Classic save folder")?,old,current]{
            h.update((value.len() as u64).to_le_bytes());h.update(value.as_bytes());
        }
        Ok(format!("{:x}",h.finalize()))
    }
    /// Only when the player requests Play, not a background/paint poll.
    /// Recheck paired runtime/copy identity and read under the same Classic
    /// mutex backup/restore/runtime use. Never create or mutate save data.
    pub(super) fn inspect(&self,p:&Paths,selected:&SelectedNativeRuntime)->Result<ConflictInspection>{
        self.verify_current(p,selected)?;
        let _lease=crate::save_import::shared_save_lease::acquire(&self.classic_data)?;
        let title=p.data.join("saves").join(TITLE);
        let binding=title.join(BINDING);no_reparse(&binding)?;
        if binding.exists(){return Ok(ConflictInspection{state:"bound",revision:None})}
        let old=tree_digest(&title.join("saves"))?;
        let current=tree_digest(&self.classic_data.join(TITLE).join("saves"))?;
        if let (Some(old),Some(current))=(old.as_deref(),current.as_deref()){
            if old!=current{return Ok(ConflictInspection{state:"conflict",revision:Some(self.conflict_revision(old,current)?)})}
        }
        Ok(ConflictInspection{state:"none",revision:None})
    }
    pub(super) fn arm(&self,p:&Paths,selected:&SelectedNativeRuntime,command:&mut Command)->Result<()>{
        self.verify_current(p,selected)?;
        // Existing actual launcher installation lease already held. This
        // separate current Classic mutex serializes backup/decision checks
        // against direct current runtime, including other installations.
        let _lease=crate::save_import::shared_save_lease::acquire(&self.classic_data)?;
        let title=p.data.join("saves").join(TITLE);
        let binding=title.join(BINDING);
        no_reparse(&binding)?;
        let first=!binding.exists();
        let mut backup=None;
        if first{
            let old=tree_digest(&title.join("saves"))?;
            let current=tree_digest(&self.classic_data.join(TITLE).join("saves"))?;
            let conflict=old.is_some()&&current.is_some()&&old!=current;
            ensure!(!conflict||self.resolution.is_some(),
                "shared-save-conflict: Native and Classic have different saves. Both remain untouched. Choose which complete progress to use.");
            ensure!(self.resolution.is_none()||conflict,
                "Shared save conflict changed; review the current save sets before selecting a resolution.");
            if conflict{
                let revision=self.conflict_revision(old.as_deref().unwrap(),current.as_deref().unwrap())?;
                ensure!(self.resolution_revision.as_deref()==Some(revision.as_str()),
                    "shared-save-conflict: Save files changed since you reviewed them. Both remain untouched; review the conflict again.");
            }
            if current.is_some(){
                backup=crate::save_import::before_shared_native(&self.classic_data)?;
                ensure!(backup.is_some(),"Could not preserve existing Classic saves before sharing");
            }
        }else{
            ensure!(self.resolution.is_none(),"Shared save resolution is one-time; reload the existing binding before changing it");
        }
        // Scope was checked twice and actual canonical backup is complete.
        // Native reacquires the same lease and independently rechecks the
        // backup/legacy tree identity before any canonical save writes.
        command.env("REBORN_SHARED_SAVE_PROTOCOL","v1")
            .env("REBORN_SHARED_CLASSIC_DATA_DIR",&self.classic_data);
        if let Some(backup)=backup{command.env("REBORN_SHARED_SAVE_BACKUP_ID",backup);}
        if let Some(resolution)=self.resolution{
            command.env("REBORN_SHARED_SAVE_RESOLUTION",resolution.key());
        }
        Ok(())
    }
}
/// Read-only comparison before backup/choice. Never invoke a recovery parser
/// that can prune old versions. Ignore timestamps, not names or contents.
fn tree_digest(root:&Path)->Result<Option<String>>{
    no_reparse(root)?;
    if !root.try_exists()?{return Ok(None)}
    ensure!(root.is_dir(),"Save root is not a directory");
    fn walk(root:&Path,dir:&Path,files:&mut Vec<PathBuf>)->Result<()>{
        for e in fs::read_dir(dir)?{
            let path=e?.path();no_reparse(&path)?;
            let m=fs::symlink_metadata(&path)?;
            if m.is_dir(){walk(root,&path,files)?}
            else{
                ensure!(m.is_file(),"Unexpected save record");
                files.push(path.strip_prefix(root)?.to_owned());
                ensure!(files.len()<=16384,"Too many save files to compare");
            }
        }
        Ok(())
    }
    let mut files=Vec::new();walk(root,root,&mut files)?;
    if files.is_empty(){return Ok(None)}
    files.sort();let mut total=0u64;let mut digest=Sha256::new();let mut buffer=[0u8;65536];
    for rel in files{
        let path=root.join(&rel);no_reparse(&path)?;
        let m=fs::symlink_metadata(&path)?;ensure!(m.is_file(),"Save record changed");
        total=total.checked_add(m.len()).context("Save size overflow")?;
        ensure!(total<=LIMIT,"Save tree too large for automatic comparison");
        let name=rel.to_str().context("Non-Unicode save name")?.replace('\\',"/");
        digest.update((name.len() as u64).to_le_bytes());digest.update(name.as_bytes());digest.update(m.len().to_le_bytes());
        let mut file=fs::File::open(path)?;let mut read=0u64;
        loop{let n=file.read(&mut buffer)?;if n==0{break}read+=n as u64;ensure!(read<=m.len(),"Save record grew");digest.update(&buffer[..n]);}
        ensure!(read==m.len(),"Save record changed");
    }
    Ok(Some(format!("{:x}",digest.finalize())))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn linked_blob_paths_are_only_numeric_versioned_container_members(){
        let r=Path::new("connected");
        for name in ["xuid/scid/Player~1234567890abcdef/v1/0","xuid/scid/Player~1234567890abcdef/v123.new/8"]{
            assert!(linked_blob_version(r,&r.join(name)).is_some());
        }
        for name in ["xuid/scid/Player~1234567890abcdef/v1/manifest","xuid/scid/Player/v1/0","xuid/scid/Player~1234567890abcdef/vx/0","other/0"]{
            assert!(linked_blob_version(r,&r.join(name)).is_none());
        }
    }
    #[cfg(windows)]
    #[test]
    fn closed_connected_links_accept_only_internal_immutable_blob_versions(){
        let temp=tempfile::tempdir().unwrap();let root=temp.path().join("connected");
        let c=root.join("xuid/scid/Player~1234567890abcdef");
        let a=c.join("v1/0");let b=c.join("v2/0");
        fs::create_dir_all(a.parent().unwrap()).unwrap();fs::create_dir_all(b.parent().unwrap()).unwrap();
        fs::write(&a,b"blob").unwrap();fs::hard_link(&a,&b).unwrap();
        assert_eq!(connected_copy_closed(&root).unwrap(),8);
        let external=temp.path().join("external");fs::hard_link(&a,&external).unwrap();
        assert!(connected_copy_closed(&root).is_err());fs::remove_file(external).unwrap();
        let m=c.join("v2/manifest");fs::hard_link(&a,&m).unwrap();
        assert!(connected_copy_closed(&root).is_err());fs::remove_file(m).unwrap();
        let cross=root.join("xuid/scid/Other~1234567890abcdef/v3/0");
        fs::create_dir_all(cross.parent().unwrap()).unwrap();fs::hard_link(&a,&cross).unwrap();
        assert!(connected_copy_closed(&root).is_err());
    }
    #[test]
    fn identical_save_payloads_compare_equal_and_divergence_is_detected(){
        let temp=tempfile::tempdir().unwrap();let a=temp.path().join("a");let b=temp.path().join("b");
        fs::create_dir(&a).unwrap();fs::create_dir(&b).unwrap();
        assert_eq!(tree_digest(&a).unwrap(),None);
        fs::write(a.join("slot"),b"same").unwrap();fs::write(b.join("slot"),b"same").unwrap();
        assert_eq!(tree_digest(&a).unwrap(),tree_digest(&b).unwrap());
        fs::write(b.join("slot"),b"different").unwrap();
        assert_ne!(tree_digest(&a).unwrap(),tree_digest(&b).unwrap());
    }
}
