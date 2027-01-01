//! Offline trophy observation; adapted from Tequila v0.8.2 (dc9231d5), GPL-3.0-or-later,
//! and its VODKA/LMB and Darner attribution. No title data is changed.
use std::{collections::BTreeMap, io::{self, Write}, path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use larp_loader::callhook::{Regs, hook_entry};
mod json;

const COUNTED: usize = 0x220_C530;
const PROLOGUE: [u8; 12] = [0x41,0x57,0x41,0x56,0x41,0x55,0x41,0x54,0x56,0x57,0x55,0x53];
const TITLE: u32 = 0x7952987A;
const BASE_COUNT: u32 = 54;
const MAX_FILE: u64 = 1 << 20;
const QUIET: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry { percent: u8, unlocked_at: Option<u64>, imported: bool }
#[derive(Default, Debug)]
struct Store {
    entries: BTreeMap<u32, Entry>,
    quiet_since: Option<Instant>,
    seeded: bool,
}
impl Store {
    fn parse(text: &str) -> Option<Self> {
        let value = json::parse(text.trim_start_matches('\u{feff}')).ok()?;
        let object = value.as_object()?;
        if object.get("schema")?.as_i64()? != 1 || object.get("title_id")?.as_str()? != "7952987A" { return None }
        let mut store=Self { seeded: object.get("seeded_quiet_import")?.as_bool()?, ..Self::default() };
        for (id, raw) in object.get("entries")?.as_object()? {
            let id: u32=id.parse().ok()?;
            if !(1..=BASE_COUNT).contains(&id) && id != 1000 { return None }
            let row=raw.as_object()?;
            let percent=u8::try_from(row.get("percent")?.as_i64()?).ok()?;
            if percent>100 { return None }
            let unlocked_at=match row.get("unlocked_at")? { json::Value::Null=>None, j=>Some(u64::try_from(j.as_i64()?).ok()?).filter(|x|*x>0) };
            let imported=row.get("imported")?.as_bool()?;
            store.entries.insert(id,Entry{percent,unlocked_at,imported});
        }
        Some(store)
    }
    fn load(path: &Path) -> io::Result<Self> {
        match std::fs::metadata(path) {
            Err(e) if e.kind()==io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
            Ok(meta) if !meta.is_file() || meta.len()>MAX_FILE => return Err(io::Error::new(io::ErrorKind::InvalidData,"invalid trophy store size")),
            _ => {}
        }
        let text=std::fs::read_to_string(path)?;
        Self::parse(&text).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"unknown or malformed trophy store"))
    }
    fn apply(&mut self, updates: &[u8; BASE_COUNT as usize], now: Instant, time: u64) -> bool {
        let mut changed=false;
        if !self.seeded {
            if !updates.iter().any(|&p|p>0) {return false}
            let began=*self.quiet_since.get_or_insert(now);
            if now.saturating_duration_since(began)>=QUIET { self.seeded=true; changed=true; }
        }
        for (i,&percent) in updates.iter().enumerate() {
            if percent==0 || percent>100 {continue}
            let id=i as u32+1;
            let entry=self.entries.entry(id).or_insert(Entry{percent:0,unlocked_at:None,imported:false});
            if percent<=entry.percent {continue}
            entry.percent=percent;
            entry.imported=!self.seeded;
            if percent==100 {entry.unlocked_at=(self.seeded && time>0).then_some(time)}
            changed=true;
        }
        if (1..=BASE_COUNT).all(|id|self.entries.get(&id).is_some_and(|e|e.percent==100)) && !self.entries.contains_key(&1000) {
            self.entries.insert(1000,Entry {percent:100,unlocked_at:(self.seeded&&time>0).then_some(time),imported:!self.seeded});
            changed=true;
        }
        changed
    }
    fn encode(&self) -> String {
        let entries=self.entries.iter().map(|(id,e)|format!(
            "    \"{id}\": {{\"percent\":{},\"unlocked_at\":{},\"imported\":{}}}",
            e.percent,e.unlocked_at.map_or_else(||"null".to_owned(),|n|n.to_string()),e.imported
        )).collect::<Vec<_>>().join(",\n");
        format!("{{\n  \"schema\":1,\"title_id\":\"7952987A\",\"seeded_quiet_import\":{},\"entries\":{{\n{}\n  }}\n}}\n",self.seeded,entries)
    }
}
fn persist(path:&Path, store:&Store)->io::Result<()> {
    // New temp in the very same directory; no changes to saves/settings.
    let part=path.with_file_name(format!("achievements.reborn-{}.tmp",std::process::id()));
    let mut out=std::fs::OpenOptions::new().write(true).create_new(true).open(&part)?;
    let result=(||{out.write_all(store.encode().as_bytes())?;out.sync_all()?;drop(out);std::fs::rename(&part,path)})();
    if result.is_err(){let _=std::fs::remove_file(&part);}
    result
}

