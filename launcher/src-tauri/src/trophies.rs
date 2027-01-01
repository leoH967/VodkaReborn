//! Local offline trophy progress from Tequila-compatible event storage.
//! Adapted from recompdev/tequila v0.8.2 (GPL-3.0-or-later), dc9231d5.
use std::{fs, io::{self, Read}, path::Path};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use crate::{Reply, reply};

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all="camelCase")]
pub struct Trophy { id:u32, percent:u8, unlocked_at:Option<u64> }
#[derive(Debug, Serialize)]
#[serde(rename_all="camelCase")]
pub struct Trophies {
    recorded:bool,trophies:Vec<Trophy>,
    #[serde(skip_serializing_if="Option::is_none")]
    native_available:Option<bool>,
    #[serde(skip_serializing_if="Option::is_none")]
    scope:Option<&'static str>,
}
impl Trophies {
    pub(crate) fn waiting_native()->Self{Self{recorded:false,trophies:Vec::new(),native_available:Some(false),scope:None}}
}

fn parse(text:&str)->Result<Vec<Trophy>>{
    let root:serde_json::Value=serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    ensure!(root["schema"].as_u64()==Some(1) && root["title_id"].as_str()==Some("7952987A"),"Unsupported trophy data format");
    let mut rows=Vec::new();
    for (key,row) in root["entries"].as_object().context("Invalid trophy entries")? {
        let id=key.parse::<u32>()?;
        ensure!((1..=54).contains(&id)||id==1000,"Unknown trophy ID");
        let percent=row["percent"].as_u64().filter(|&p|p<=100).context("Invalid trophy progress")? as u8;
        let unlocked_at=row["unlocked_at"].as_u64().filter(|&t|t>0 && percent==100);
        rows.push(Trophy{id,percent,unlocked_at});
    }
    rows.sort_by_key(|t|t.id);
    Ok(rows)
}
fn list(dir:&Path)->Result<Trophies>{
    ensure!(!dir.as_os_str().is_empty(),"Choose the data folder first.");
    list_file(&dir.join("7952987A").join("achievements.json"))
}
fn list_file(file:&Path)->Result<Trophies>{
    let mut reader=match fs::File::open(file) {
        Ok(f)=>f.take(1_048_577),
        Err(e) if e.kind()==io::ErrorKind::NotFound=>return Ok(Trophies{recorded:false,trophies:Vec::new(),native_available:None,scope:None}),
        Err(e)=>return Err(e).context("Unable to open local trophy data"),
    };
    let mut text=String::new();reader.read_to_string(&mut text)?;
    ensure!(text.len()<=1_048_576,"Trophy data exceeds limit");
    Ok(Trophies{recorded:true,trophies:parse(&text)?,native_available:None,scope:None})
}
pub(crate) fn list_native_verified(file:&Path,scope:&'static str)->Result<Trophies>{
    let mut snapshot=list_file(file)?;
    ensure!(snapshot.recorded&&(scope=="shared"||scope=="native"),"Native trophy report file is unavailable");
    snapshot.native_available=Some(true);snapshot.scope=Some(scope);Ok(snapshot)
}
#[tauri::command]
pub fn list_trophies(data_dir:String)->Reply<Trophies>{reply(list(Path::new(&data_dir)))}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn only_observed_progress_and_dates(){
        let rows=parse(r#"{"schema":1,"title_id":"7952987A","entries":{"10":{"percent":100,"unlocked_at":null},"2":{"percent":20,"unlocked_at":123},"3":{"percent":100,"unlocked_at":456}}}"#).unwrap();
        assert_eq!(rows,vec![Trophy{id:2,percent:20,unlocked_at:None},Trophy{id:3,percent:100,unlocked_at:Some(456)},Trophy{id:10,percent:100,unlocked_at:None}]);
        assert!(parse(r#"{"schema":1,"title_id":"7952987A","entries":{"99":{"percent":100}}}"#).is_err());
        assert!(parse(r#"{"schema":1,"title_id":"7952987A","entries":{"1":{"percent":105}}}"#).is_err());
    }
}
