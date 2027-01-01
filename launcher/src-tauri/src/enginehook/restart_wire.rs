// Local, typed next-start intent. The launcher supplies the scope only after
// verifying its managed runtime/title/config identity. INI bytes are the
// exact revision witness; this is not a live graphics or provider command.
pub const FILE: &str = "reborn-dlss-next-launch-v1.request";
const MAGIC: &str = "REBORN-DLSS-NEXT-LAUNCH-V1";
pub const MAX_INI: usize = 64 * 1024;
pub const MAX_RECORD: usize = MAX_INI + 128;
pub const MODES: [&str; 5] = ["performance", "balanced", "quality", "quality-custom-77", "dlaa"];
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request { pub scope: String, pub mode: String, pub ini: String }
fn scope_ok(s: &str) -> bool { s.len()==64 && s.bytes().all(|b| b.is_ascii_hexdigit()) }
impl Request {
    pub fn encode(&self) -> Option<String> {
        if !scope_ok(&self.scope) || !MODES.contains(&self.mode.as_str()) || self.ini.len()>MAX_INI { return None }
        Some(format!("{MAGIC}\n{}\n{}\n{}",self.scope,self.mode,self.ini))
    }
    pub fn parse(s: &str) -> Option<Self> {
        if s.len()>MAX_RECORD { return None }
        let mut parts=s.splitn(4,'\n');
        if parts.next()?!=MAGIC { return None }
        let r=Self{scope:parts.next()?.into(),mode:parts.next()?.into(),ini:parts.next()?.into()};
        r.encode()?;
        Some(r)
    }
    pub fn valid_for(&self,scope:&str,ini:&str)->bool {self.scope==scope&&self.ini==ini}
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn exact_wire_and_revision() {
        let r=Request{scope:"a".repeat(64), mode:"quality-custom-77".into(),ini:"a = b\r\n  é \n".into()};
        let text=r.encode().unwrap(); assert_eq!(Request::parse(&text),Some(r.clone()));
        assert!(r.valid_for(&r.scope,&r.ini));
        assert!(!r.valid_for(&r.scope,"a = b\n"));
        assert!(!r.valid_for(&"b".repeat(64),&r.ini));
        for bad in ["ultra-quality","77","unknown","fsr4",""] {let mut x=r.clone();x.mode=bad.into();assert!(x.encode().is_none());}
    }
    #[test] fn rejects_bad_and_oversize(){
        assert!(Request::parse("foo").is_none());
        assert!(Request::parse(&"x".repeat(MAX_RECORD+1)).is_none());
        let r=Request{scope:"a".repeat(64),mode:"dlaa".into(),ini:"x".repeat(MAX_INI+1)};
        assert!(r.encode().is_none());
    }
}