struct Mailbox { pending: Mutex<[u8; BASE_COUNT as usize]>, ready: Condvar }
static MAIL: OnceLock<Arc<Mailbox>> = OnceLock::new();
fn record(id:u32,percent:u8) {
    if percent==0 || percent>100 || !(1..=BASE_COUNT).contains(&id){return}
    if let Some(mail)=MAIL.get(){
        let mut pending=mail.pending.lock().unwrap_or_else(|p|p.into_inner());
        let value=&mut pending[(id-1)as usize];
        if percent>*value {*value=percent;mail.ready.notify_one()}
    }
}
fn worker(mail:Arc<Mailbox>,path:PathBuf,mut store:Store){
    loop {
        let updates={
            let pending=mail.pending.lock().unwrap_or_else(|p|p.into_inner());
            let mut pending=mail.ready.wait_while(pending,|p|p.iter().all(|&v|v==0)).unwrap_or_else(|p|p.into_inner());
            std::mem::replace(&mut *pending,[0;BASE_COUNT as usize])
        };
        let time=SystemTime::now().duration_since(UNIX_EPOCH).map_or(0,|d|d.as_secs());
        if store.apply(&updates,Instant::now(),time) {
            if let Err(error)=persist(&path,&store) {
                tracing::warn!(%error,"trophy recording stopped: could not persist local data");
                return;
            }
        }
    }
}
unsafe extern "C" fn counted(regs:*mut Regs){
    use windows_sys::Win32::{Foundation::{GetLastError,SetLastError},System::{Diagnostics::Debug::ReadProcessMemory,Threading::GetCurrentProcess}};
    // The exact title's second argument has the ID/percent fields at +0x10/+0x14.
    // Guarded read (rather than raw dereference) makes an unreadable pointer harmless.
    unsafe {
        let last=GetLastError();
        if let Some(address)=(*regs).rdx.checked_add(0x10) {
            let mut fields=[0u32;2];let mut read=0usize;
            if ReadProcessMemory(GetCurrentProcess(),address as *const _,fields.as_mut_ptr().cast(),8,&mut read)!=0 && read==8 && fields[1]<=100 {
                record(fields[0],fields[1] as u8);
            }
        }
        SetLastError(last);
    }
}
pub fn install_for(hash:&str,base:usize) {
    if !std::env::var("LARP_ACHIEVEMENTS").is_ok_and(|s|s.trim()=="1"){return}
    let title=crate::runtime::title();
    if title.id!=TITLE || title.storage.as_os_str().is_empty() || !hash.eq_ignore_ascii_case(crate::native_actions::BUILD){
        tracing::warn!("trophy recording unavailable for this title or build");return;
    }
    let path=title.storage.with_file_name("achievements.json");
    let store=match Store::load(&path){Ok(s)=>s,Err(error)=>{tracing::warn!(%error,"trophy recording disabled; existing file preserved");return}};
    let mail=Arc::new(Mailbox{pending:Mutex::new([0;BASE_COUNT as usize]),ready:Condvar::new()});
    if MAIL.set(mail.clone()).is_err(){return}
    if let Err(error)=std::thread::Builder::new().name("reborn-trophy-store".into()).spawn(move||worker(mail,path,store)){
        tracing::warn!(%error,"trophy recording worker unavailable");return;
    }
    // Same checked hook ABI as native_actions, before any title thread starts.
    match unsafe{hook_entry(base+COUNTED,&PROLOGUE,counted)} {
        Ok(())=>tracing::info!("offline trophy recording armed"),
        Err(error)=>tracing::warn!(%error,"trophy recording signature mismatch; no hook"),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn genuine_updates_only_monotonic_and_quiet() {
        let mut s=Store::default();let now=Instant::now();let mut p=[0;54];p[0]=100;p[1]=21;
        assert!(s.apply(&p,now,1234));assert_eq!(s.entries[&1],Entry{percent:100,unlocked_at:None,imported:true});
        p[0]=20;p[1]=19;assert!(!s.apply(&p,now,1235));assert_eq!(s.entries[&2].percent,21);
        p[1]=100;assert!(s.apply(&p,now+QUIET,1236));assert_eq!(s.entries[&2].unlocked_at,Some(1236));
        assert_eq!(Store::parse(&s.encode()).unwrap().entries,s.entries);
    }
    #[test] fn atomically_replaces_only_own_store_and_preserves_malformed() {
        let dir=std::env::temp_dir().join(format!("reborn-trophy-test-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path=dir.join("achievements.json");
        let mut s=Store::default();let now=Instant::now();let mut p=[0;54];p[0]=21;
        assert!(s.apply(&p,now,123));persist(&path,&s).unwrap();
        p[0]=100;assert!(s.apply(&p,now+QUIET,321));persist(&path,&s).unwrap();
        assert_eq!(Store::load(&path).unwrap().entries,s.entries);
        std::fs::write(&path,b"{broken").unwrap();assert!(Store::load(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(),b"{broken");
        std::fs::remove_file(path).unwrap();std::fs::remove_dir(dir).unwrap();
    }

    #[test] fn no_false_completion_and_reject_invalid_store() {
        let mut s=Store::default();let now=Instant::now();let mut p=[100;54];p[53]=99;
        assert!(s.apply(&p,now,100));assert!(!s.entries.contains_key(&1000));
        p[53]=100;assert!(s.apply(&p,now+QUIET,110));assert_eq!(s.entries[&1000].unlocked_at,Some(110));
        assert!(Store::parse("{\"schema\":2}").is_none());assert!(Store::parse(&s.encode().replace("\"percent\":100","\"percent\":101")).is_none());
    }
}
