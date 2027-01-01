//! Independent exact, transactional own-menu profile deployment.
//!
//! PRIVATE helper: caller MUST hold the ordinary Native installation/runner
//! lease, verify the exact managed runtime/package/vendor manifest and actual
//! enabled menu binding, exclude running title, and archive only diagnostics
//! recognized by the existing OwnMenuBinding before calling. Never expose as
//! an unguarded frontend command. No product pin/approval supplied here.
use anyhow::{bail,ensure,Context,Result};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},fs::{self,File,OpenOptions},io::{Read,Write},path::{Path,PathBuf}};

const MAX_FILE:u64=64<<20;
const MAX_TOTAL:u64=128<<20;
const HISTORY:&str="reborn-own-menu-transactions";
const INTENT:&str="reborn-own-menu-pending.json";
const NAMES:[&str;9]=[
    "VISE/licenses/VISE.txt",
    "VISE/plugins/reborn-settings.asi",
    "VISE/profiles/1.0.2.1.json",
    "VISE/profiles/natives.1.0.2.1.json",
    "VISE/reborn-native-menu-attestation.txt",
    "VISE/reborn-native-menu.manifest",
    "VISE/vise.ini",
    "VISE/vise_core.dll",
    "VISE/vise_kelvaroq_hook.dll",
];

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct FilePin<'a>{pub path:&'a str,pub bytes:u64,pub sha256:&'a str}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct MenuPin<'a>{
    pub package_sha256:&'a str,
    pub manifest_blake3:&'a str,
    pub files:&'a [FilePin<'a>],
}
fn digest_ok(s:&str)->bool{s.len()==64&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))}
impl MenuPin<'_>{
    fn checked(self)->Result<()>{
        ensure!(digest_ok(self.package_sha256)&&digest_ok(self.manifest_blake3),
            "Invalid compiled own-menu package identity");
        let mut paths=BTreeSet::new();let mut total=0u64;
        for f in self.files{
            ensure!(NAMES.contains(&f.path)&&paths.insert(f.path)&&digest_ok(f.sha256)&&f.bytes>0&&f.bytes<=MAX_FILE,
                "Invalid or duplicated compiled own-menu file");
            total=total.checked_add(f.bytes).context("Own-menu size overflow")?;
        }
        ensure!(paths.len()==NAMES.len()&&total<=MAX_TOTAL,"Own-menu pin must contain exactly the nine sealed files");
        Ok(())
    }
    fn id(self)->PinId{PinId{package_sha256:self.package_sha256.into(),manifest_blake3:self.manifest_blake3.into()}}
}
#[derive(Clone,Debug,PartialEq,Eq,Deserialize,Serialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct PinId{package_sha256:String,manifest_blake3:String}

fn ordinary_meta(path:&Path)->Result<Option<fs::Metadata>>{
    match fs::symlink_metadata(path){
        Ok(m)=>{
            ensure!(!m.file_type().is_symlink(),"Own-menu reparse/symlink refused");
            #[cfg(windows)] {
                use std::os::windows::fs::MetadataExt;
                ensure!(m.file_attributes()&0x400==0,"Own-menu reparse point refused");
            }
            Ok(Some(m))
        },
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),
        Err(e)=>Err(e.into()),
    }
}
fn ordinary_ancestors(path:&Path)->Result<()>{
    ensure!(path.is_absolute(),"Own-menu roots must be absolute");
    for a in path.ancestors(){
        if let Some(m)=ordinary_meta(a)?{ensure!(m.is_dir(),"Own-menu ancestor is not a directory")}
    }
    Ok(())
}
fn directory(path:&Path)->Result<bool>{
    match ordinary_meta(path)?{
        Some(m)=>{ensure!(m.is_dir(),"Expected ordinary own-menu directory");Ok(true)},
        None=>Ok(false),
    }
}
fn create_dir(path:&Path)->Result<()>{
    if !directory(path)?{fs::create_dir(path)?;}
    ensure!(directory(path)?,"Own-menu directory missing after creation");
    Ok(())
}

