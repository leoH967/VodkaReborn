//! Shared connected-save ownership across Reborn's two renderer runtimes
//! and the launcher save transactions. The current release must use this
//! protocol in BOTH runtimes; an older unmanaged Classic executable does
//! not participate and must not run concurrently against shared saves.
use std::{io,path::{Path,PathBuf}};

pub(crate) const MARKER:&str="REBORN-SHARED-SAVE-LEASE-V1";

/// Normalize the path exactly as the real filesystem sees the nearest
/// existing ancestor, then retain any not-yet-created path components.
fn canonical_home(home:&Path)->io::Result<PathBuf>{
    let written=std::path::absolute(home)?;
    let mut missing=Vec::new();let mut there=written.as_path();
    loop{
        match std::fs::canonicalize(there){
            Ok(real)=>return Ok(missing.iter().rev().fold(real,|folder,name|folder.join(name))),
            Err(e) if e.kind()==io::ErrorKind::NotFound=>{},
            Err(e)=>return Err(e),
        }
        let (Some(parent),Some(name))=(there.parent(),there.file_name())else{
            return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid shared save data path"))
        };
        missing.push(name.to_owned());there=parent;
    }
}
#[cfg(windows)]
fn mutex_name(home:&Path)->io::Result<Vec<u16>>{
    let path=canonical_home(home)?;
    let path=path.to_str().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"non-Unicode shared save data path"))?;
    // Both runtime families use this exact same deterministic algorithm.
    // Collision only refuses a second unrelated run; it cannot allow a
    // concurrent writer for the same path.
    let hash=path.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325u64,|h,b|
        (h^u64::from(b)).wrapping_mul(0x100_0000_01b3));
    Ok(format!("Global\\vodka-reborn-shared-saves-v1-{hash:016x}").encode_utf16().chain([0]).collect())
}
#[cfg(windows)]
#[link(name="kernel32")]
unsafe extern "system"{
    fn CreateMutexW(attributes:*const std::ffi::c_void,initial_owner:i32,name:*const u16)->*mut std::ffi::c_void;
    fn GetLastError()->u32;
    fn ReleaseMutex(handle:*mut std::ffi::c_void)->i32;
    fn CloseHandle(handle:*mut std::ffi::c_void)->i32;
}
#[cfg(windows)]
pub(crate) struct Lease {
    handle:*mut std::ffi::c_void,
    // Windows mutex ownership is thread-affine, including Drop.
    _thread:std::marker::PhantomData<std::rc::Rc<()>>,
}
#[cfg(windows)]
impl Drop for Lease{
    fn drop(&mut self){unsafe{ReleaseMutex(self.handle);CloseHandle(self.handle);}}
}
#[cfg(not(windows))]
pub(crate) struct Lease;

/// Nonblocking and fail closed. Keep on the acquiring thread until save
/// flushing, game exit or the launcher transaction has actually finished.
/// Never unlink or end another process's lease.
pub(crate) fn acquire(home:&Path)->io::Result<Lease>{
    #[cfg(windows)]
    {
        let name=mutex_name(home)?;
        let (handle,error)=unsafe{(CreateMutexW(std::ptr::null(),1,name.as_ptr()),GetLastError())};
        if handle.is_null(){
            return Err(io::Error::new(io::ErrorKind::PermissionDenied,format!("Cannot acquire shared save ownership (Windows {error}); close the other game or save operation first")))
        }
        if error==183{ // ERROR_ALREADY_EXISTS; initial ownership is ignored.
            unsafe{CloseHandle(handle);}
            return Err(io::Error::new(io::ErrorKind::WouldBlock,"Another game or save operation owns these saves. Close it first."))
        }
        Ok(Lease{handle,_thread:std::marker::PhantomData})
    }
    #[cfg(not(windows))]
    {
        // Native sharing is Windows-only. Preserve existing Classic Linux
        // behavior; never interpret this as a cross-runtime Linux lease.
        let _=home;Ok(Lease)
    }
}

#[cfg(all(test,windows))]
mod tests{
    use super::*;
    #[test]
    fn same_canonical_data_owner_refuses_a_second_writer(){
        let root=std::env::temp_dir().join(format!("reborn-save-lease-{}",std::process::id()));
        let a=acquire(&root).unwrap();
        let b=acquire(&root.join("other")).unwrap();
        assert_eq!(acquire(&root).err().unwrap().kind(),io::ErrorKind::WouldBlock);
        drop(b);drop(a);assert!(acquire(&root).is_ok());
    }
}
