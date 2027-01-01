//! Pure activation identity policy for immutable managed package revisions.
//! No runtime/package pin or permission is supplied by this helper.
use anyhow::{ensure, Result};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Scheme { Legacy2, Package3 }
impl Scheme {
    pub(super) fn schema(self)->u32{match self{Self::Legacy2=>2,Self::Package3=>3}}
}

#[derive(Clone,Copy,Debug)]
pub(super) struct Pin<'a>{
    pub scheme:Scheme,
    pub commit:&'a str,
    pub host_sha256:&'a str,
    pub profile:&'a str,
    pub package_sha256:&'a str,
    pub managed:bool,
}
#[derive(Clone,Copy,Debug)]
pub(super) struct Marker<'a>{
    pub schema:u32,
    pub commit:&'a str,
    pub host_sha256:&'a str,
    pub profile:&'a str,
    pub package_sha256:Option<&'a str>,
}
fn lower_hex(s:&str,n:usize)->bool{
    s.len()==n&&s.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))
}
impl<'a> Pin<'a>{
    fn validate(self)->Result<()>{
        // Preserve the old exact compiled source/profile format, not a
        // caller-supplied path component.
        ensure!(lower_hex(self.commit,40)&&lower_hex(self.host_sha256,64)
            &&lower_hex(self.package_sha256,64)&&matches!(self.profile,"release"|"release-lowmem"),
            "Invalid compiled Native package revision identity");
        ensure!(self.scheme!=Scheme::Package3||self.managed,
            "Package-qualified Native revision must be managed");
        Ok(())
    }
    pub(super) fn marker(self)->Result<Marker<'a>>{
        self.validate()?;
        Ok(Marker{schema:self.scheme.schema(),commit:self.commit,host_sha256:self.host_sha256,
            profile:self.profile,package_sha256:match self.scheme{Scheme::Legacy2=>None,Scheme::Package3=>Some(self.package_sha256)}})
    }
    pub(super) fn directory(self)->Result<String>{
        self.validate()?;
        Ok(match(self.scheme,self.managed){
            (Scheme::Legacy2,false)=>format!("{}-{}",&self.commit[..12],self.profile),
            (Scheme::Legacy2,true)=>format!("{}-{}-{}",&self.commit[..12],self.profile,&self.host_sha256[..16]),
            (Scheme::Package3,true)=>format!("{}-{}-{}-{}",&self.commit[..12],self.profile,&self.host_sha256[..16],&self.package_sha256[..16]),
            (Scheme::Package3,false)=>unreachable!("validated"),
        })
    }
    pub(super) fn matches(self,marker:Marker<'_>)->Result<bool>{
        self.validate()?;marker.validate()?;
        let exact=self.marker()?;
        Ok(exact.schema==marker.schema&&exact.commit==marker.commit
            &&exact.host_sha256==marker.host_sha256&&exact.profile==marker.profile
            &&exact.package_sha256==marker.package_sha256)
    }
}
impl Marker<'_>{
    pub(super) fn validate(self)->Result<()>{
        ensure!(lower_hex(self.commit,40)&&lower_hex(self.host_sha256,64)
            &&matches!(self.profile,"release"|"release-lowmem"),"Invalid Native activation identity");
        match self.schema{
            2=>ensure!(self.package_sha256.is_none(),"Legacy Native activation must not supply a package revision"),
            3=>ensure!(self.package_sha256.is_some_and(|p|lower_hex(p,64)),
                "Package-qualified Native activation requires the exact package receipt SHA256"),
            _=>anyhow::bail!("Unknown Native activation schema"),
        }
        Ok(())
    }
}

/// Caller provides actual permitted pins for this context (production,
/// explicit test, or separately controlled migration-only). Never chain a
/// test-only marker into ordinary Play. Return exact unique index; no fallback.
pub(super) fn unique_match(marker:Marker<'_>,pins:&[Pin<'_>])->Result<usize>{
    marker.validate()?;
    let mut found=None;
    for (index,pin) in pins.iter().copied().enumerate(){
        if pin.matches(marker)?{
            ensure!(found.is_none(),"Ambiguous compiled Native package revision pin");
            found=Some(index);
        }
    }
    found.ok_or_else(||anyhow::anyhow!("Selected Native package revision is not pinned in this launcher scope"))
}

#[cfg(test)]
mod tests{
    use super::*;
    const C:&str="0123456789abcdef0123456789abcdef01234567";
    const H:&str="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const P:&str="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const Q:&str="cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
    const OLD:Pin<'static>=Pin{scheme:Scheme::Legacy2,commit:C,host_sha256:H,profile:"release-lowmem",package_sha256:P,managed:true};
    const NEW:Pin<'static>=Pin{scheme:Scheme::Package3,package_sha256:Q,..OLD};
    #[test]
    fn same_host_old_and_new_package_are_distinct(){
        let pins=[OLD,NEW];
        assert_eq!(unique_match(OLD.marker().unwrap(),&pins).unwrap(),0);
        assert_eq!(unique_match(NEW.marker().unwrap(),&pins).unwrap(),1);
        assert_eq!(OLD.directory().unwrap(),"0123456789ab-release-lowmem-aaaaaaaaaaaaaaaa");
        assert_eq!(NEW.directory().unwrap(),"0123456789ab-release-lowmem-aaaaaaaaaaaaaaaa-cccccccccccccccc");
        assert!(unique_match(OLD.marker().unwrap(),&[NEW]).is_err());
        assert!(unique_match(NEW.marker().unwrap(),&[OLD]).is_err());
        assert!(unique_match(NEW.marker().unwrap(),&[NEW,NEW]).is_err());
    }
    #[test]
    fn rejects_cross_schema_and_wrong_digest(){
        let mut m=OLD.marker().unwrap();m.package_sha256=Some(P);
        assert!(unique_match(m,&[OLD,NEW]).is_err());
        let mut m=NEW.marker().unwrap();m.package_sha256=None;
        assert!(unique_match(m,&[OLD,NEW]).is_err());
        let mut m=NEW.marker().unwrap();m.package_sha256=Some(P);
        assert!(unique_match(m,&[OLD,NEW]).is_err());
        let mut m=NEW.marker().unwrap();m.schema=4;
        assert!(unique_match(m,&[OLD,NEW]).is_err());
        let invalid=Pin{managed:false,..NEW};assert!(invalid.directory().is_err());
        let invalid=Pin{profile:"../outside",..NEW};assert!(invalid.directory().is_err());
    }
    #[test]
    fn two_same_host_schema3_revisions_get_distinct_names_and_matches(){
        let a=Pin{package_sha256:P,..NEW};
        assert_ne!(a.directory().unwrap(),NEW.directory().unwrap());
        assert_eq!(unique_match(a.marker().unwrap(),&[a,NEW]).unwrap(),0);
        assert_eq!(unique_match(NEW.marker().unwrap(),&[a,NEW]).unwrap(),1);
    }
}