// Handle-based physical file closure. The Windows implementation refuses
// reparse, nonordinary files and all external/internal hard links. Unix
// code is only useful for disposable CPU unit fixtures, never Windows Play.
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
struct Identity{volume:u64,index:u64,bytes:u64}
#[cfg(windows)]
fn identity(file:&File)->Result<Identity>{
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct Info{attrs:u32,creation:[u32;2],access:[u32;2],write:[u32;2],
        volume:u32,size_high:u32,size_low:u32,links:u32,index_high:u32,index_low:u32}
    #[link(name="kernel32")]
    unsafe extern "system"{fn GetFileInformationByHandle(handle:*mut std::ffi::c_void,info:*mut Info)->i32;}
    let mut info=std::mem::MaybeUninit::<Info>::zeroed();
    ensure!(unsafe{GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())}!=0,
        "Cannot inspect exact own-menu file identity");
    let i=unsafe{info.assume_init()};
    ensure!(i.attrs&0x410==0&&i.links==1,"Own-menu file must be ordinary and single-link");
    Ok(Identity{volume:i.volume as u64,index:((i.index_high as u64)<<32)|i.index_low as u64,
        bytes:((i.size_high as u64)<<32)|i.size_low as u64})
}
#[cfg(unix)]
fn identity(file:&File)->Result<Identity>{
    use std::os::unix::fs::MetadataExt;
    let m=file.metadata()?;
    ensure!(m.is_file()&&m.nlink()==1,"Own-menu file must be ordinary and single-link");
    Ok(Identity{volume:m.dev(),index:m.ino(),bytes:m.len()})
}
#[cfg(not(any(windows,unix)))]
fn identity(_file:&File)->Result<Identity>{bail!("Own-menu file identity verification unavailable")}

fn read_file(path:&Path,max:u64)->Result<(File,Identity)>{
    let meta=ordinary_meta(path)?.context("Required own-menu file missing")?;
    ensure!(meta.is_file()&&meta.len()<=max,"Invalid or oversized own-menu file");
    let mut opts=OpenOptions::new();opts.read(true);
    #[cfg(windows)] {
        use std::os::windows::fs::OpenOptionsExt;
        // Retain stable contents while reading/copying, no write or delete
        // sharing; the caller's installation lease excludes managed peers.
        opts.share_mode(1);
    }
    let f=opts.open(path)?;let i=identity(&f)?;
    ensure!(i.bytes==meta.len()&&i.bytes<=max,"Own-menu file changed before opening");
    Ok((f,i))
}

#[derive(Debug,PartialEq,Eq)]
struct Witness{identity:Identity,sha256:String}
fn hash_copy(path:&Path,pin:&FilePin<'_>,dest:Option<&Path>)->Result<Witness>{
    let (mut file,initial)=read_file(path,MAX_FILE)?;
    ensure!(initial.bytes==pin.bytes,"Own-menu file length differs: {}",pin.path);
    let mut out=if let Some(dest)=dest{
        ensure!(ordinary_meta(dest)?.is_none(),"Own-menu staging refuses overwrite");
        Some(OpenOptions::new().write(true).create_new(true).open(dest)?)
    }else{None};
    let mut h=Sha256::new();let mut bytes=0;let mut buffer=[0u8;65536];
    loop{
        let n=file.read(&mut buffer)?;if n==0{break}
        bytes+=n as u64;ensure!(bytes<=pin.bytes,"Own-menu source grew");
        h.update(&buffer[..n]);if let Some(f)=out.as_mut(){f.write_all(&buffer[..n])?;}
    }
    let actual=format!("{:x}",h.finalize());
    ensure!(identity(&file)?==initial&&bytes==pin.bytes&&actual==pin.sha256,
        "Own-menu file identity/digest changed: {}",pin.path);
    if let Some(f)=out{f.sync_all()?;}
    Ok(Witness{identity:initial,sha256:actual})
}

