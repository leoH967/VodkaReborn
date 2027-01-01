//! Explicit disposable cross-runtime fixture. Run Classic A, Native B,
//! Classic C, Native D against ONE independent empty fixture root. Actual
//! provider/open/update/current/read code is used, not a reconstructed
//! serializer. Never point this at user saves.
use super::*;
#[path = "../../../../../apps/larp/src/shared_save_lease.rs"]
mod actual_shared_save_lease;
const MARKER:&[u8]=b"REBORN-SHARED-SAVE-DISPOSABLE-V1\n";
const SLOT:&str="RebornInteropFixture";
fn checked_root()->Option<(PathBuf,String)>{
    let root=PathBuf::from(std::env::var_os("REBORN_SHARED_SAVE_TEST_ROOT")?);
    let phase=std::env::var("REBORN_SHARED_SAVE_TEST_PHASE").expect("explicit A/B/C/D phase");
    assert!(root.is_absolute()&&root.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.starts_with("RebornSharedSaveFixture-")));
    use std::os::windows::fs::MetadataExt;
    for ancestor in root.ancestors(){
        let m=std::fs::symlink_metadata(ancestor).unwrap();
        assert!(m.is_dir()&&m.file_attributes()&0x400==0&&!m.file_type().is_symlink());
    }
    let marker=root.join("fixture-only.txt");let m=std::fs::symlink_metadata(&marker).unwrap();
    assert!(m.is_file()&&m.file_attributes()&0x400==0&&!m.file_type().is_symlink());
    assert_eq!(std::fs::read(marker).unwrap(),MARKER);
    Some((root,phase))
}
fn check(container:&Container,version:&str,first:&[u8],second:&[u8]){
    let current=current_named(&container.dir,SLOT).unwrap().unwrap();
    assert_eq!(current.dir.file_name().and_then(|n|n.to_str()),Some(version));
    let values=read(container,None).unwrap();
    assert_eq!(values.len(),2);
    assert_eq!(values.iter().find(|(name,_)|name=="first").unwrap().1.as_slice(),first);
    assert_eq!(values.iter().find(|(name,_)|name=="second").unwrap().1.as_slice(),second);
}
fn write(container:&Container,changes:&[(&str,&[u8])]){
    let update=Update{name:SLOT.into(),dir:container.dir.clone(),display:Some("Disposable interop".into()),
        changes:changes.iter().map(|(name,value)|((*name).into(),Some(value.to_vec()))).collect()};
    assert_eq!(update.submit(),S_OK);
}
#[test]
fn shared_save_disposable_cross_runtime(){
    let Some((root,phase))=checked_root()else{return};
    let data=root.join("data");
    let _lease=actual_shared_save_lease::acquire(&data).unwrap();
    assert!(actual_shared_save_lease::acquire(&data).is_err());
    let saves=data.join("7952987A").join("saves");
    if phase=="A"{assert!(!data.exists(),"Classic A requires a fresh disposable data root")}
    else{assert!(saves.is_dir(),"Run the previous fixture phase first")}
    let provider=Provider::open(&saves,Some("reborn-interoperability-proof")).unwrap();
    let container=provider.container(SLOT);
    match phase.as_str(){
        "A"=>{
            assert!(current_named(&container.dir,SLOT).unwrap().is_none());
            write(&container,&[("first",b"classic first"),("second",b"classic second")]);
            check(&container,"v1",b"classic first",b"classic second");
            println!("REBORN_SHARED_SAVE_INTEROP classic A v1 verified");
        },
        "C"=>{
            check(&container,"v2",b"classic first",b"native second");
            write(&container,&[("first",b"classic third")]);
            check(&container,"v3",b"classic third",b"native second");
            println!("REBORN_SHARED_SAVE_INTEROP classic C v3 verified");
        },
        _=>panic!("Classic fixture only supports phases A/C"),
    }
}
