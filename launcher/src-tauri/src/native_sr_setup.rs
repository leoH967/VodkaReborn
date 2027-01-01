//! Optional, local-only setup for the user's own DLSS SR provider.
//! This review feature is OFF in ordinary release builds; no local receipt
//! changes a renderer selection or the compiled Native allowlist.
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub review_enabled: bool,
    pub phase: &'static str,
    pub detail: String,
    pub managed_provider_approved: bool,
}
impl Status {
    pub fn initial() -> Self {
        Self::make("review", if cfg!(all(windows, feature = "native-sr-private-review")) {
            "Private setup is optional. Review both official licences, then personally accept the exact NVIDIA SDK terms in the visible console."
        } else {
            "Private setup is not enabled in this build. Public rights review and integrated validation remain required."
        })
    }
    pub fn make(phase: &'static str, detail: impl Into<String>) -> Self {
        Self { review_enabled: cfg!(all(windows, feature = "native-sr-private-review")), phase, detail: detail.into(), managed_provider_approved: false }
    }
    pub fn busy(&self) -> bool { self.phase == "preparing" }
}

#[cfg(all(windows, feature = "native-sr-private-review"))]
pub fn run(
    local: &std::path::Path,
    installation: &mut crate::instance::Installation,
) -> anyhow::Result<Status> {
    use anyhow::{Context, ensure};
    use std::{path::PathBuf, process::Command, thread, time::{Duration, Instant}};
    use crate::native_sr_contract as proof;
    proof::ordinary_ancestors(local)?;
    // Random, owned extraction directory; the separate attempt ID never
    // carries a path, script, licence answer or a provider choice into PowerShell.
    let src=tempfile::Builder::new().prefix("launcher-").rand_bytes(12).tempdir_in(local)?;
    let id=src.path().file_name().and_then(|s|s.to_str()).context("Invalid private attempt id")?;
    ensure!(proof::valid_attempt_id(id),"Invalid private attempt id");
    let stage=local.join("VodkaReborn").join("NativeSR").join("private-not-for-redistribution").join(id);
    ensure!(!stage.exists(),"Private attempt already exists; refuse overwrite");
    proof::extract_source(src.path())?;
    let system = unsafe {
        let mut b=[0u16;32768];
        let n=windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) as usize;
        ensure!(n>0&&n<b.len(),"Windows system directory unavailable");
        PathBuf::from(String::from_utf16(&b[..n])?)
    };
    proof::ordinary_ancestors(&system)?;
    let powershell=system.join("WindowsPowerShell").join("v1.0").join("powershell.exe");
    proof::ordinary_ancestors(powershell.parent().context("No PowerShell parent")?)?;
    let meta=std::fs::symlink_metadata(&powershell)?;
    use std::os::windows::fs::MetadataExt;
    ensure!(meta.is_file()&&!meta.file_type().is_symlink()&&meta.file_attributes()&0x400==0,"System Windows PowerShell missing or redirected");
    let mut cmd=Command::new(powershell);
    cmd.current_dir(src.path()).args(["-NoLogo","-NoProfile","-File"])
        .arg(src.path().join("prepare-native-sr-private.ps1"))
        .args(["-Action","Prepare","-LauncherAttemptId",id]);
    // No stdin/stdout/stderr redirection, no shell arguments containing
    // acceptance, policy bypass, unattended installers, or hidden console.
    for (key,_) in std::env::vars_os(){
        let k=key.to_string_lossy().to_ascii_uppercase();
        if ["ENGINEHOOK_","REBORN_NATIVE_","LARP_","VODKA_","VISE_"].iter().any(|p|k.starts_with(p)){
            cmd.env_remove(key);
        }
    }
    let (job,mut child)=crate::enginehook::Job::spawn_private_console(cmd,installation)?;
    let deadline=Instant::now()+Duration::from_secs(45*60);
    let status=loop {
        if let Some(status)=child.try_wait()?{break status;}
        if Instant::now()>=deadline{
            job.kill()?;child.wait()?;
            let reap_deadline=Instant::now()+Duration::from_secs(5);
            while job.active()?&&Instant::now()<reap_deadline{thread::sleep(Duration::from_millis(50));}
            ensure!(!job.active()?,"Private setup job did not exit after timeout");
            installation.reaped();
            return Ok(Status::make("failed","The private setup window timed out. Any partial attempt is retained; no provider was enabled."));
        }
        thread::sleep(Duration::from_millis(100));
    };
    // The child has exited. No background toolchain workload may outlive
    // the launcher lease; job is scoped to our owned private setup only.
    if job.active()? {
        job.kill()?;
        let deadline=Instant::now()+Duration::from_secs(5);
        while job.active()? && Instant::now()<deadline{thread::sleep(Duration::from_millis(50));}
        ensure!(!job.active()?,"Private setup child did not exit");
        installation.reaped();
        return Ok(Status::make("failed","The private console ended with a child tool still running. No provider was enabled."));
    }
    installation.reaped();
    if !stage.exists() {
        return Ok(Status::make(if status.success(){"cancelled"}else{"failed"},
            if status.success(){"No personal acceptance was recorded. Nothing was downloaded or built."}
            else{"Private setup stopped before consent or preparation. See the console requirements and try again."}));
    }
    if !status.success(){
        return Ok(Status::make("failed","Private setup stopped or failed. Its partial attempt remains private; no provider was enabled."));
    }
    let artifact=proof::inspect_attempt(&stage,id)?;
    Ok(Status::make("prepared",format!("Local build and CPU checks verified ({}…). GPU and managed Native validation still required. Do not redistribute it.",&artifact[..12])))
}

#[cfg(not(all(windows, feature = "native-sr-private-review")))]
pub fn run(_: &std::path::Path, _: &mut crate::instance::Installation) -> anyhow::Result<Status> {
    anyhow::bail!("Private Native SR setup is disabled in this launcher build")
}

#[cfg(test)]
mod tests {
    #[cfg(not(feature = "native-sr-private-review"))]
    #[test]
    fn ordinary_setup_never_enables_private_review() {
        let status = super::Status::initial();
        assert!(!status.review_enabled);
        assert!(!status.managed_provider_approved);
        assert!(!status.busy());
    }
    use super::*;
    #[test] fn every_status_is_unapproved() {
        for phase in ["review","preparing","prepared","cancelled","failed"] {
            assert!(!Status::make(phase,"fixture").managed_provider_approved);
        }
    }
    #[test] fn busy_is_console_only() {
        assert!(Status::make("preparing","fixture").busy());
        assert!(!Status::make("prepared","fixture").busy());
    }
}