// Unlike broad runtime scans, only static nine files and their exact
// ancestors are accepted. The writable profile may have an EMPTY known
// .enginehook diagnostics directory AFTER the existing narrow archiver.
fn inventory(root:&Path,profile:bool)->Result<BTreeSet<String>>{
    let mut seen=BTreeSet::new();let mut count=0;
    if !directory(root)?{return Ok(seen)}
    fn walk(root:&Path,at:&Path,profile:bool,seen:&mut BTreeSet<String>,count:&mut usize)->Result<()>{
        ensure!(directory(at)?,"Own-menu directory disappeared");
        for e in fs::read_dir(at)?{
            *count+=1;ensure!(*count<=32,"Unexpected own-menu directory inventory");
            let path=e?.path();let m=ordinary_meta(&path)?.context("Own-menu entry vanished")?;
            let rel=path.strip_prefix(root)?.to_str().context("Non-Unicode own-menu entry")?.replace('\\',"/");
            if m.is_dir(){
                if profile&&rel==".enginehook"{
                    ensure!(fs::read_dir(&path)?.next().is_none(),
                        "Own-menu diagnostics must be preserved by the owned diagnostic archiver first");
                    continue
                }
                ensure!(matches!(rel.as_str(),"VISE"|"VISE/licenses"|"VISE/plugins"|"VISE/profiles"),
                    "Unexpected Native mods directory; preserved: {rel}");
                walk(root,&path,profile,seen,count)?;
            }else{
                ensure!(m.is_file()&&NAMES.contains(&rel.as_str())&&seen.insert(rel.clone()),
                    "Unexpected Native mods file; preserved: {rel}");
            }
        }
        Ok(())
    }
    walk(root,root,profile,&mut seen,&mut count)?;
    Ok(seen)
}
fn exact(root:&Path,pin:MenuPin<'_>,profile:bool)->Result<BTreeMap<String,Witness>>{
    pin.checked()?;
    let actual=inventory(root,profile)?;
    let expected: BTreeSet<String>=NAMES.iter().map(|p|(*p).into()).collect();
    ensure!(actual==expected,"Incomplete or unexpected own-menu closure");
    let mut rows=BTreeMap::new();
    for f in pin.files{rows.insert(f.path.into(),hash_copy(&root.join(f.path),f,None)?);}
    Ok(rows)
}
// Authenticate package root in read-only status/preview, independently of
// whether writable profile menu exists. Caller also binds package receipt,
// vendor list and actual host's BLAKE3 manifest verification.
pub(super) fn verify_package_menu(package_own_menu:&Path,pin:MenuPin<'_>)->Result<()>{
    ordinary_ancestors(package_own_menu)?;exact(package_own_menu,pin,false).map(|_|())
}

#[derive(Clone,Copy,Debug)]
enum Existing<'a>{Missing,Known(MenuPin<'a>)}
fn inspect_profile<'a>(mods:&Path,target:MenuPin<'a>,known:&[MenuPin<'a>])->Result<Existing<'a>>{
    let files=inventory(mods,true)?;
    if files.is_empty(){
        ensure!(!directory(&mods.join("VISE"))?,"Partial/unowned empty VISE stage; preserved");
        return Ok(Existing::Missing)
    }
    if exact(mods,target,true).is_ok(){return Ok(Existing::Known(target))}
    for &pin in known{
        pin.checked()?;
        if exact(mods,pin,true).is_ok(){return Ok(Existing::Known(pin))}
    }
    bail!("Native mods contain unknown/modified files; preserve them and review before installing the built-in menu")
}
#[derive(Clone,Debug,Deserialize,Serialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Intent{schema_version:u32,transaction:String,previous:Option<PinId>,target:PinId}
fn transaction_name_ok(s:&str)->bool{s.starts_with("txn-")&&s.len()>4&&s.len()<=96
    &&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b't'|b'x'|b'n'|b'-'))}
fn read_intent(path:&Path)->Result<Option<Intent>>{
    if ordinary_meta(path)?.is_none(){return Ok(None)}
    let (mut f,i)=read_file(path,65536)?;let mut bytes=Vec::new();f.read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64==i.bytes&&identity(&f)?==i,"Own-menu deployment intent changed");
    let x:Intent=serde_json::from_slice(&bytes).context("Interrupted/malformed own-menu intent; retained for recovery")?;
    ensure!(x.schema_version==1&&transaction_name_ok(&x.transaction),"Unknown own-menu deployment intent; preserved");
    Ok(Some(x))
}
fn find_pin<'a>(id:&PinId,target:MenuPin<'a>,known:&[MenuPin<'a>])->Result<MenuPin<'a>>{
    let mut matched=None;
    for pin in std::iter::once(target).chain(known.iter().copied()){
        pin.checked()?;
        if pin.id()==*id{
            ensure!(matched.is_none_or(|old|old==pin),"Ambiguous compiled own-menu recovery pin");
            matched=Some(pin);
        }
    }
    matched.context("Own-menu recovery references unapproved package/menu; preserved")
}
fn transaction_dir(history:&Path)->Result<PathBuf>{
    let timestamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos();
    for seq in 0..100{
        let p=history.join(format!("txn-{}-{}-{}",timestamp,std::process::id(),seq));
        match fs::create_dir(&p){
            Ok(())=>{ensure!(directory(&p)?,"Own-menu transaction directory missing");return Ok(p)},
            Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},
            Err(e)=>return Err(e.into()),
        }
    }
    bail!("Could not reserve own-menu transaction directory")
}
fn copy_stage(src:&Path,dst:&Path,target:MenuPin<'_>)->Result<()>{
    verify_package_menu(src,target)?;
    create_dir(dst)?;
    for f in target.files{
        let path=dst.join(f.path);
        let parent=path.parent().context("Invalid stage path")?;
        // All relative ancestors are fixed and supplied by the nine paths.
        let mut missing=Vec::new();let mut at=parent;
        while at!=dst{
            if !directory(at)?{missing.push(at.to_owned());}
            at=at.parent().context("Invalid own-menu stage ancestor")?;
        }
        for dir in missing.into_iter().rev(){create_dir(&dir)?;}
        hash_copy(&src.join(f.path),f,Some(&path))?;
    }
    exact(dst,target,false)?;
    Ok(())
}
fn rename_stage(from_root:&Path,to_root:&Path,pin:MenuPin<'_>,from_profile:bool,to_profile:bool)->Result<()>{
    let before=exact(from_root,pin,from_profile)?;
    let from=from_root.join("VISE");let to=to_root.join("VISE");
    ensure!(!directory(&to)?,"Own-menu destination exists; not overwritten");
    ensure!(directory(to_root)?,"Own-menu destination parent missing");
    fs::rename(&from,&to)?;
    ensure!(exact(to_root,pin,to_profile)?==before,"Own-menu rename changed file identity; both stages preserved");
    Ok(())
}
fn finish_intent(pointer:&Path,tx:&Path)->Result<()>{
    let target=tx.join("completed-intent.json");
    ensure!(ordinary_meta(&target)?.is_none(),"Own-menu completion record already exists");
    fs::rename(pointer,target).context("Own-menu committed but completion intent could not be archived; recover before next launch")
}

// Recover only exact known phases, never infer ownership from a pathname.
// All three roots are generated from this exact profile and transaction id.
fn recover<'a>(data:&Path,history:&Path,pointer:&Path,intent:Intent,target:MenuPin<'a>,known:&[MenuPin<'a>])->Result<()>{
    ensure!(directory(history)?,"Own-menu history directory missing/reparse; recovery preserved");
    let tx=history.join(&intent.transaction);
    let staged=tx.join("new");let previous=tx.join("previous");let mods=data.join("mods");
    for d in [&tx,&staged,&previous,&mods]{ensure!(directory(d)?,"Own-menu transaction directory missing")}
    let new_pin=find_pin(&intent.target,target,known)?;
    let old_pin=intent.previous.as_ref().map(|id|find_pin(id,target,known)).transpose()?;
    let active_has=directory(&mods.join("VISE"))?;
    let new_has=directory(&staged.join("VISE"))?;
    let old_has=directory(&previous.join("VISE"))?;
    // Complete after crash between new atomic rename and durable completion.
    if active_has&&exact(&mods,new_pin,true).is_ok(){
        ensure!(!new_has&&old_has==old_pin.is_some(),"Ambiguous own-menu committed recovery; preserved");
        if let Some(old)=old_pin{exact(&previous,old,false)?;}
        ensure!(inventory(&staged,false)?.is_empty(),"Unexpected retained own-menu stage");
        if old_pin.is_none(){ensure!(inventory(&previous,false)?.is_empty(),"Unexpected retained menu archive");}
        return finish_intent(pointer,&tx)
    }
    ensure!(new_has,"Authenticated staged own-menu missing; previous preserved");
    exact(&staged,new_pin,false)?;
    match old_pin{
        Some(old) if active_has&&!old_has=>{
            // First move with verified physical file identity.
            ensure!(inventory(&previous,false)?.is_empty(),"Previous menu archive is not empty");
            rename_stage(&mods,&previous,old,true,false)?;
        }
        Some(old) if !active_has&&old_has=>{exact(&previous,old,false)?;ensure!(inventory(&mods,true)?.is_empty(),"Unexpected mods after old menu moved");}
        Some(_)=>bail!("Ambiguous previous own-menu recovery; preserved"),
        None=>ensure!(!active_has&&!old_has&&inventory(&mods,true)?.is_empty()&&inventory(&previous,false)?.is_empty(),
            "Unexpected existing mods for first own-menu installation"),
    }
    let moved=rename_stage(&staged,&mods,new_pin,false,true);
    if let Err(error)=moved{
        // Restore only an exact retained old menu if destination is STILL
        // absent; if a rename succeeded but verification failed, preserve all
        // actual bytes and require explicit review, never overwrite.
        if let Some(old)=old_pin{
            if !directory(&mods.join("VISE"))?{
                rename_stage(&previous,&mods,old,false,true).context("Could not restore previous own menu; durable intent/old files retained")?;
            }
        }
        return Err(error).context("Own-menu deployment incomplete; intent retained for exact recovery")
    }
    exact(&mods,new_pin,true)?;
    if let Some(old)=old_pin{exact(&previous,old,false)?;}
    finish_intent(pointer,&tx)
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum ProfileState{Ready,StageNeeded,RecoveryPending}
/// Read-only closure check when no own diagnostic files are present. The
/// integration may separately accept exact known diagnostics through the
/// existing OwnMenuBinding verifier; archive them only under owned Play.
pub(super) fn preview_profile<'a>(data:&Path,target:MenuPin<'a>,known:&[MenuPin<'a>])->Result<ProfileState>{
    target.checked()?;ordinary_ancestors(data)?;
    if read_intent(&data.join(INTENT))?.is_some(){return Ok(ProfileState::RecoveryPending)}
    Ok(match inspect_profile(&data.join("mods"),target,known)?{
        Existing::Known(pin) if pin==target=>ProfileState::Ready,
        _=>ProfileState::StageNeeded,
    })
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Outcome{AlreadyReady,Installed,Recovered}
/// CALL ONLY under exact owned ordinary Native Play lease; package_own_menu
/// must be the verified selected variant directory's direct own-menu child.
pub(super) fn deploy<'a>(data:&Path,package_own_menu:&Path,target:MenuPin<'a>,known:&[MenuPin<'a>])->Result<Outcome>{
    target.checked()?;
    ordinary_ancestors(data)?;ordinary_ancestors(package_own_menu)?;
    ensure!(directory(data)?&&directory(package_own_menu)?,"Own-menu data/package root missing");
    let d=data.canonicalize()?;let p=package_own_menu.canonicalize()?;
    ensure!(!d.starts_with(&p)&&!p.starts_with(&d),"Own-menu package/profile paths overlap");
    verify_package_menu(package_own_menu,target)?;
    let mods=data.join("mods");let history=data.join(HISTORY);let pointer=data.join(INTENT);
    let restored=if let Some(intent)=read_intent(&pointer)?{
        ensure!(directory(&history)?,"Own-menu history directory missing; pending request retained");
        recover(data,&history,&pointer,intent,target,known)?;true
    }else{false};
    let existing=inspect_profile(&mods,target,known)?;
    if matches!(existing,Existing::Known(pin) if pin==target){
        return Ok(if restored{Outcome::Recovered}else{Outcome::AlreadyReady})
    }
    // Existing known identical menu bytes can belong to another package
    // revision; inspect_profile preferentially matches target bytes and
    // returns AlreadyReady. No redundant mutable-profile replacement.
    create_dir(&mods)?;create_dir(&history)?;
    let tx=transaction_dir(&history)?;let staged=tx.join("new");let previous=tx.join("previous");
    create_dir(&previous)?;copy_stage(package_own_menu,&staged,target)?;
    let old_pin=match existing{Existing::Missing=>None,Existing::Known(pin)=>Some(pin)};
    // Verify again after copying. Existing exact closure must still match the
    // chosen predecessor before writing the durable intent to move it.
    match (old_pin,inspect_profile(&mods,target,known)?){
        (None,Existing::Missing)=>{},
        (Some(old),Existing::Known(current)) if old==current=>{},
        _=>bail!("Native own-menu profile changed during stage; preserved"),
    }
    let intent=Intent{schema_version:1,transaction:tx.file_name().and_then(|n|n.to_str()).context("Invalid own-menu transaction name")?.into(),
        previous:old_pin.map(MenuPin::id),target:target.id()};
    ensure!(ordinary_meta(&pointer)?.is_none(),"Own-menu recovery already pending");
    let mut file=OpenOptions::new().write(true).create_new(true).open(&pointer)?;
    file.write_all(&serde_json::to_vec_pretty(&intent)?)?;file.sync_all()?;drop(file);
    recover(data,&history,&pointer,intent,target,known)?;
    Ok(Outcome::Installed)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn pin(root:&Path,tag:&str,package:&str,manifest:&str)->MenuPin<'static>{
        fs::create_dir_all(root).unwrap();
        let mut files=Vec::new();
        for name in NAMES{
            let p=root.join(name);fs::create_dir_all(p.parent().unwrap()).unwrap();
            let content=format!("{tag}:{name}");fs::write(p,content.as_bytes()).unwrap();
            let sha=Box::leak(format!("{:x}",Sha256::digest(content.as_bytes())).into_boxed_str());
            files.push(FilePin{path:name,bytes:content.len() as u64,sha256:sha});
        }
        MenuPin{package_sha256:Box::leak(package.to_owned().into_boxed_str()),
            manifest_blake3:Box::leak(manifest.to_owned().into_boxed_str()),files:Box::leak(files.into_boxed_slice())}
    }
    #[test]
    fn stage_upgrade_rollback_preserve_exact_archives_and_refuse_unknown(){
        let dir=tempfile::tempdir().unwrap();let data=dir.path().join("profile");fs::create_dir(&data).unwrap();
        let a=dir.path().join("package-a");let b=dir.path().join("package-b");
        let pa=pin(&a,"previous",&"a".repeat(64),&"b".repeat(64));
        let pb=pin(&b,"next",&"c".repeat(64),&"d".repeat(64));let known=[pa,pb];
        assert_eq!(preview_profile(&data,pa,&known).unwrap(),ProfileState::StageNeeded);
        assert!(!data.join("mods").exists());
        assert_eq!(deploy(&data,&a,pa,&known).unwrap(),Outcome::Installed);
        assert_eq!(preview_profile(&data,pa,&known).unwrap(),ProfileState::Ready);
        assert_eq!(deploy(&data,&a,pa,&known).unwrap(),Outcome::AlreadyReady);
        let prior=exact(&data.join("mods"),pa,true).unwrap();
        assert_eq!(deploy(&data,&b,pb,&known).unwrap(),Outcome::Installed);
        assert!(fs::read_dir(data.join(HISTORY)).unwrap().flatten().any(|e|
            exact(&e.path().join("previous"),pa,false).ok().as_ref()==Some(&prior)));
        assert_eq!(deploy(&data,&a,pa,&known).unwrap(),Outcome::Installed);
        let extra=data.join("mods/VISE/plugins/unowned.asi");fs::write(&extra,b"preserve").unwrap();
        assert!(deploy(&data,&b,pb,&known).is_err());assert_eq!(fs::read(extra).unwrap(),b"preserve");
        assert!(verify_package_menu(&a,pa).is_ok());
    }
    #[test]
    fn interrupted_after_old_rename_recovers_only_exact_known_stages(){
        let dir=tempfile::tempdir().unwrap();let data=dir.path().join("data");fs::create_dir(&data).unwrap();
        let a=dir.path().join("a");let b=dir.path().join("b");
        let pa=pin(&a,"a",&"a".repeat(64),&"b".repeat(64));
        let pb=pin(&b,"b",&"c".repeat(64),&"d".repeat(64));let known=[pa,pb];
        deploy(&data,&a,pa,&known).unwrap();
        let history=data.join(HISTORY);let tx=transaction_dir(&history).unwrap();
        let staged=tx.join("new");let previous=tx.join("previous");create_dir(&previous).unwrap();
        copy_stage(&b,&staged,pb).unwrap();
        let marker=Intent{schema_version:1,transaction:tx.file_name().unwrap().to_str().unwrap().into(),
            previous:Some(pa.id()),target:pb.id()};
        fs::write(data.join(INTENT),serde_json::to_vec(&marker).unwrap()).unwrap();
        rename_stage(&data.join("mods"),&previous,pa,true,false).unwrap();
        assert_eq!(preview_profile(&data,pb,&known).unwrap(),ProfileState::RecoveryPending);
        assert_eq!(deploy(&data,&b,pb,&known).unwrap(),Outcome::Recovered);
        assert!(exact(&previous,pa,false).is_ok());
        assert!(exact(&data.join("mods"),pb,true).is_ok());assert!(!data.join(INTENT).exists());
    }
    #[test]
    fn package_extra_and_hardlink_rejected_without_profile_writes(){
        let dir=tempfile::tempdir().unwrap();let data=dir.path().join("data");fs::create_dir(&data).unwrap();
        let package=dir.path().join("pkg");
        let p=pin(&package,"content",&"a".repeat(64),&"b".repeat(64));
        let extra=package.join("VISE/plugins/unknown.asi");fs::write(&extra,b"unknown").unwrap();
        assert!(deploy(&data,&package,p,&[p]).is_err());assert!(!data.join("mods").exists());
        fs::remove_file(extra).unwrap();
        let source=package.join(NAMES[1]);let outside=dir.path().join("outside");
        fs::hard_link(&source,&outside).unwrap();
        assert!(deploy(&data,&package,p,&[p]).is_err());assert_eq!(fs::read(&outside).unwrap(),fs::read(source).unwrap());
    }
}
