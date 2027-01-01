//! Proposed typed ordinary-product SR/FG capability contract. This deliberately
//! neither imports the old private SR setup nor supplies a trust pin. Actual
//! normal product setup must independently verify a licensed distinct local
//! provider and capability; actual packaged title proof is a release gate.
use super::{valid_review_sha, ApprovedNativeVariant, Options, Resolution, Upscaler, NativeDisplayMode,
    parse_settings, update_settings, desired_settings, stock_fidelityfx_dir, setting_body, ObservedSettings, key, Paths, SelectedNativeRuntime};
use super::product_provider::{PreparedLocalProvider,ProviderFamily,EXTENDED_MANIFEST_SHA,EXTENDED_DYNAMIC_MANIFEST_SHA};
use super::product_probe::ProbeProof;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum ProductUpscaler {
    #[serde(rename = "dlss-sr")]
    DlssSr,
}
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ProductQuality { Performance, Balanced, Quality,
    #[serde(rename="quality-custom-77")] QualityCustom77,
    #[serde(rename="dlaa")] Dlaa,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub enum ProductFrameGeneration {
    #[serde(rename = "off")]
    Off,
    // The real tested mechanism uses SDK default camera units. It is
    // explicitly experimental, not a strict metric or DLSS FG claim.
    #[serde(rename = "fsr3-sdk-default-2x")]
    ExperimentalFsr3SdkDefault2x,
    /// Initially generation-Off with the fully admitted FG proxy/context
    /// reserved, so the user can later enable it in game. Not lowest-memory Off.
    #[serde(rename = "fsr3-sdk-default-2x-ready-off")]
    ExperimentalFsr3ReadyOff,
}
impl ProductFrameGeneration {
    fn needs_owner(self)->bool{self!=Self::Off}
    fn host_mode(self)->&'static str{
        match self{
            Self::Off=>"off",
            Self::ExperimentalFsr3SdkDefault2x=>"sdk-default-diagnostic-2x",
            Self::ExperimentalFsr3ReadyOff=>"sdk-default-diagnostic-2x-ready-off",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NativeProviderTransition { Stock }

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProductGraphicsRequest {
    pub upscaler: ProductUpscaler,
    pub quality: ProductQuality,
    #[serde(default)]
    pub resolution: Resolution,
    pub frame_generation: ProductFrameGeneration,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductGraphicsProfile {
    upscaler: ProductUpscaler,
    quality: ProductQuality,
    resolution: Resolution,
    output_width: u32,
    output_height: u32,
    render_width: u32,
    render_height: u32,
    render_scale_percent: u8,
    frame_generation_modes: Vec<ProductFrameGeneration>,
    #[serde(skip_serializing_if="Option::is_none")]
    evidence_policy:Option<ProductEvidencePolicy>,
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
enum ProductEvidencePolicy { #[serde(rename="family-title-current-probe")] FamilyTitleCurrentProbe, #[serde(rename="experimental-matched-title-current-probe")] ExperimentalMatchedTitleCurrentProbe, #[serde(rename="experimental-mixed-title-current-probe")] ExperimentalMixedTitleCurrentProbe }
impl ProductQuality {
    // Only independently measured 1440p profiles; 59/67 are host tags,
    // not arithmetic integer percentages of output size.
    pub(super) fn dimensions(self) -> (u8, u32, u32) {
        match self {
            Self::Performance => (50, 1280, 720),
            Self::Balanced => (59, 1505, 847),
            Self::Quality => (67, 1706, 960),
            Self::QualityCustom77 => (77,1969,1107),
            Self::Dlaa => (100,2560,1440),
        }
    }
    pub(super) fn dimensions_for(self,resolution:Resolution)->(u8,u32,u32){
        let scale=self.dimensions().0;
        let (ow,oh)=resolution.dimensions();
        let ratio=match self{Self::Performance=>0.5_f32,Self::Balanced=>1.0_f32/1.7_f32,Self::Quality=>1.0_f32/1.5_f32,Self::QualityCustom77=>1.0_f32/1.3_f32,Self::Dlaa=>1.0_f32};
        (scale,(ow as f32*ratio) as u32,(oh as f32*ratio) as u32)
    }
    pub(super) fn family(self)->ProviderFamily{
        match self{Self::QualityCustom77|Self::Dlaa=>ProviderFamily::Extended,_=>ProviderFamily::Base}
    }
    pub(super) fn wire_mode(self)->&'static str{
        match self{Self::Performance=>"performance",Self::Balanced=>"balanced",Self::Quality=>"quality",
            Self::QualityCustom77=>"quality-custom-77",Self::Dlaa=>"dlaa"}
    }
    pub(super) fn actual_mode(self)->(&'static str,u8){
        match self{Self::Performance=>("Performance",0),Self::Balanced=>("Balanced",1),
            Self::Quality=>("Quality",2),Self::QualityCustom77=>("QualityCustom77",2),Self::Dlaa=>("DLAA",5)}
    }
    fn profile(self, modes: Vec<ProductFrameGeneration>) -> ProductGraphicsProfile {
        self.profile_for(Resolution::P1440,modes)
    }
    fn profile_for(self,resolution:Resolution,modes:Vec<ProductFrameGeneration>)->ProductGraphicsProfile{
        let (render_scale_percent, render_width, render_height) = self.dimensions_for(resolution);
        let (output_width,output_height)=resolution.dimensions();
        ProductGraphicsProfile { upscaler: ProductUpscaler::DlssSr, quality: self, resolution,
            output_width, output_height, render_width, render_height,
            render_scale_percent, frame_generation_modes:modes,evidence_policy:None }
    }
}

impl ProductGraphicsRequest {
    /// The exact current host's Temporal key is fsr. This only describes
    /// the syntax; it never admits or selects a provider. Ordinary settings
    /// must not accept external fsr4_dll_dir without exact runtime/local
    /// provider verification and an owned, explicit switching transaction.
    pub(crate) fn temporal_alias(self) -> (&'static str, u8) {
        ("fsr", self.quality.dimensions().0)
    }
}

/// This token intentionally has no Deserialize, public constructor or
/// private receipt conversion. A new product verifier must construct it
/// only after rehashing exact local licensed provider closure, checking
/// actual user-local consent and a live capability probe on this adapter.
/// Until that verifier exists, every production caller supplies None.
pub(super) struct ProductProviderEvidence<'a> {
    prepared: &'a PreparedLocalProvider,
    probes: &'a [ProbeProof],
    adapter_key: &'a str,
}
impl<'a> ProductProviderEvidence<'a> {
    // A proof is constructible only by the strict parser of a trusted
    // current owned probe process. Never deserialize this token from disk.
    pub(super) fn from_current_probes(prepared:&'a PreparedLocalProvider,probes:&'a [ProbeProof])->Result<Self> {
        let Some(first)=probes.first() else { anyhow::bail!("No actual local product capability probe"); };
        let mut seen=std::collections::BTreeSet::new();
        for p in probes {
            ensure!(p.adapter_key()==first.adapter_key()&&p.luid()==first.luid()
                &&seen.insert((p.resolution(),p.quality().dimensions().0)),
                "Product capability probes disagree on the actual adapter or repeat a mode");
        }
        Ok(Self{prepared,probes,adapter_key:first.adapter_key()})
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct ProfileProof {
    quality: ProductQuality,
    resolution: Resolution,
    // Independent actual normal product title proof at this exact output
    // and startup mode. FG-off must show real SR and no FG allocation.
    off_title_receipt_sha: &'static str,
    sdk_default_fg_title_receipt_sha: Option<&'static str>,
    // Separate real verified startup-Off/raw-no-callback -> in-game On ->
    // actual generated receipt -> Off evidence on this exact runtime/profile.
    sdk_default_ready_off_title_receipt_sha:Option<&'static str>,
}
// These receipts are actual packaged title reports, not the startup capability
// probe (that proves a local context, without dispatch or evaluation).
#[derive(Clone, Copy, PartialEq, Eq)]
struct TitleSample {
    quality: ProductQuality,
    resolution: Resolution,
    receipt_sha: &'static str,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct MixedExtentTitleEvidence {
    sr: TitleSample,
    desktop_resolution: Resolution,
    fg: Option<TitleSample>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct DynamicTitleEvidence {
    baseline_sr_off: TitleSample,
    baseline_fg: Option<TitleSample>,
    mixed: MixedExtentTitleEvidence,
    ready_off: Option<TitleSample>,
}
impl TitleSample {
    fn valid_for(self,family:ProviderFamily)->bool{
        self.quality.family()==family&&valid_review_sha(self.receipt_sha)
    }
}
impl DynamicTitleEvidence {
    fn profiles(self,family:ProviderFamily)->Vec<ProductGraphicsProfile>{
        // The exact new host must establish genuine SR in ordinary play,
        // including mismatched title/desktop extents; never extrapolate an
        // existing 1440 receipt to claim another actual title run.
        if !self.baseline_sr_off.valid_for(family)||!self.mixed.sr.valid_for(family)
            ||self.mixed.sr.resolution==self.mixed.desktop_resolution{return Vec::new();}
        let mut modes=vec![ProductFrameGeneration::Off];
        match (self.baseline_fg,self.mixed.fg){
            (Some(base),Some(mixed)) if base.valid_for(family)&&mixed.valid_for(family)
                &&mixed.quality==self.mixed.sr.quality&&mixed.resolution==self.mixed.sr.resolution=>{
                modes.push(ProductFrameGeneration::ExperimentalFsr3SdkDefault2x);
                if let Some(ready)=self.ready_off{
                    if !ready.valid_for(family){return Vec::new();}
                    modes.push(ProductFrameGeneration::ExperimentalFsr3ReadyOff);
                }
            },
            (None,None) if self.ready_off.is_none()=>{},
            // FG requires real baseline and mixed-extent accepted output;
            // Ready-Off needs its own actual transition witness.
            _=>return Vec::new(),
        }
        let family_modes:&[ProductQuality]=match family{
            ProviderFamily::Base=>&[ProductQuality::Performance,ProductQuality::Balanced,ProductQuality::Quality],
            ProviderFamily::Extended=>&[ProductQuality::QualityCustom77,ProductQuality::Dlaa],
        };
        let mut out=Vec::new();
        for &resolution in &[Resolution::P1080,Resolution::P1440,Resolution::P2160]{
            for &quality in family_modes {
                let mut profile=quality.profile_for(resolution,modes.clone());
                profile.evidence_policy=Some(ProductEvidencePolicy::FamilyTitleCurrentProbe);
                out.push(profile);
            }
        }
        out
    }
}
// Experimental release evidence: historic actual family title proof is
// explicitly tied to its original exact host/package/provider. The same
// presentation owner has a genuine matched desktop/title witness;
// this is not a claim that every quality or family was title-tested there.
// This host requires desktop/game output to match for FG; mismatches
// remain real-only under the existing exact guide and scene gates.
#[derive(Clone,Copy,PartialEq,Eq)]
struct HistoricFamilyTitleEvidence {
    source_commit:&'static str,
    source_tree:&'static str,
    host_sha:&'static str,
    package_receipt_sha:&'static str,
    recipe_sha:&'static str,
    wrapper_sha:&'static str,
    actual_sr:TitleSample,
    actual_fg:Option<TitleSample>,
}
#[derive(Clone,Copy,PartialEq,Eq)]
struct SharedPresentationTitleEvidence {
    host_sha:&'static str,
    package_receipt_sha:&'static str,
    provider_recipe_sha:&'static str,
    provider_wrapper_sha:&'static str,
    mixed:MixedExtentTitleEvidence,
}
#[derive(Clone,Copy,PartialEq,Eq)]
struct ExperimentalPresentationTitleEvidence {
    mixed_verified:bool,
    family_baseline:HistoricFamilyTitleEvidence,
    presentation:SharedPresentationTitleEvidence,
    ready_off:Option<TitleSample>,
}
impl ExperimentalPresentationTitleEvidence {
    fn profiles(self,pin:ProductRuntimePin)->Vec<ProductGraphicsProfile>{
        let prior=self.family_baseline;
        let shared=self.presentation;
        let actual_family=shared.mixed.sr.quality.family();
        let prior_git=|s:&str|s.len()==40&&s.bytes().all(|b|b.is_ascii_hexdigit());
        if !prior_git(prior.source_commit)||!prior_git(prior.source_tree)
            ||![prior.host_sha,prior.package_receipt_sha,prior.recipe_sha,prior.wrapper_sha,shared.provider_recipe_sha,shared.provider_wrapper_sha].into_iter().all(valid_review_sha)
            ||prior.recipe_sha!=pin.setup_recipe_sha||prior.wrapper_sha!=pin.wrapper_sha
            ||(!self.mixed_verified&&(prior.host_sha!=pin.host_sha||prior.source_commit!=pin.source_commit||prior.source_tree!=pin.source_tree))
            ||!prior.actual_sr.valid_for(pin.family())||shared.host_sha!=pin.host_sha
            ||shared.package_receipt_sha!=pin.title_evidence_package_receipt_sha
            ||!shared.mixed.sr.valid_for(actual_family)||self.mixed_verified==(shared.mixed.sr.resolution==shared.mixed.desktop_resolution){return Vec::new();}
        if self.mixed_verified&&!approved_product_runtime_pins().any(|old|old.host_sha==prior.host_sha&&old.source_commit==prior.source_commit&&old.source_tree==prior.source_tree&&old.setup_recipe_sha==prior.recipe_sha&&old.wrapper_sha==prior.wrapper_sha&&old.experimental_title.is_some_and(|w|!w.mixed_verified&&w.family_baseline==prior)){return Vec::new();}
        // The shared witness must itself be bound to an exact, independently
        // pinned provider recipe/wrapper on the same host (possibly another
        // family). The public profile table is immutable; no disk receipt can
        // manufacture this link. Historical source is evidence only, never an
        // ordinary activation pin.
        if !approved_product_runtime_pins().any(|p|p.host_sha==shared.host_sha&&p.package_receipt_sha==shared.package_receipt_sha
            &&p.setup_recipe_sha==shared.provider_recipe_sha&&p.wrapper_sha==shared.provider_wrapper_sha&&p.family()==actual_family){return Vec::new();}
        let mut modes=vec![ProductFrameGeneration::Off];
        match (prior.actual_fg,shared.mixed.fg){
            (Some(base),Some(mixed)) if base.valid_for(pin.family())&&mixed.valid_for(actual_family)
                &&mixed.quality==shared.mixed.sr.quality&&mixed.resolution==shared.mixed.sr.resolution=>{
                modes.push(ProductFrameGeneration::ExperimentalFsr3SdkDefault2x);
                if let Some(ready)=self.ready_off{
                    if !ready.valid_for(pin.family()){return Vec::new();}
                    modes.push(ProductFrameGeneration::ExperimentalFsr3ReadyOff);
                }
            },
            (None,_) if self.ready_off.is_none()=>{},
            _=>return Vec::new(),
        }
        let qualities:&[ProductQuality]=match pin.family(){ProviderFamily::Base=>&[ProductQuality::Performance,ProductQuality::Balanced,ProductQuality::Quality],ProviderFamily::Extended=>&[ProductQuality::QualityCustom77,ProductQuality::Dlaa]};
        let mut out=Vec::new();
        for resolution in [Resolution::P1080,Resolution::P1440,Resolution::P2160]{
            for &quality in qualities{
                let mut profile=quality.profile_for(resolution,modes.clone());
                profile.evidence_policy=Some(if self.mixed_verified{ProductEvidencePolicy::ExperimentalMixedTitleCurrentProbe}else{ProductEvidencePolicy::ExperimentalMatchedTitleCurrentProbe});
                out.push(profile);
            }
        }
        out
    }
}
#[derive(Clone, Copy)]
struct ProductRuntimePin {
    source_commit: &'static str,
    source_tree: &'static str,
    host_sha: &'static str,
    package_receipt_sha: &'static str,
    // Explicit actual title evidence provenance. A distinct stock-bound
    // package may use the same runtime evidence only through the exact
    // component/contract equivalence check below, never a fake title run.
    title_evidence_package_receipt_sha: &'static str,
    setup_recipe_sha: &'static str,
    license_sha: &'static str,
    wrapper_sha: &'static str,
    effect_sha: &'static str,
    model_sha: &'static str,
    provider_id: u64,
    probe_sha256: &'static str,
    probe_bytes: u64,
    // Only an independently built extent-aware probe pin may admit non-legacy outputs.
    extent_probe: bool,
    menu_manifest_blake3: &'static str,
    // Exact sole menu files relative to Native data/mods.
    menu_files: &'static [(&'static str,u64,&'static str)],
    profiles: &'static [ProfileProof],
    dynamic_title:Option<DynamicTitleEvidence>,
    experimental_title:Option<ExperimentalPresentationTitleEvidence>,
}
/// No runtime/product setup has been independently admitted. Not even the
/// private schema4 host can populate this production table.
const APPROVED_PRODUCT_RUNTIME_PROFILES: &[ProductRuntimePin] = &[
ProductRuntimePin{
        source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",title_evidence_package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",
        setup_recipe_sha:"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",license_sha:"d4216e39ebef5f9b50a6712ebb37beeb5379862a67733a9999c651f21592aaf0",wrapper_sha:"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7",
        effect_sha:"aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",model_sha:"d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e",provider_id:0x5245424f524e5301,
        probe_sha256:"f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc",probe_bytes:53248,extent_probe:false,dynamic_title:None,experimental_title:None,menu_manifest_blake3:"2bef9c78c9f628cbc94a642c5b807ee5cdf5c725d83b468090faa315754558f5",
        menu_files:&[("VISE/reborn-native-menu-attestation.txt",214,"6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("VISE/vise_core.dll",3357696,"e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("VISE/vise_kelvaroq_hook.dll",40960,"ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("VISE/vise.ini",364,"5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d"),("VISE/licenses/VISE.txt",1065,"7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("VISE/plugins/reborn-settings.asi",177664,"c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("VISE/profiles/1.0.2.1.json",16761,"d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("VISE/profiles/natives.1.0.2.1.json",876489,"3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("VISE/reborn-native-menu.manifest",699,"1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f")],profiles:&[
ProfileProof{resolution:Resolution::P1440,quality:ProductQuality::Performance,off_title_receipt_sha:"2bacb42a6bcd09a4acdde4e493ab0d05a8adbe3d6f04e9e91229282a73edfbc5",sdk_default_fg_title_receipt_sha:Some("f38b1ad45376cb0263a6d0f2b4f88ab848c9e6d88074cd5c30a7010404da983c"),sdk_default_ready_off_title_receipt_sha:None},
ProfileProof{resolution:Resolution::P1440,quality:ProductQuality::Balanced,off_title_receipt_sha:"54a0b591fce25c8016cd72ba28ac7d6c98ab62fbc971c37af5e5232852f03712",sdk_default_fg_title_receipt_sha:None,sdk_default_ready_off_title_receipt_sha:None},
ProfileProof{resolution:Resolution::P1440,quality:ProductQuality::Quality,off_title_receipt_sha:"282347bd8969705d508605216328ca302942fc21aacb77350e46f7b29cb012aa",sdk_default_fg_title_receipt_sha:None,sdk_default_ready_off_title_receipt_sha:None}
],
    },
ProductRuntimePin{
        source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"f4f207978c5d79651d5ec73705dcc80440c63d8368b0fdfef8a0db32970af506",title_evidence_package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",
        setup_recipe_sha:"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",license_sha:"d4216e39ebef5f9b50a6712ebb37beeb5379862a67733a9999c651f21592aaf0",wrapper_sha:"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7",
        effect_sha:"aad4fccccb29084a655f9a4f9f613bd22c8c03fb4a0f8840148cc6543b4ccace",model_sha:"d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e",provider_id:0x5245424f524e5301,
        probe_sha256:"f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc",probe_bytes:53248,extent_probe:false,dynamic_title:None,experimental_title:None,menu_manifest_blake3:"2bef9c78c9f628cbc94a642c5b807ee5cdf5c725d83b468090faa315754558f5",
        menu_files:&[("VISE/reborn-native-menu-attestation.txt",214,"6d0f3d8176c9a80c67538c62f770821ab2f7395f9fd1952d5c697dda70efef32"),("VISE/vise_core.dll",3357696,"e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"),("VISE/vise_kelvaroq_hook.dll",40960,"ea80260a44d5cb7b82b781169c7fab9a5e61142946cbee96ffa5762283b2c1f0"),("VISE/vise.ini",364,"5d91666bc75c946d8ea9def4e36aa1a53ade1aa62b1f8e261678aa5cbf28046d"),("VISE/licenses/VISE.txt",1065,"7d03172fe49e3f60466badac47b3ddf015c3b3c5bca7afbdf55921f21c030c3d"),("VISE/plugins/reborn-settings.asi",177664,"c06a7a1ccb6eb6f4409cb310bf137997d8f5c34ced9570abf461dc568df435b2"),("VISE/profiles/1.0.2.1.json",16761,"d7b1bfdd619ceb71259e300296af5be4997e18f899e1f9cc489703abf906ec17"),("VISE/profiles/natives.1.0.2.1.json",876489,"3b6db1b775748ce3fd73008fefb1fd9264aeb4512bc00c2547292ecc4c1f18df"),("VISE/reborn-native-menu.manifest",699,"1e751e695eade55c9228cab14c3a728780a2751ef0684eed60e6d9fafc36215f")],profiles:&[
ProfileProof{resolution:Resolution::P1440,quality:ProductQuality::Performance,off_title_receipt_sha:"2bacb42a6bcd09a4acdde4e493ab0d05a8adbe3d6f04e9e91229282a73edfbc5",sdk_default_fg_title_receipt_sha:Some("f38b1ad45376cb0263a6d0f2b4f88ab848c9e6d88074cd5c30a7010404da983c"),sdk_default_ready_off_title_receipt_sha:None},
ProfileProof{resolution:Resolution::P1440,quality:ProductQuality::Balanced,off_title_receipt_sha:"54a0b591fce25c8016cd72ba28ac7d6c98ab62fbc971c37af5e5232852f03712",sdk_default_fg_title_receipt_sha:None,sdk_default_ready_off_title_receipt_sha:None},
ProfileProof{resolution:Resolution::P1440,quality:ProductQuality::Quality,off_title_receipt_sha:"282347bd8969705d508605216328ca302942fc21aacb77350e46f7b29cb012aa",sdk_default_fg_title_receipt_sha:None,sdk_default_ready_off_title_receipt_sha:None}
],
    }
];
// Candidate-specific selectable test modes, no prior gameplay receipt
// invented. The pin still binds exact actual package, local provider,
// owned probe binary and sole menu. Public build keeps the table empty.
#[derive(Clone,Copy)]
struct CandidateTestProductPin {
    pin:ProductRuntimePin,
    modes:&'static [(ProductQuality,bool)], // true permits experimental SDK-default 2x test
    resolutions:&'static [Resolution],
    // Explicit only for a newly reviewed host artifact implementing the
    // unique startup token; never infer from the old On capability.
    ready_off_test:bool,
    // Explicit private candidate capability review, never ordinary release
    // authority or evidence of actual generation. Old pins all false.
    auto_setting_test:bool,
    dynamic_base_test:bool,
}
#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
struct CandidateFgReview {
    auto_settings:bool,
    dynamic_base:bool,
}
impl CandidateTestProductPin {
    fn fg_review(self,quality:ProductQuality,effective:ProductFrameGeneration)->CandidateFgReview{
        if !effective.needs_owner()||!self.modes.iter().any(|&(q,allow)|q==quality&&allow){
            return CandidateFgReview::default();
        }
        let auto_settings=self.ready_off_test&&self.auto_setting_test;
        CandidateFgReview{auto_settings,dynamic_base:auto_settings&&self.dynamic_base_test&&quality.family()==ProviderFamily::Base}
    }
}
#[cfg(not(feature="native-v121-hotfix-review"))]
const CANDIDATE_TEST_PRODUCT_PROFILES:&[CandidateTestProductPin]=&[];
// No new production receipt is claimed. Only the copied candidate profile
// may exercise these exact unproven startup combinations for local evidence.
#[cfg(feature="native-v121-hotfix-review")]
const CANDIDATE_TEST_PRODUCT_PROFILES:&[CandidateTestProductPin]=&[
    CandidateTestProductPin{pin:ProductRuntimePin{profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::Performance,true),(ProductQuality::Balanced,true),(ProductQuality::Quality,true)],
        resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{
        setup_recipe_sha:"1e131161b1dabc6f3a02d5d73fe55f86e3c8ea738ebe8235af435bdab3a6fbae",
        wrapper_sha:"6a289e639eb8513ce34560c9060f394730aa0e5925567ce34eb46589173d8920",
        probe_sha256:"0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d",probe_bytes:54272,
        profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],
        resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{
        setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",
        wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",
        probe_sha256:"0101feb8c351a2fca8b7518a849511a3b6709a5afead887351567450bc5d388d",probe_bytes:54272,
        profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],
        resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::Performance,true),(ProductQuality::Balanced,true),(ProductQuality::Quality,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{source_commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",host_sha:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",package_receipt_sha:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",title_evidence_package_receipt_sha:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::Performance,true),(ProductQuality::Balanced,true),(ProductQuality::Quality,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",setup_recipe_sha:"1e131161b1dabc6f3a02d5d73fe55f86e3c8ea738ebe8235af435bdab3a6fbae",wrapper_sha:"6a289e639eb8513ce34560c9060f394730aa0e5925567ce34eb46589173d8920",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:false,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{source_commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",host_sha:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",package_receipt_sha:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",title_evidence_package_receipt_sha:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",setup_recipe_sha:"1e131161b1dabc6f3a02d5d73fe55f86e3c8ea738ebe8235af435bdab3a6fbae",wrapper_sha:"6a289e639eb8513ce34560c9060f394730aa0e5925567ce34eb46589173d8920",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:false,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{source_commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",host_sha:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",package_receipt_sha:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",title_evidence_package_receipt_sha:"1ee8c2844d09bbebdc4f1ed03869b710bcef065e753c6fa09d5be6e7363ad8e0",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",title_evidence_package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
        modes:&[(ProductQuality::Performance,true),(ProductQuality::Balanced,true),(ProductQuality::Quality,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{source_commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",host_sha:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",package_receipt_sha:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",title_evidence_package_receipt_sha:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
        modes:&[(ProductQuality::Performance,true),(ProductQuality::Balanced,true),(ProductQuality::Quality,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",title_evidence_package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",setup_recipe_sha:"1e131161b1dabc6f3a02d5d73fe55f86e3c8ea738ebe8235af435bdab3a6fbae",wrapper_sha:"6a289e639eb8513ce34560c9060f394730aa0e5925567ce34eb46589173d8920",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:false,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{source_commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",host_sha:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",package_receipt_sha:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",title_evidence_package_receipt_sha:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",setup_recipe_sha:"1e131161b1dabc6f3a02d5d73fe55f86e3c8ea738ebe8235af435bdab3a6fbae",wrapper_sha:"6a289e639eb8513ce34560c9060f394730aa0e5925567ce34eb46589173d8920",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:false,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1440],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",title_evidence_package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
    CandidateTestProductPin{pin:ProductRuntimePin{source_commit:"9f9662a8b925b82021b254dbf6f87d47be8ebd38",source_tree:"f5c31dd52cc6de6dee3ece8156bf393829acb766",host_sha:"8b1d410a10a6e4f00e2553c92efc0111bad0d9220abd2965f44d85bd095fc824",package_receipt_sha:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",title_evidence_package_receipt_sha:"ee9423088a890a369504a5a51ff6d593abb355be6d44b70282b7815547303a29",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
        modes:&[(ProductQuality::QualityCustom77,true),(ProductQuality::Dlaa,true)],resolutions:&[Resolution::P1080,Resolution::P1440,Resolution::P2160],
        ready_off_test:false,auto_setting_test:false,dynamic_base_test:false},
];
fn candidate_test_modes(pin:CandidateTestProductPin)->Vec<ProductGraphicsProfile>{
    if !pin.pin.profiles.is_empty()||pin.pin.dynamic_title.is_some()||pin.pin.experimental_title.is_some()||pin.auto_setting_test&&!pin.ready_off_test
        ||pin.dynamic_base_test&&(!pin.auto_setting_test||pin.pin.family()!=ProviderFamily::Base){return Vec::new();}
    let mut result=Vec::new();
    for &resolution in pin.resolutions{
      if resolution!=Resolution::P1440&&!pin.pin.extent_probe{return Vec::new();}
      for &(quality,fg) in pin.modes{
        if quality.family()!=pin.pin.family()||result.iter().any(|p:&ProductGraphicsProfile|p.quality==quality&&p.resolution==resolution){return Vec::new();}
        let mut modes=vec![ProductFrameGeneration::Off];
        if fg{
            modes.push(ProductFrameGeneration::ExperimentalFsr3SdkDefault2x);
            if pin.ready_off_test{modes.push(ProductFrameGeneration::ExperimentalFsr3ReadyOff);}
        }
        result.push(quality.profile_for(resolution,modes));
      }
    }
    result
}
// Reserved for the independently built exact mixed-extent host and real
// reviewed package/title receipts. No candidate, placeholder or inferred pin.
const DYNAMIC_PRODUCT_RUNTIME_PROFILES:&[ProductRuntimePin]=&[
    ProductRuntimePin{package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:false,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",recipe_sha:"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",wrapper_sha:"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7",actual_sr:TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"2bacb42a6bcd09a4acdde4e493ab0d05a8adbe3d6f04e9e91229282a73edfbc5"},actual_fg:Some(TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"f38b1ad45376cb0263a6d0f2b4f88ab848c9e6d88074cd5c30a7010404da983c"})},presentation:SharedPresentationTitleEvidence{host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},desktop_resolution:Resolution::P1080,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
    ProductRuntimePin{package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:false,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",actual_sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},actual_fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})},presentation:SharedPresentationTitleEvidence{host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},desktop_resolution:Resolution::P1080,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
    ProductRuntimePin{package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:false,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",recipe_sha:"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",wrapper_sha:"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7",actual_sr:TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"2bacb42a6bcd09a4acdde4e493ab0d05a8adbe3d6f04e9e91229282a73edfbc5"},actual_fg:Some(TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"f38b1ad45376cb0263a6d0f2b4f88ab848c9e6d88074cd5c30a7010404da983c"})},presentation:SharedPresentationTitleEvidence{host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},desktop_resolution:Resolution::P1080,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
    ProductRuntimePin{package_receipt_sha:"44fbd440744f0c41dd00a598c957f0a29e3c43995dd3e9d3a52ca74459012d30",title_evidence_package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:false,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",actual_sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},actual_fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})},presentation:SharedPresentationTitleEvidence{host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},desktop_resolution:Resolution::P1080,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
    ProductRuntimePin{source_commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",title_evidence_package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:true,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",recipe_sha:"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",wrapper_sha:"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7",actual_sr:TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"2bacb42a6bcd09a4acdde4e493ab0d05a8adbe3d6f04e9e91229282a73edfbc5"},actual_fg:Some(TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"f38b1ad45376cb0263a6d0f2b4f88ab848c9e6d88074cd5c30a7010404da983c"})},presentation:SharedPresentationTitleEvidence{host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"},desktop_resolution:Resolution::P1440,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
    ProductRuntimePin{source_commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",title_evidence_package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:true,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",actual_sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},actual_fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})},presentation:SharedPresentationTitleEvidence{host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"},desktop_resolution:Resolution::P1440,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[0]},
    ProductRuntimePin{source_commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"121fca88bc59914d6b94d2bb040edacfe702c97221e1109b466a2e664be28a7a",title_evidence_package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",probe_sha256:"0a13761b423d3ac68f6bac3d3c6daac90fee1dee65267c2260ead204740185db",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:true,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7",recipe_sha:"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1",wrapper_sha:"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7",actual_sr:TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"2bacb42a6bcd09a4acdde4e493ab0d05a8adbe3d6f04e9e91229282a73edfbc5"},actual_fg:Some(TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"f38b1ad45376cb0263a6d0f2b4f88ab848c9e6d88074cd5c30a7010404da983c"})},presentation:SharedPresentationTitleEvidence{host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"},desktop_resolution:Resolution::P1440,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
    ProductRuntimePin{source_commit:"ebb480437154af57d11ab709cf7ec220810f25f3",source_tree:"714cd22a448583036b651d1c7fd59f74fd04f1fc",host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"121fca88bc59914d6b94d2bb040edacfe702c97221e1109b466a2e664be28a7a",title_evidence_package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",setup_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",probe_sha256:"3dfe0a4c7f2c0a5ce76dd55010881ed81d4e0bc7dc027c4e4ef7d2e77004b71e",probe_bytes:54784,extent_probe:true,profiles:&[],experimental_title:Some(ExperimentalPresentationTitleEvidence{mixed_verified:true,family_baseline:HistoricFamilyTitleEvidence{source_commit:"64b53a15a6392dd96647462e36df0f42a77ac287",source_tree:"4c462e01065ed0254e10acbe42d20b5178ce9e78",host_sha:"64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd",package_receipt_sha:"76a24d2a58cc95f15efea212a5c581fff51742be56d6a5f49a44d097f20d46b2",recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",actual_sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"},actual_fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"38da548fa7a2d1fc82851c35817add7a87f85c64537833d07e3ab0c850458e18"})},presentation:SharedPresentationTitleEvidence{host_sha:"e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8",package_receipt_sha:"0b666ca3552ae068c59a1cf6db4e05cbcaeb287a512fb70b28a0096927e00879",provider_recipe_sha:"de6afbb7cc2f0d123e30c472f97f946a4a067480111bf34fcf12408d5c4e8577",provider_wrapper_sha:"d19541c941797723a2856a983301732a400ba6c94d7450fe1a9c31144fe8de58",mixed:MixedExtentTitleEvidence{sr:TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"},desktop_resolution:Resolution::P1440,fg:Some(TitleSample{quality:ProductQuality::Dlaa,resolution:Resolution::P1080,receipt_sha:"e8e625ba9b74199d9570019cf150a7441c129c081b40bf6bec75680bcc5705e6"})}},ready_off:None}),..APPROVED_PRODUCT_RUNTIME_PROFILES[1]},
];
fn approved_product_runtime_pins()->impl Iterator<Item=ProductRuntimePin>{
    APPROVED_PRODUCT_RUNTIME_PROFILES.iter().copied().chain(DYNAMIC_PRODUCT_RUNTIME_PROFILES.iter().copied())
}
fn selected_product_pin(runtime:ApprovedNativeVariant,local:&PreparedLocalProvider,candidate_test:bool)
    ->Result<Option<(ProductRuntimePin,Vec<ProductGraphicsProfile>)>>{
    let mut matches:Vec<_>=if candidate_test{
        CANDIDATE_TEST_PRODUCT_PROFILES.iter().copied().filter(|c|c.pin.runtime_matches(runtime)&&c.pin.preparation_matches(local))
            .map(|c|(c.pin,candidate_test_modes(c))).collect()
    }else{
        approved_product_runtime_pins().filter(|p|p.runtime_matches(runtime)&&p.preparation_matches(local))
            .map(|p|(p,p.profiles())).collect()
    };
    ensure!(matches.len()<=1,"Ambiguous product runtime/local provider contract");
    Ok(matches.pop())
}
/// Resolve only runtime behavior, never change the logical graphics request
/// that the launcher revision/owned settings transaction re-validates.
fn effective_fg_mode(request:ProductGraphicsRequest,profiles:&[ProductGraphicsProfile],
    verified_pair:bool,display:NativeDisplayMode)->ProductFrameGeneration{
    if request.frame_generation==ProductFrameGeneration::Off&&verified_pair&&display==NativeDisplayMode::Borderless
        &&profiles.iter().any(|p|p.quality==request.quality&&p.resolution==request.resolution
            &&p.frame_generation_modes.contains(&ProductFrameGeneration::ExperimentalFsr3ReadyOff)){
        ProductFrameGeneration::ExperimentalFsr3ReadyOff
    }else{request.frame_generation}
}
fn offered_fg(profiles:&[ProductGraphicsProfile],quality:ProductQuality,resolution:Resolution,fg:ProductFrameGeneration)->bool{
    profiles.iter().any(|p|p.quality==quality&&p.resolution==resolution&&p.frame_generation_modes.contains(&fg))
}
/// Invoke only AFTER actual owned capability probe and exact prepared local
/// provider validation in candidate admit(). No user/env-controlled feature
/// selector and no granting candidate capability to an ordinary product path.
fn candidate_fg_review(runtime:ApprovedNativeVariant,local:&PreparedLocalProvider,request:ProductGraphicsRequest,
    effective:ProductFrameGeneration)->Result<CandidateFgReview>{
    let mut pins=CANDIDATE_TEST_PRODUCT_PROFILES.iter().copied()
        .filter(|p|p.pin.runtime_matches(runtime)&&p.pin.preparation_matches(local));
    let pin=pins.next().context("Exact candidate FG feature pin absent")?;
    ensure!(pins.next().is_none(),"Ambiguous candidate FG feature pin");
    ensure!(offered_fg(&candidate_test_modes(pin),request.quality,request.resolution,effective),"Exact candidate FG feature mode refused");
    Ok(pin.fg_review(request.quality,effective))
}

// These are three exact, non-loadable diagnostics observed from the own
// sealed menu/loader. Never admit them to the host's executable inventory.
// Status only verifies; an owned ordinary Play archives them before spawn.
const OWN_MENU_DIAGNOSTICS:[(&str,&str,u64);3]=[
    (".enginehook/report.json","enginehook-report.json",64*1024),
    ("VISE/vise.log","vise.log",4*1024*1024),
    ("VISE/vise-kelvaroq.log","vise-kelvaroq.log",4*1024*1024),
];
fn known_diagnostic(name:&str)->Option<(&'static str,u64)>{
    OWN_MENU_DIAGNOSTICS.into_iter().find(|(path,_,_)|*path==name).map(|(_,dest,max)|(dest,max))
}
fn validate_own_diagnostic(name:&str,bytes:&[u8])->Result<()> {
    ensure!(known_diagnostic(name).is_some(),"Not an exact own-menu diagnostic slot");
    let text=std::str::from_utf8(bytes)?;
    ensure!(!text.contains('\0'),"Own-menu diagnostic contains non-text bytes");
    if name==".enginehook/report.json"{
        let report:serde_json::Value=serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        let zero=serde_json::json!({"data":0,"stream":0,"files":0,"archive_patches":0});
        let empty=serde_json::json!([]);
        let mods=report["mods"].as_array().ok_or_else(||anyhow::anyhow!("Own-menu report mod inventory missing"))?;
        ensure!(report["schema"]=="openrage-loader-report/1"&&report["loader"]=="enginehook"
            &&report["loader_version"]=="3.2.0"&&report["target"]["title"]=="gta6"
            &&report["target"]["platform"]=="xbox-series"
            &&report["target"]["build"].as_str().is_some_and(|v|!v.is_empty())
            &&report["used_load_order_file"]==false&&report["totals"]==zero
            &&report["hooks"]==empty&&report["conflicts"]==empty&&report["diagnostics"]==empty
            &&mods.len()==1,
            "Own-menu loader report is not the exact sole code-only VISE result");
        let m=&mods[0];
        ensure!(m["id"]=="vise"&&m["name"]=="VISE"&&m["version"]==""
            &&m["folder"]=="VISE"&&m["status"]=="code_only"
            &&m["manifest_origin"]=="implicit_folder"&&m["counts"]==zero
            &&m["notes"].as_array().is_some_and(|rows|rows.len()==1&&rows[0].as_str().is_some_and(|note|
                note.contains("plugins/reborn-settings.asi")&&note.contains("EngineHook does not load code from mods"))),
            "Own-menu loader report contains an unexpected program or mod");
    }else{
        let text=text.trim_start_matches('\u{feff}').trim();
        let markers:&[&str]=if name=="VISE/vise-kelvaroq.log"{
            &["title mapped:","vise_core bootstrap started"]
        }else{&["[INFO]","[WARN]","[ERROR]","[DEBUG]","[TRACE]"]};
        // A killed startup can leave an empty file or an incomplete initial
        // logger marker; archive either without treating it as successful.
        ensure!(text.is_empty()||markers.iter().any(|m|text.contains(m)||m.starts_with(text)),
            "Unrecognized own-menu diagnostic log format");
    }
    Ok(())
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct DiagnosticIdentity { volume:u32,index:u64 }
#[cfg(windows)]
fn diagnostic_identity(file:&std::fs::File)->Result<DiagnosticIdentity>{
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct Info {attrs:u32,creation:[u32;2],access:[u32;2],write:[u32;2],
        volume:u32,size_high:u32,size_low:u32,links:u32,index_high:u32,index_low:u32}
    #[link(name="kernel32")]
    unsafe extern "system" {fn GetFileInformationByHandle(handle:*mut std::ffi::c_void,info:*mut Info)->i32;}
    let mut info=std::mem::MaybeUninit::<Info>::zeroed();
    ensure!(unsafe{GetFileInformationByHandle(file.as_raw_handle(),info.as_mut_ptr())}!=0,
        "Cannot verify own-menu diagnostic file identity");
    let i=unsafe{info.assume_init()};
    ensure!(i.links==1&&i.attrs&0x400==0,"Own-menu diagnostic is linked or redirected");
    Ok(DiagnosticIdentity{volume:i.volume,index:((i.index_high as u64)<<32)|i.index_low as u64})
}
#[cfg(not(windows))]
fn diagnostic_identity(_:&std::fs::File)->Result<DiagnosticIdentity>{
    anyhow::bail!("Own-menu diagnostic archiving requires Windows")
}
struct HeldDiagnostic {
    relative:String,
    archived_name:&'static str,
    identity:DiagnosticIdentity,
    sha256:String,
    bytes:u64,
    // Retain read+delete sharing, no writable sharing, until rename verified.
    _lock:std::fs::File,
}
fn open_diagnostic(path:&std::path::Path,relative:&str)->Result<HeldDiagnostic>{
    use std::io::Read;
    use sha2::{Digest,Sha256};
    let (archived_name,max)=known_diagnostic(relative).ok_or_else(||anyhow::anyhow!("Unexpected Native mods/menu file"))?;
    super::no_reparse(path)?;
    let mut opts=std::fs::OpenOptions::new();opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0x1|0x4); // FILE_SHARE_READ | FILE_SHARE_DELETE; never share write
    }
    let mut file=opts.open(path)?;
    let m=file.metadata()?;
    ensure!(m.is_file()&&m.len()<=max,"Own-menu diagnostic type or size exceeded");
    let identity=diagnostic_identity(&file)?;
    let mut body=Vec::new();(&mut file).take(max+1).read_to_end(&mut body)?;
    ensure!(body.len() as u64==m.len()&&body.len() as u64<=max
        &&diagnostic_identity(&file)?==identity,"Own-menu diagnostic changed while read");
    validate_own_diagnostic(relative,&body)?;
    Ok(HeldDiagnostic{relative:relative.into(),archived_name,identity,
        sha256:format!("{:x}",Sha256::digest(&body)),bytes:body.len() as u64,_lock:file})
}

/// Sole own menu closure independent of any DLSS/FG provider. Its exact
/// managed runtime and all files remain compiled reviewed candidate/production pins.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct OwnMenuBinding{
    manifest_blake3:&'static str,
    files:&'static [(&'static str,u64,&'static str)],
}
// Every prior menu must belong to the same caller-authorized actual
// variant table. Identical Base/Extended pins may share one binding; a
// disagreement for one package identity is a trust conflict.
fn scoped_menu_bindings(candidate_test:bool)->Result<Vec<(ApprovedNativeVariant,OwnMenuBinding)>>{
    let mut pins:Vec<_>=approved_product_runtime_pins().collect();
    let mut variants=super::APPROVED_NATIVE_VARIANTS.to_vec();
    if candidate_test{
        // Independent candidate data may be copied from a previously
        // approved public profile; recognize its exact old menu for
        // preservation only. Ordinary scope never inherits test pins.
        pins.extend(CANDIDATE_TEST_PRODUCT_PROFILES.iter().map(|c|c.pin));
        for &v in super::CANDIDATE_TEST_NATIVE_VARIANTS{if !variants.iter().any(|p|ApprovedNativeVariant{managed_latest:v.managed_latest,..*p}==v){variants.push(v);}}
    }
    let mut known=Vec::new();
    for variant in variants{
        let mut matches=pins.iter().copied().filter(|pin|pin.runtime_matches(variant)).map(|pin|pin.own_menu());
        let Some(menu)=matches.next()else{continue};
        ensure!(matches.all(|other|other==menu),"Different own-menu pins for the same exact Native package");
        known.push((variant,menu));
    }
    Ok(known)
}
fn stage_files(menu:OwnMenuBinding)->Vec<super::owned_menu_stage::FilePin<'static>>{
    menu.files.iter().map(|&(path,bytes,sha256)|super::owned_menu_stage::FilePin{path,bytes,sha256}).collect()
}
fn stage_pin<'a>(variant:ApprovedNativeVariant,menu:OwnMenuBinding,
    files:&'a [super::owned_menu_stage::FilePin<'a>])->super::owned_menu_stage::MenuPin<'a>{
    super::owned_menu_stage::MenuPin{package_sha256:variant.package_receipt_sha256,manifest_blake3:menu.manifest_blake3,files}
}
impl OwnMenuBinding {
    fn package_has_exact_menu(self,variant:ApprovedNativeVariant)->bool{
        variant.managed.is_some()&&self.files.iter().all(|&(file,_,digest)|{
            let path=format!("own-menu/{file}");
            variant.vendor_files.iter().any(|&(p,sha)|p==path.as_str()&&sha==digest)
        })
    }
    fn uses_packaged_stage(self,variant:ApprovedNativeVariant)->Result<bool>{
        let packaged=self.package_has_exact_menu(variant);
        // New revision trust never falls back to a manually copied overlay.
        // Legacy2 local test overlays may intentionally differ from the old
        // immutable package and keep the previous exact profile-only gate.
        ensure!(variant.activation_scheme!=super::variant_revision::Scheme::Package3||packaged,
            "Package-qualified own menu differs from authenticated package vendor closure");
        Ok(packaged)
    }
    pub(super) fn verify_for_runtime(self,p:&Paths,selected:&super::SelectedNativeRuntime,candidate_test:bool)->Result<()>{
        let variant=selected.variant.context("Verified managed runtime required for own menu")?;
        if !self.uses_packaged_stage(variant)?{return self.verify(p)}
        let files=stage_files(self);let target=stage_pin(variant,self,&files);
        super::owned_menu_stage::verify_package_menu(&selected.path.join("own-menu"),target)?;
        let known=scoped_menu_bindings(candidate_test)?;
        // Existing known exact menu with recognized generated diagnostics is
        // safe to archive only under owned Play. Status/read-only probes
        // validate it but never mutate it. Missing/empty profile or pending
        // transaction is independently admitted by the strict stage helper.
        if self.verify_inventory(p,true).is_ok()||known.iter().any(|(_,m)|m.verify_inventory(p,true).is_ok()){
            return Ok(())
        }
        let rows=known.iter().map(|(_,m)|stage_files(*m)).collect::<Vec<_>>();
        let pins=known.iter().zip(rows.iter()).map(|((v,m),f)|stage_pin(*v,*m,f)).collect::<Vec<_>>();
        super::owned_menu_stage::preview_profile(&p.data,target,&pins)?;
        Ok(())
    }
    pub(super) fn deploy_for_runtime(self,p:&Paths,selected:&super::SelectedNativeRuntime,candidate_test:bool)->Result<()>{
        let variant=selected.variant.context("Verified managed runtime required for own menu")?;
        if !self.uses_packaged_stage(variant)?{return self.archive_diagnostics(p)}
        self.verify_for_runtime(p,selected,candidate_test)?;
        let known=scoped_menu_bindings(candidate_test)?;
        // Archive only already-authenticated current/previous menu diagnostics
        // by the existing narrow format/identity policy. Never clear unknown
        // files to make deployment work.
        if self.verify_inventory(p,true).is_ok(){self.archive_diagnostics(p)?;}
        else if let Some((_,prior))=known.iter().find(|(_,m)|m.verify_inventory(p,true).is_ok()){
            prior.archive_diagnostics(p)?;
        }
        let files=stage_files(self);let target=stage_pin(variant,self,&files);
        let rows=known.iter().map(|(_,m)|stage_files(*m)).collect::<Vec<_>>();
        let pins=known.iter().zip(rows.iter()).map(|((v,m),f)|stage_pin(*v,*m,f)).collect::<Vec<_>>();
        super::owned_menu_stage::deploy(&p.data,&selected.path.join("own-menu"),target,&pins)?;
        self.verify_inventory(p,false).map(|_|())
    }
    pub(super) fn environment(self,command:&mut std::process::Command){
        command.env("REBORN_NATIVE_MENU_EXPERIMENT","1")
            .env("REBORN_NATIVE_MENU_MANIFEST_BLAKE3",self.manifest_blake3)
            .env("REBORN_NATIVE_OWN_MENU_RELEASE_ONLY","1");
        // Keep actual provider/menu/FG and warning/error evidence; suppress only
        // the diagnostics-enabled per-event readback INFO flood by default.
        // Explicit user diagnostic filters retain their own existing precedence.
        if std::env::var_os("RUST_LOG").is_none() && std::env::var_os("ENGINEHOOK_LOG").is_none(){
            command.env("RUST_LOG","info,enginehook_d3d12::texture::readback::trace=warn");
        }
    }
    pub(super) fn verify(self,p:&Paths)->Result<()> {
        self.verify_inventory(p,true).map(|_|())
    }
    fn verify_inventory(self,p:&Paths,allow_diagnostics:bool)->Result<Vec<HeldDiagnostic>> {
        ensure!(valid_review_sha(self.manifest_blake3)&&!self.files.is_empty(),"Missing reviewed own-menu package pins");
        let mods=p.data.join("mods");
        let mut expected=std::collections::BTreeSet::new();
        for (file,bytes,sha) in self.files {
            ensure!(file.starts_with("VISE/")&&expected.insert(file.to_string()),"Unsafe or duplicate menu pin");
            if file.to_ascii_lowercase().ends_with(".asi"){
                ensure!(*file=="VISE/plugins/reborn-settings.asi","Unexpected menu ASI pin");
            }
            super::product_provider::verify_file(&mods,file,*bytes,sha)?;
        }
        ensure!(expected.contains("VISE/reborn-native-menu.manifest")&&expected.contains("VISE/plugins/reborn-settings.asi"),
            "Missing sole own-menu manifest/plugin pin");
        let mut actual=std::collections::BTreeSet::new();
        super::product_provider::tree_files(&mods,&mods,&mut actual)?;
        let missing=expected.difference(&actual).cloned().collect::<Vec<_>>();
        ensure!(missing.is_empty(),"Native menu inventory missing or differently cased: {}",missing.iter().take(12).map(String::as_str).collect::<Vec<_>>().join(", "));
        let extra=actual.difference(&expected).cloned().collect::<Vec<_>>();
        let mut diagnostics=Vec::new();
        for name in extra {
            ensure!(allow_diagnostics&&known_diagnostic(&name).is_some(),
                "Unexpected Native mods/menu file; preserve it and refuse product Play: {name}");
            diagnostics.push(open_diagnostic(&mods.join(&name),&name)?);
        }
        Ok(diagnostics)
    }
    /// Only called by ordinary owned Play after the installation lease and
    /// all owner/runtime/settings preflight checks. Preserve prior diagnostics
    /// by same-volume rename into a fresh durable archive outside mods.
    pub(super) fn archive_diagnostics(self,p:&Paths)->Result<()> {
        use std::io::Write;
        let diagnostics=self.verify_inventory(p,true)?;
        if diagnostics.is_empty(){return self.verify_inventory(p,false).map(|_|());}
        let logs=p.data.join("logs");super::no_reparse(&logs)?;
        std::fs::create_dir_all(&logs)?;super::no_reparse(&logs)?;
        let root=logs.join("reborn-menu-diagnostics");super::no_reparse(&root)?;
        std::fs::create_dir_all(&root)?;super::no_reparse(&root)?;
        // Persist the directory immediately; never auto-delete already
        // archived diagnostics on a partial move or launch failure.
        let archive=tempfile::Builder::new().prefix("session-").tempdir_in(&root)?.into_path();
        super::no_reparse(&archive)?;
        // Persist the intent before the first rename. A crash/partial move
        // leaves all initial identity records and any moved bytes intact.
        let intent_rows=diagnostics.iter().map(|previous|serde_json::json!({
            "sourceRelative":&previous.relative,"archivedName":previous.archived_name,
            "bytes":previous.bytes,"sha256":&previous.sha256,"volume":previous.identity.volume,
            "fileId":format!("{:016x}",previous.identity.index)
        })).collect::<Vec<_>>();
        let intent=archive.join("archive-intent.json");super::no_reparse(&intent)?;
        let mut intent_file=std::fs::OpenOptions::new().write(true).create_new(true).open(&intent)?;
        intent_file.write_all(&serde_json::to_vec_pretty(&serde_json::json!({"schemaVersion":1,"plannedDiagnostics":intent_rows}))?)?;
        intent_file.sync_all()?;
        drop(intent_file);
        let mods=p.data.join("mods");let mut rows=Vec::new();
        for previous in diagnostics {
            let src=mods.join(&previous.relative);let dest=archive.join(previous.archived_name);
            super::no_reparse(&src)?;super::no_reparse(&dest)?;
            ensure!(!dest.try_exists()?,"Own-menu diagnostic archive destination exists");
            let again=open_diagnostic(&src,&previous.relative)?;
            ensure!(again.identity==previous.identity&&again.sha256==previous.sha256&&again.bytes==previous.bytes,
                "Own-menu diagnostic changed before archive");
            // The installation lease excludes our own running title; the
            // open handles also refuse any concurrent write sharing.
            std::fs::rename(&src,&dest)?;
            let archived=open_diagnostic(&dest,&previous.relative)?;
            ensure!(archived.identity==previous.identity&&archived.sha256==previous.sha256&&archived.bytes==previous.bytes,
                "Archived diagnostic identity differs; preserved outside mods, launch refused");
            rows.push(serde_json::json!({"sourceRelative":previous.relative,"archivedName":previous.archived_name,
                "bytes":previous.bytes,"sha256":previous.sha256,"volume":previous.identity.volume,
                "fileId":format!("{:016x}",previous.identity.index)}));
        }
        let receipt=archive.join("archive-receipt.json");super::no_reparse(&receipt)?;
        let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(&receipt)?;
        f.write_all(&serde_json::to_vec_pretty(&serde_json::json!({"schemaVersion":1,"preservedDiagnostics":rows}))?)?;
        f.sync_all()?;
        self.verify_inventory(p,false).map(|_|())
    }
}

pub(super) fn verified_own_menu(p:&Paths,selected:&super::SelectedNativeRuntime,candidate_test:bool)
    ->Result<Option<OwnMenuBinding>>{
    let Some(runtime)=selected.variant else{return Ok(None);};
    let known=scoped_menu_bindings(candidate_test)?;
    let Some((_,menu))=known.into_iter().find(|(v,_)|*v==runtime)else{return Ok(None);};
    menu.verify_for_runtime(p,selected,candidate_test)?;
    Ok(Some(menu))
}

// Both packages are independently stock/receipt-qualified. Only the
// immutable runtime components and exact reviewed conversion contract
// permit sharing actual title evidence from the legacy prepared stock.
fn same_r4_runtime_after_verified_stock(current:ApprovedNativeVariant,tested:ApprovedNativeVariant)->bool{
    let (Some(c),Some(t))=(current.managed,tested.managed)else{return false;};
    current.activation_scheme==super::variant_revision::Scheme::Package3
        &&tested.activation_scheme==super::variant_revision::Scheme::Package3
        &&current.commit==tested.commit&&current.source_tree==tested.source_tree
        &&current.sha256==tested.sha256&&current.native_profile==tested.native_profile
        &&current.build_marker==tested.build_marker&&current.vendor_manifest_sha256==tested.vendor_manifest_sha256
        &&current.vendor_files==tested.vendor_files
        &&current.package_receipt_sha256!=tested.package_receipt_sha256
        // E5D2 legacy/fresh ZIPs use the same exact reviewed build receipt;
        // stock, package, archive and all component identity checks still apply.
        &&(current.build_receipt_sha256!=tested.build_receipt_sha256
            ||(current.sha256=="e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8"
                &&current.build_receipt_sha256=="41546729028dc8dd204951c6e929e3d623accde5025a45f852e7655da802b06d"
                &&tested.build_receipt_sha256==current.build_receipt_sha256))
        &&c.stock_sha256==super::BASE_HOST_SHA&&t.stock_sha256==super::LEGACY_BASE_HOST_SHA
        &&c.archive_sha256!=t.archive_sha256&&c.tag==t.tag
        &&c.delivery==super::native_update::PackageDelivery::LocalStockVendorsV1&&t.delivery==c.delivery
        &&c.conversion_contract==super::native_update::CONVERSION_CONTRACT&&t.conversion_contract==c.conversion_contract
        &&c.piece_rules_line==t.piece_rules_line
        &&c.reuse_verify_only_v1&&t.reuse_verify_only_v1
        &&!c.prewarm_reuse_existing_v1&&!t.prewarm_reuse_existing_v1
        &&c.prewarm_full_known_v1.is_none()&&t.prewarm_full_known_v1.is_none()
}

impl ProductRuntimePin {
    fn family(self)->ProviderFamily{
        if self.setup_recipe_sha.eq_ignore_ascii_case(EXTENDED_MANIFEST_SHA)||self.setup_recipe_sha.eq_ignore_ascii_case(EXTENDED_DYNAMIC_MANIFEST_SHA){ProviderFamily::Extended}else{ProviderFamily::Base}
    }
    fn probe_file(self)->&'static str{
        match self.family(){ProviderFamily::Base=>"native-product-capability.exe",ProviderFamily::Extended=>"native-product-capability-extended.exe"}
    }
    fn runtime_matches(self, runtime: ApprovedNativeVariant) -> bool {
        runtime.managed.is_some()
            && runtime.commit == self.source_commit
            && runtime.source_tree == self.source_tree
            && runtime.sha256 == self.host_sha
            && runtime.package_receipt_sha256 == self.package_receipt_sha
            && valid_review_sha(self.probe_sha256)
            && runtime.vendor_files.iter().any(|(name,sha)|*name==self.probe_file()&&*sha==self.probe_sha256)
    }
    fn preparation_matches(self,p:&PreparedLocalProvider)->bool{
        self.provider_id==0x5245424f524e5301&&p.family==self.family()
            &&super::product_provider::prebuilt::supported_delivery(p)
            &&p.recipe_sha256.eq_ignore_ascii_case(self.setup_recipe_sha)
            &&p.license_sha256.eq_ignore_ascii_case(self.license_sha)
            &&p.wrapper_sha256.eq_ignore_ascii_case(self.wrapper_sha)
            &&p.effect_sha256.eq_ignore_ascii_case(self.effect_sha)
            &&p.model_sha256.eq_ignore_ascii_case(self.model_sha)
    }
    fn verify_probe_and_menu(self,p:&Paths,runtime:&std::path::Path,variant:ApprovedNativeVariant,candidate_test:bool)->Result<()>{
        ensure!(self.runtime_matches(variant),"Own-menu probe package identity changed");
        super::product_provider::verify_file(runtime,self.probe_file(),self.probe_bytes,self.probe_sha256)?;
        let selected=super::SelectedNativeRuntime{path:runtime.to_owned(),variant:Some(variant)};
        self.own_menu().verify_for_runtime(p,&selected,candidate_test)
    }
    fn own_menu(self)->OwnMenuBinding{
        OwnMenuBinding{manifest_blake3:self.menu_manifest_blake3,files:self.menu_files}
    }
    fn local_matches(self, provider: &ProductProviderEvidence<'_>, adapter: &str) -> bool {
        let p=provider.prepared;
        // Unique actual provider is verified by every owned probe. A
        // syntactic local preparation receipt alone is never a GPU proof.
        self.provider_id == 0x5245424f524e5301
            && p.family==self.family()
            && !adapter.is_empty() && provider.adapter_key == adapter
            && super::product_provider::prebuilt::supported_delivery(p)
            && p.recipe_sha256.eq_ignore_ascii_case(self.setup_recipe_sha)
            && p.license_sha256.eq_ignore_ascii_case(self.license_sha)
            && p.wrapper_sha256.eq_ignore_ascii_case(self.wrapper_sha)
            && p.effect_sha256.eq_ignore_ascii_case(self.effect_sha)
            && p.model_sha256.eq_ignore_ascii_case(self.model_sha)
            && [self.host_sha,self.package_receipt_sha,self.setup_recipe_sha,self.license_sha,
                self.wrapper_sha,self.effect_sha,self.model_sha,&p.consent_sha256]
                .iter().all(|sha|valid_review_sha(sha))
            && provider.probes.iter().all(|proof| valid_review_sha(proof.receipt_sha()))
    }
    fn title_evidence_valid(self)->bool{
        if !valid_review_sha(self.title_evidence_package_receipt_sha){return false;}
        if self.title_evidence_package_receipt_sha==self.package_receipt_sha{return true;}
        // Legacy is the explicitly reviewed C478/C0 pair. A new dynamic
        // pair can share evidence only if both exact family pins and both
        // approved stock-bound packages match component-for-component.
        // No receipt chains or inherited title claim for fresh conversion.
        if self.dynamic_title.is_none()&&self.experimental_title.is_none()&&(
            self.package_receipt_sha!="f4f207978c5d79651d5ec73705dcc80440c63d8368b0fdfef8a0db32970af506"
            ||self.title_evidence_package_receipt_sha!="15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7"){return false;}
        let mut source=approved_product_runtime_pins()
            .filter(|p|p.package_receipt_sha==self.title_evidence_package_receipt_sha&&p.setup_recipe_sha==self.setup_recipe_sha);
        let Some(tested)=source.next()else{return false;};
        if source.next().is_some()||tested.title_evidence_package_receipt_sha!=tested.package_receipt_sha{return false;}
        if self.source_commit!=tested.source_commit||self.source_tree!=tested.source_tree||self.host_sha!=tested.host_sha
            ||self.setup_recipe_sha!=tested.setup_recipe_sha||self.license_sha!=tested.license_sha
            ||self.wrapper_sha!=tested.wrapper_sha||self.effect_sha!=tested.effect_sha||self.model_sha!=tested.model_sha
            ||self.provider_id!=tested.provider_id||self.probe_sha256!=tested.probe_sha256||self.probe_bytes!=tested.probe_bytes||self.extent_probe!=tested.extent_probe
            ||self.own_menu()!=tested.own_menu()||self.profiles!=tested.profiles||self.dynamic_title!=tested.dynamic_title||self.experimental_title!=tested.experimental_title{return false;}
        let mut fresh=super::APPROVED_NATIVE_VARIANTS.iter().copied().filter(|v|self.runtime_matches(*v));
        let mut legacy=super::APPROVED_NATIVE_VARIANTS.iter().copied().filter(|v|tested.runtime_matches(*v));
        let (Some(a),Some(b))=(fresh.next(),legacy.next())else{return false;};
        fresh.next().is_none()&&legacy.next().is_none()&&same_r4_runtime_after_verified_stock(a,b)
    }
    fn profiles(self) -> Vec<ProductGraphicsProfile> {
        if !self.title_evidence_valid(){return Vec::new();}
        if let Some(review)=self.experimental_title{
            if !self.extent_probe||!self.profiles.is_empty()||self.dynamic_title.is_some(){return Vec::new();}
            return review.profiles(self);
        }
        if let Some(review)=self.dynamic_title{
            if !self.extent_probe||!self.profiles.is_empty(){return Vec::new();}
            return review.profiles(self.family());
        }
        let mut out = Vec::new();
        for proof in self.profiles {
            if proof.quality.family()!=self.family()||(!self.extent_probe&&proof.resolution!=Resolution::P1440)||!valid_review_sha(proof.off_title_receipt_sha)
                || out.iter().any(|p: &ProductGraphicsProfile| p.quality == proof.quality&&p.resolution==proof.resolution) {
                // A malformed duplicate or missing genuine base route
                // means no profiles, not an inferred availability.
                return Vec::new();
            }
            let mut modes = vec![ProductFrameGeneration::Off];
            if let Some(digest) = proof.sdk_default_fg_title_receipt_sha {
                if !valid_review_sha(digest) { return Vec::new(); }
                modes.push(ProductFrameGeneration::ExperimentalFsr3SdkDefault2x);
                if let Some(ready)=proof.sdk_default_ready_off_title_receipt_sha{
                    if !valid_review_sha(ready){return Vec::new();}
                    modes.push(ProductFrameGeneration::ExperimentalFsr3ReadyOff);
                }
            }else if proof.sdk_default_ready_off_title_receipt_sha.is_some(){return Vec::new();}
            out.push(proof.quality.profile_for(proof.resolution,modes));
        }
        out
    }
}

pub(super) fn reviewed_product_profiles(runtime: Option<ApprovedNativeVariant>,
    local: Option<(&ProductProviderEvidence<'_>, &str)>) -> Vec<ProductGraphicsProfile> {
    let (Some(runtime), Some((local, adapter))) = (runtime, local) else { return Vec::new(); };
    let mut matching = approved_product_runtime_pins()
        .filter(|pin| pin.runtime_matches(runtime) && pin.local_matches(local, adapter));
    let Some(pin)=matching.next() else { return Vec::new(); };
    if matching.next().is_some() { return Vec::new(); }
    // Each advertised product quality must have its own actual local
    // capability context, in addition to the reviewed packaged title proof.
    filter_current_probe_modes(pin.profiles(),local.probes)
}

fn filter_current_probe_modes(profiles:Vec<ProductGraphicsProfile>,probes:&[ProbeProof])->Vec<ProductGraphicsProfile>{
    profiles.into_iter().filter(|profile|
        probes.iter().any(|p|p.quality()==profile.quality&&p.resolution()==profile.resolution)).collect()
}
pub(super) fn candidate_profiles(p:&Paths,runtime_path:&std::path::Path,runtime:ApprovedNativeVariant,
    local:&PreparedLocalProvider,candidate_test:bool)->Result<Vec<ProductGraphicsProfile>>{
    let Some((pin,modes))=selected_product_pin(runtime,local,candidate_test)? else{return Ok(Vec::new());};
    pin.verify_probe_and_menu(p,runtime_path,runtime,candidate_test)?;
    Ok(modes)
}

/// Existing verified local family/manifest/actual mode candidate lists only.
pub(super) fn restart_quality_modes(p:&Paths,selected:&super::SelectedNativeRuntime,candidate_test:bool,resolution:Resolution)->Vec<&'static str>{
    let Some(v)=selected.variant else{return Vec::new();};
    let mut modes=Vec::new();
    for family in [ProviderFamily::Base,ProviderFamily::Extended]{
        let Ok(Some(local))=super::product_provider::verify_installed_for(p,family)else{continue;};
        let Ok(profiles)=candidate_profiles(p,&selected.path,v,&local,candidate_test)else{continue;};
        for profile in profiles{
            if profile.resolution==resolution&&profile.frame_generation_modes.contains(&ProductFrameGeneration::Off){
                let key=profile.quality.wire_mode();if !modes.contains(&key){modes.push(key);}
            }
        }
    }
    modes
}

/// Preflight candidate, not a current GPU approval.
pub(super) struct ProductCandidate {
    pin:ProductRuntimePin, runtime:ApprovedNativeVariant, local:PreparedLocalProvider, request:ProductGraphicsRequest,
    effective_fg:ProductFrameGeneration,candidate_test:bool,
}
fn capability_receipt_note_fields(pin:ProductRuntimePin,quality:ProductQuality,resolution:Resolution,
    requested:ProductFrameGeneration,effective:ProductFrameGeneration,candidate_test:bool,
    adapter_key:&str,adapter_luid:&str,receipt_sha:&str)->String{
    use sha2::{Digest,Sha256};
    // Log only a domain-separated fingerprint, never raw PCI/LUID or paths.
    // All receipt inputs are taken once from an already admitted ProbeProof.
    let mut adapter=Sha256::new();
    adapter.update(b"reborn-native-product-probe-adapter-v1\0");
    adapter.update(adapter_key.as_bytes());
    adapter.update(b"\0");
    adapter.update(adapter_luid.as_bytes());
    let (_,w,h)=quality.dimensions_for(resolution);
    let (ow,oh)=resolution.dimensions();
    let (mode,mode_enum)=quality.actual_mode();
    format!("REBORN_NATIVE_PRODUCT_CAPABILITY_V1 candidate_test={} mode={} enum={} render={}x{} output={ow}x{oh} requested_fg={} effective_fg={} adapter_fingerprint_sha256={:x} probe_receipt_sha256={} probe_pe_sha256={} host_sha256={} package_receipt_sha256={} setup_recipe_sha256={} provider_id=0x{:016x} no_dispatch=1 no_evaluation=1",
        candidate_test,mode,mode_enum,w,h,requested.host_mode(),effective.host_mode(),
        adapter.finalize(),receipt_sha,pin.probe_sha256,pin.host_sha,pin.package_receipt_sha,
        pin.setup_recipe_sha,pin.provider_id)
}
impl ProductCandidate {
    pub(super) fn capability_receipt_note(&self,proof:&ProbeProof)->String{
        capability_receipt_note_fields(self.pin,proof.quality(),proof.resolution(),self.request.frame_generation,
            self.effective_fg,self.candidate_test,proof.adapter_key(),proof.luid(),proof.receipt_sha())
    }
    pub(super) fn prepare(p:&Paths,runtime_path:&std::path::Path,runtime:ApprovedNativeVariant,
        local:PreparedLocalProvider,request:ProductGraphicsRequest,display:NativeDisplayMode,candidate_test:bool)->Result<Self>{
        let candidates=candidate_profiles(p,runtime_path,runtime,&local,candidate_test)?;
        let effective_fg=effective_fg_mode(request,&candidates,local.fg_dir.is_some(),display);
        ensure!(offered_fg(&candidates,request.quality,request.resolution,request.frame_generation)
            &&offered_fg(&candidates,request.quality,request.resolution,effective_fg),
            "No independently reviewed packaged product profile is available for the local provider");
        let (pin,_)=selected_product_pin(runtime,&local,candidate_test)?
            .ok_or_else(||anyhow::anyhow!("Missing product/candidate pin"))?;
        if effective_fg.needs_owner(){
            ensure!(local.fg_dir.is_some()&&display==NativeDisplayMode::Borderless,
                "Experimental FG needs exact local signed files and verified Borderless extent");
        }
        Ok(Self{pin,runtime,local,request,effective_fg,candidate_test})
    }
    pub(super) fn verify_current(&self,p:&Paths,runtime:&std::path::Path)->Result<()>{
        let latest=super::product_provider::verify_installed_for(p,self.local.family)?.ok_or_else(||anyhow::anyhow!("Verified local provider missing"))?;
        ensure!(latest==self.local,"Local provider identity changed since product preflight");
        self.pin.verify_probe_and_menu(p,runtime,self.runtime,self.candidate_test)
    }
    pub(super) fn probe_path(&self,runtime:&std::path::Path)->std::path::PathBuf{runtime.join(self.pin.probe_file())}
    pub(super) fn local_dir(&self)->&std::path::Path{&self.local.sr_dir}
    pub(super) fn quality(&self)->ProductQuality{self.request.quality}
    pub(super) fn resolution(&self)->Resolution{self.request.resolution}
    pub(super) fn extent_probe(&self)->bool{self.pin.extent_probe}
    pub(super) fn menu_manifest_blake3(&self)->&'static str{self.pin.menu_manifest_blake3}
    pub(super) fn preview_settings(&self,old:Option<&str>,o:&Options)->Result<Option<String>>{
        ProductLaunchPlan{request:self.request,effective_fg:self.effective_fg,local:self.local.clone(),
            review:CandidateFgReview::default()}.desired_settings(old,o)
    }
    #[cfg(not(all(windows,feature="native-menu-private-review")))]
    pub(super) fn hotkey_scope(&self,copy:Option<String>)->Result<crate::hotkeys_io::ProductHotkeyScope>{
        ensure!(self.candidate_test==copy.is_some(),"Product hotkey copy scope mismatch");
        let menu_hash=|name:&str|self.pin.menu_files.iter().find(|(n,_,_)|*n==name)
            .map(|(_,_,sha)|sha.to_string()).ok_or_else(||anyhow::anyhow!("Missing exact product hotkey menu pin"));
        Ok(crate::hotkeys_io::ProductHotkeyScope{
            candidate_test:self.candidate_test,candidate_test_plan_sha256:copy,
            runtime_sha256:self.pin.host_sha.to_string(),source_commit:self.pin.source_commit.to_string(),
            source_tree:self.pin.source_tree.to_string(),package_receipt_sha256:self.pin.package_receipt_sha.to_string(),
            provider_recipe_sha256:self.pin.setup_recipe_sha.to_string(),provider_license_sha256:self.pin.license_sha.to_string(),
            provider_wrapper_sha256:self.pin.wrapper_sha.to_string(),provider_effect_sha256:self.pin.effect_sha.to_string(),
            provider_model_sha256:self.pin.model_sha.to_string(),menu_manifest_blake3:self.pin.menu_manifest_blake3.to_string(),
            menu_manifest_sha256:menu_hash("VISE/reborn-native-menu.manifest")?,
            menu_asi_sha256:menu_hash("VISE/plugins/reborn-settings.asi")?,
        })
    }
    pub(super) fn admit(&self,proof:&ProbeProof,display:NativeDisplayMode)->Result<ProductLaunchPlan>{
        if self.candidate_test{
            let evidence=ProductProviderEvidence::from_current_probes(&self.local,std::slice::from_ref(proof))?;
            let (_,modes)=selected_product_pin(self.runtime,&self.local,true)?
                .ok_or_else(||anyhow::anyhow!("Actual candidate pin missing"))?;
            let effective_fg=effective_fg_mode(self.request,&modes,self.local.fg_dir.is_some(),display);
            ensure!(self.pin.local_matches(&evidence,evidence.adapter_key)
                && proof.quality()==self.request.quality&&proof.resolution()==self.request.resolution&&effective_fg==self.effective_fg
                &&offered_fg(&modes,self.request.quality,self.request.resolution,self.request.frame_generation)
                &&offered_fg(&modes,self.request.quality,self.request.resolution,effective_fg),
                "Candidate test refused by actual owned adapter/mode probe");
            ensure!(!effective_fg.needs_owner()||
                (self.local.fg_dir.is_some()&&display==NativeDisplayMode::Borderless),"Candidate FG requires signed local pair and Borderless");
            let review=candidate_fg_review(self.runtime,&self.local,self.request,effective_fg)?;
            Ok(ProductLaunchPlan{request:self.request,effective_fg,local:self.local.clone(),review})
        }else{
            let plan=ProductLaunchPlan::admit(self.runtime,&self.local,std::slice::from_ref(proof),self.request,display)?;
            ensure!(plan.effective_fg==self.effective_fg,"Verified effective FG mode changed after preparation");
            Ok(plan)
        }
    }
}

/// Readback is a configured path recognition only. It deliberately does not
/// hash large provider files on every status refresh or establish capability.
fn stage_alias(root:&std::path::Path,stage:&str)->Option<String>{
    let dir=root.join(stage).join("sr");
    let path=dir.to_str()?;
    if !dir.is_absolute()||path.chars().any(|c|c.is_control()||c=='\''||c=='"'){return None;}
    Some(format!("\"{}\"",path.replace('\\',"/")))
}
fn known_family_alias(root:&std::path::Path,family:ProviderFamily,current:&str)->bool{
    let matches=|stage:&str|stage_alias(root,stage).is_some_and(|a|alias_is_owned(current,&a));
    match family{
        ProviderFamily::Base=>matches(ProviderFamily::Base.dir())
            ||matches(super::product_provider::HISTORICAL_BASE_DIR)
            ||matches(super::product_provider::prebuilt::ID)
            ||(cfg!(feature="native-v121-hotfix-review")&&matches("distinct-sr-v1-r4-deterministic-review")),
        ProviderFamily::Extended=>matches(ProviderFamily::Extended.dir())||matches(super::product_provider::EXTENDED_DYNAMIC_DIR),
    }
}
fn configured_family_alias_matches(p:&Paths,family:ProviderFamily,current:&str)->bool{
    known_family_alias(&p.root.join("local-providers"),family,current)
}
/// Read-only migration hint for the verified selected provider. Never load
/// the old path or expose it to the UI. Apply rechecks the exact settings.
pub(super) fn provider_alias_needs_apply(p:&Paths,text:&str,local:&PreparedLocalProvider)->bool{
    let Ok(map)=parse_settings(text)else{return false;};
    let current=map.get("fsr4_dll_dir").copied().unwrap_or("");
    let Some(path)=local.sr_dir.to_str()else{return false;};
    if !local.sr_dir.is_absolute()||path.chars().any(|c|c.is_control()||c=='\''||c=='"'){return false;}
    !alias_is_owned(current,&format!("\"{}\"",path.replace('\\',"/")))
        &&[ProviderFamily::Base,ProviderFamily::Extended].into_iter()
            .any(|family|configured_family_alias_matches(p,family,current))
}
pub(super) fn configured_owned_resolution(text:&str)->Option<Resolution>{
    let map=parse_settings(text).ok()?; Resolution::from_saved(map.get("internal_resolution")?)
}
pub(super) fn configured_owned_quality(p:&Paths,text:&str)->Option<ProductQuality>{
    let map=parse_settings(text).ok()?;
    let current=map.get("fsr4_dll_dir").copied().unwrap_or("");
    let family=[ProviderFamily::Base,ProviderFamily::Extended].into_iter()
        .find(|&f|configured_family_alias_matches(p,f,current))?;
    if map.get("upscaler")!=Some(&"fsr")||configured_owned_resolution(text).is_none(){return None;}
    match (family,map.get("render_scale")?.trim_end_matches('%').parse::<u8>().ok()?){
        (ProviderFamily::Base,50)=>Some(ProductQuality::Performance),(ProviderFamily::Base,59)=>Some(ProductQuality::Balanced),
        (ProviderFamily::Base,67)=>Some(ProductQuality::Quality),(ProviderFamily::Extended,77)=>Some(ProductQuality::QualityCustom77),
        (ProviderFamily::Extended,100)=>Some(ProductQuality::Dlaa),_=>None,
    }
}
/// Verify the actual saved local product alias only for managed data-only
/// verification. This does NOT admit a provider for Play, device creation,
/// shader warmup or an arbitrary external directory. The target runtime and
/// local provider recipe must independently match their exact compiled pin.
pub(super) fn require_verify_only_update_settings(p:&Paths,settings:&str,target:ApprovedNativeVariant,candidate_test:bool)
    ->Result<Option<PreparedLocalProvider>>{
    let observed=ObservedSettings::parse(settings)?;
    if !observed.external_fidelityfx_dir{observed.require_stock_safe()?;return Ok(None)}
    ensure!(target.managed.is_some_and(|release|release.reuse_verify_only_v1),
        "Owned DLSS settings can only be preserved by an exact managed data-only verify update");
    require_verified_saved_alias(p,settings,target,candidate_test,observed)
}

// This is a file/alias/managed-pin check only, not authorization to load a
// provider. Both callers independently admit their actual operation.
fn require_verified_saved_alias(p:&Paths,settings:&str,target:ApprovedNativeVariant,candidate_test:bool,mut observed:ObservedSettings)
    ->Result<Option<PreparedLocalProvider>>{
    let resolution=configured_owned_resolution(settings).context("Saved DLSS resolution unknown")?;
    let quality=configured_owned_quality(p,settings).context("Unrelated external Native provider directory preserved; operation requires the exact verified owned DLSS alias")?;
    let local=super::product_provider::verify_installed_for(p,quality.family())?
        .context("Verified local DLSS provider for the saved Native mode is missing; preserved")?;
    let map=parse_settings(settings)?;
    let raw=map.get("fsr4_dll_dir").copied().unwrap_or("");
    let local_path=local.sr_dir.to_str().context("Verified local DLSS provider path is not Unicode")?;
    ensure!(local.family==quality.family()&&local.sr_dir.is_absolute()&&
        !local_path.chars().any(|c|c.is_control()||c=='\''||c=='"')&&
        alias_is_owned(raw,&format!("\"{}\"",local_path.replace('\\',"/"))),
        "Saved Native DLSS path differs from the actual verified local provider; preserved");
    let (_,modes)=selected_product_pin(target,&local,candidate_test)?
        .context("Exact managed update target has no independently pinned saved DLSS provider")?;
    ensure!(modes.iter().any(|m|m.quality==quality&&m.resolution==resolution&&m.frame_generation_modes.contains(&ProductFrameGeneration::Off)),
        "Managed update target does not offer the saved exact DLSS quality; settings preserved");
    // Only this exact approved path fact differs from the stock-safe parser;
    // all other settings constraints stay authoritative. No bytes are written
    // and the real GPU/provider Play probe still happens on the next Play.
    observed.external_fidelityfx_dir=false;
    observed.require_stock_safe()?;
    Ok(Some(local))
}
/// Offline prewarm builds known shaders and D3D12 pipeline objects via
/// open_pipeline_device; the title's provider/FG device build is not run.
/// Validate and preserve the exact saved provider without Play admission,
/// settings writes, or an arbitrary external DLL directory.
pub(super) fn require_saved_profile_prewarm(p:&Paths,settings:Option<&str>,selected:&SelectedNativeRuntime,o:&Options)->Result<()> {
    let Some(settings)=settings else{return Ok(());};
    let observed=ObservedSettings::parse(settings)?;
    if !observed.external_fidelityfx_dir {return Ok(());}
    if o.native_provider_transition==Some(NativeProviderTransition::Stock) {
        ensure!(o.apply_settings&&o.product_graphics.is_none(),"Explicit stock transition required");
        return Ok(());
    }
    ensure!(!o.candidate_test&&!o.apply_settings&&o.product_graphics.is_none()&&o.expected_settings_revision.is_some(),
        "Prewarm requires the exact saved Native graphics profile; apply pending graphics separately on Play");
    let target=selected.variant.context("Prewarm needs a verified selected Native runtime for saved DLSS")?;
    ensure!(target.managed.is_some(),"Prewarm needs a verified managed Native runtime for saved DLSS");
    require_verified_saved_alias(p,settings,target,false,observed)?;
    Ok(())
}
pub(super) fn saved_off_request(quality:ProductQuality,resolution:Resolution)->ProductGraphicsRequest{
    ProductGraphicsRequest{upscaler:ProductUpscaler::DlssSr,quality,resolution,frame_generation:ProductFrameGeneration::Off}
}
pub(super) fn desired_stock_or_clear_owned_alias(p:&Paths,old:Option<&str>,o:&Options)->Result<Option<String>>{
    if let Some(old)=old {
        let map=parse_settings(old)?;
        let current=map.get("fsr4_dll_dir").copied().unwrap_or("");
        if [ProviderFamily::Base,ProviderFamily::Extended].into_iter().any(|family|configured_family_alias_matches(p,family,current)){
            if o.native_provider_transition==Some(NativeProviderTransition::Stock){
                ensure!(o.apply_settings&&o.product_graphics.is_none(),"Explicit stock transition required");
                let next=update_settings(&set_alias(old,"\"\"")?,o)?;
                ObservedSettings::parse(&next)?.require_stock_safe()?;
                return Ok((next!=old).then_some(next));
            }
            let quality=configured_owned_quality(p,old).ok_or_else(||anyhow::anyhow!("Unrecognized owned DLSS mode; preserved"))?;
            let mut stock=o.clone();
            stock.product_graphics=None;stock.resolution=configured_owned_resolution(old).context("Saved DLSS resolution unknown")?;stock.upscaler=Upscaler::Fsr4;
            stock.render_scale=quality.dimensions().0;
            if !o.apply_settings{return Ok(None);}
            let next=update_settings(old,&stock)?;
            let mut observed=ObservedSettings::parse(&next)?;
            observed.external_fidelityfx_dir=false;
            observed.require_stock_safe()?;
            return Ok((next!=old).then_some(next));
        }
    }
    desired_settings(old,o)
}

/// Concrete normal launch parameter plan after trusted preparation, actual
/// current local per-mode probe and the compiled managed product pin.
pub(super) struct ProductLaunchPlan {
    request: ProductGraphicsRequest,
    effective_fg:ProductFrameGeneration,
    local: PreparedLocalProvider,
    review:CandidateFgReview,
}
impl ProductLaunchPlan {
    pub(super) fn admit(runtime:ApprovedNativeVariant,local:&PreparedLocalProvider,
        probes:&[ProbeProof],request:ProductGraphicsRequest,display:NativeDisplayMode)->Result<Self>{
        let evidence=ProductProviderEvidence::from_current_probes(local,probes)?;
        let profiles=reviewed_product_profiles(Some(runtime),Some((&evidence,evidence.adapter_key)));
        let effective_fg=effective_fg_mode(request,&profiles,local.fg_dir.is_some(),display);
        ensure!(offered_fg(&profiles,request.quality,request.resolution,request.frame_generation)
            &&offered_fg(&profiles,request.quality,request.resolution,effective_fg),
            "The exact runtime, local provider and requested product profile have not been approved");
        if effective_fg.needs_owner() {
            ensure!(local.fg_dir.is_some()&&display==NativeDisplayMode::Borderless,
                "Experimental FSR FG needs its exact local signed pair and the verified Borderless extent");
        }
        // Production auto/dynamic remain absent until separate actual
        // per-profile title proofs are independently reviewed and pinned.
        Ok(Self{request,effective_fg,local:local.clone(),review:CandidateFgReview::default()})
    }

    /// Only the approved process-local flags, using paths actually derived
    /// from the verified workspace. Off deliberately supplies no FG dir,
    /// proxy/guide/allocation flags. Ready-Off explicitly reserves the same
    /// verified SDK owner with its unique startup-disabled mode token.
    /// No inherited env should survive the ordinary launcher scrub.
    pub(super) fn environment(&self)->Result<Vec<(&'static str,String)>>{
        let fg=self.effective_fg.needs_owner();
        let mut env=vec![
            ("REBORN_NATIVE_FSRFG_DISTINCT_SR","1".into()),
            ("REBORN_NATIVE_FSRFG_SR_WRAPPER_BLAKE3",self.local.wrapper_blake3.clone()),
            ("REBORN_NATIVE_FSRFG_SR_WRAPPER_BYTES",self.local.wrapper_bytes.to_string()),
            ("REBORN_NATIVE_FSRFG_SR_EFFECT_BLAKE3",self.local.effect_blake3.clone()),
            ("REBORN_NATIVE_FSRFG_SR_EFFECT_BYTES",self.local.effect_bytes.to_string()),
            ("REBORN_NATIVE_DLSSG","off".into()),("REBORN_NATIVE_NR_ENABLE","off".into()),
            ("REBORN_NATIVE_RR_ENABLE","off".into()),
            ("REBORN_NATIVE_FSRFG",self.effective_fg.host_mode().into()),
        ];
        if self.request.quality.family()==ProviderFamily::Extended{
            env.push(("REBORN_NATIVE_SR_EXTENDED_PROBE",self.request.quality.wire_mode().into()));
        }
        if fg {
            let dir=self.local.fg_dir.as_ref().and_then(|p|p.to_str()).ok_or_else(||anyhow::anyhow!("Verified local FG directory missing"))?;
            env.push(("REBORN_NATIVE_FSRFG_DIR",dir.to_owned()));
            for name in ["REBORN_NATIVE_FG316_DETACHED_POOL","REBORN_NATIVE_FG316_POOL_PRETOKEN",
                         "REBORN_NATIVE_FG316_DEFER_SAME_WAIT","REBORN_NATIVE_FG316_RUNTIME_CONTROL",
                         "REBORN_NATIVE_FG316_DXGI_CADENCE","REBORN_NATIVE_FG316_RTSS_CADENCE","REBORN_NATIVE_FG316_PRESSURE_RECOVERY"] {
                env.push((name,"1".into()));
            }
            if self.review.auto_settings{
                env.push(("REBORN_NATIVE_FG316_AUTO_SETTING_PAUSE","1".into()));
            }
            if self.review.dynamic_base{
                ensure!(self.review.auto_settings&&self.request.quality.family()==ProviderFamily::Base,
                    "Dynamic base FG requires exact candidate auto-settings review and base mode");
                env.push(("REBORN_NATIVE_FG316_DYNAMIC_BASE","1".into()));
            }
        }
        Ok(env)
    }

    fn alias(&self)->Result<String> {
        let path=self.local.sr_dir.to_str().ok_or_else(||anyhow::anyhow!("Non-Unicode product provider directory"))?;
        ensure!(self.local.sr_dir.is_absolute()&&!path.chars().any(|c|c.is_control()||c=='\''||c=='"'),
            "Unsafe verified local product provider directory");
        Ok(format!("\"{}\"",path.replace('\\',"/")))
    }

    /// Explicit ordinary product settings transaction, to be called only
    /// after the revision/operation ownership guard and real plan admission.
    /// Preserve unrelated settings, reject arbitrary preexisting paths and
    /// never select FSR4 under a DLSS label.
    pub(super) fn desired_settings(&self,old:Option<&str>,o:&Options)->Result<Option<String>> {
        ensure!(o.product_graphics==Some(self.request),"Product plan request changed");
        let alias=self.alias()?;
        let old=old.unwrap_or("");
        let map=parse_settings(old)?;
        let current=map.get("fsr4_dll_dir").copied().unwrap_or("");
        let owned=alias_is_owned(current,&alias);
        let sibling_owned=self.local.sr_dir.parent().and_then(|p|p.parent()).is_some_and(|root|{
            [ProviderFamily::Base,ProviderFamily::Extended].into_iter().any(|family|known_family_alias(root,family,current))
        });
        ensure!(stock_fidelityfx_dir(current)||owned||(o.apply_settings&&sibling_owned),
            "Unrelated external Native provider path is preserved; switching owned provider requires explicit Apply");
        let (_,scale)=self.request.temporal_alias();
        if !o.apply_settings {
            ensure!(owned&&map.get("upscaler")==Some(&"fsr")
                &&map.get("internal_resolution")==Some(&self.request.resolution.key())
                &&map.get("render_scale").and_then(|s|s.trim_end_matches('%').parse::<u8>().ok())==Some(scale),
                "Apply the selected product graphics profile explicitly before Play");
            let mut observed=ObservedSettings::parse(old)?;
            observed.external_fidelityfx_dir=false; // exact owned alias only
            observed.require_stock_safe()?;
            return Ok(None);
        }
        if o.native_restart_quality_choice.as_ref().is_some_and(|c|c.decision.applies()){
            ensure!((owned||sibling_owned)&&map.get("upscaler")==Some(&"fsr")&&map.get("internal_resolution")==Some(&self.request.resolution.key()),
                "Queued DLSS startup mode requires an already-owned provider and confirmed current output resolution; request retained");
            // This independently requested quality transaction changes
            // ONLY the owned provider alias and exact render scale. Do not
            // use the larger normal preferences writer or modify HDR/threads/
            // title effects, controller, display, texture or other saved rows.
            let next=replace_restart_quality(old,&alias,scale)?;
            let mut observed=ObservedSettings::parse(&next)?;
            observed.external_fidelityfx_dir=false;
            observed.require_stock_safe()?;
            return Ok((next!=old).then_some(next));
        }
        // Normal Native shared settings are applied via the existing writer;
        // bypass only its intentionally refusing future product selection in
        // this already verified plan, not the normal user entry point.
        let mut stock=o.clone();
        stock.product_graphics=None; stock.resolution=self.request.resolution;
        stock.upscaler=Upscaler::Fsr4; stock.render_scale=scale;
        let next=set_alias(&update_settings(old,&stock)?,&alias)?;
        let mut observed=ObservedSettings::parse(&next)?;
        observed.external_fidelityfx_dir=false; // exact owned alias written above
        observed.require_stock_safe()?;
        Ok((next!=old).then_some(next))
    }
}
/// Actual title observations are separate from the local context-only
/// capability probe and the stored provider/profile selection.
#[derive(Default)]
pub(super) struct ProductRuntimeObservation {
    identity:bool,evaluated:bool,noted:bool,refused:bool,
}
impl ProductRuntimeObservation {
    fn evaluation_matches(quality:ProductQuality,line:&str)->bool{Self::evaluation_matches_for(quality,Resolution::P1440,line)}
    fn evaluation_matches_for(quality:ProductQuality,resolution:Resolution,line:&str)->bool{
        let (_,w,h)=quality.dimensions_for(resolution); let (ow,oh)=resolution.dimensions();
        let (name,mode)=quality.actual_mode();
        let expected=format!("REBORN_PUBLIC_DLSS_SR actual-evaluate mode={name} enum={mode} render={w}x{h} output={ow}x{oh}");
        line.find("REBORN_PUBLIC_DLSS_SR actual-evaluate").is_some_and(|i|line[i..].trim()==expected)
    }
    pub(super) fn observe(&mut self,plan:&ProductLaunchPlan,line:&str)->Option<String>{
        let lower=line.to_ascii_lowercase();
        if lower.contains("upscale: fsr4 provider="){
            let exact=lower.contains("provider=reborn public dlss sr")
                &&lower.contains("provider_id=0x5245424f524e5301")
                &&lower.contains("loader_dll=")&&lower.contains("reborn_native_dlss_sr_dx12.dll")
                &&lower.contains(&plan.local.effect_blake3.to_ascii_lowercase());
            if exact {self.identity=true;}
            else if !self.refused {
                self.refused=true;
                return Some("Native product title selected a different upscaler identity; requested DLSS SR is not verified.".into());
            }
        }
        if lower.contains("local-sr-provider-identity-changed")||lower.contains("fg316-distinct-sr-identity"){
            if !self.refused {self.refused=true;
                return Some("Native product local provider identity was refused in the title. No DLSS claim; restart or select another verified renderer.".into());
            }
        }
        if Self::evaluation_matches_for(plan.request.quality,plan.request.resolution,line){self.evaluated=true;}
        if self.identity&&self.evaluated&&!self.noted&&!self.refused{
            self.noted=true;
            return Some("Actual title DLSS SR provider identity and requested startup evaluation verified. Frame generation status depends on actual F9 telemetry.".into());
        }
        None
    }
    pub(super) fn summary(&self,plan:&ProductLaunchPlan)->String{
        let sr=if self.refused{"Requested product DLSS SR title proof was refused."}
            else if self.identity&&self.evaluated{"Actual title DLSS SR identity and requested startup evaluation observed."}
            else{"No exact requested title DLSS SR evaluation was observed; this run is not successful SR evidence."};
        let fg=match plan.effective_fg{
            ProductFrameGeneration::Off=>"FG startup does not request an owner; live enabling requires restart.",
            ProductFrameGeneration::ExperimentalFsr3ReadyOff=>"FG startup requests a disabled compatible standby owner; actual in-game availability depends on its real F9/runtime admission.",
            ProductFrameGeneration::ExperimentalFsr3SdkDefault2x=>"Experimental FSR FG requested; use actual F9 runtime status, not a display FPS multiplier.",
        };
        format!("{sr} {fg}")
    }
}

fn alias_is_owned(raw:&str,approved:&str)->bool{
    let unquote=|s:&str|s.trim().strip_prefix('"').and_then(|v|v.strip_suffix('"')).map(str::to_owned);
    let (Some(raw),Some(approved))=(unquote(raw),unquote(approved))else{return false;};
    key(std::path::Path::new(&raw))==key(std::path::Path::new(&approved))
}
fn replace_restart_quality(old:&str,alias:&str,scale:u8)->Result<String>{
    parse_settings(old)?;
    let mut alias_seen=false;let mut scale_seen=false;let mut out=String::new();
    for raw in old.split_inclusive('\n'){
        let trimmed=raw.trim_end_matches(['\r','\n']);
        let suffix=&raw[trimmed.len()..];
        let body=trimmed.trim_start_matches('\u{feff}');
        let prefix=&trimmed[..trimmed.len()-body.len()];
        if let Some((key,_))=setting_body(body).split_once('='){
            match key.trim(){
                "fsr4_dll_dir"=>{out.push_str(prefix);out.push_str(&format!("fsr4_dll_dir = {alias}"));out.push_str(suffix);alias_seen=true;continue;},
                "render_scale"=>{out.push_str(prefix);out.push_str(&format!("render_scale = {scale}"));out.push_str(suffix);scale_seen=true;continue;},
                _=>{}
            }
        }
        out.push_str(raw);
    }
    ensure!(alias_seen&&scale_seen,"Owned DLSS settings lack exact alias/scale records; preserved");
    Ok(out)
}
fn set_alias(old:&str,alias:&str)->Result<String>{
    parse_settings(old)?; // reject duplicate keys before replacing
    let mut out=String::new();let mut seen=false;
    for raw in old.lines(){
        if setting_body(raw).split_once('=').is_some_and(|(k,_)|k.trim()=="fsr4_dll_dir"){
            out.push_str(&format!("fsr4_dll_dir = {alias}"));seen=true;
        }else{out.push_str(raw);}
        out.push('\n');
    }
    if !seen{out.push_str(&format!("fsr4_dll_dir = {alias}\n"));}
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn public_experimental_matched_pins_have_all_current_probe_eligible_modes() {
        assert_eq!(DYNAMIC_PRODUCT_RUNTIME_PROFILES.len(),8);
        for pin in DYNAMIC_PRODUCT_RUNTIME_PROFILES {
            let modes=pin.profiles();
            assert_eq!(modes.len(),if pin.family()==ProviderFamily::Base{9}else{6});
            assert!(modes.iter().all(|p|(p.evidence_policy==Some(ProductEvidencePolicy::ExperimentalMatchedTitleCurrentProbe)||p.evidence_policy==Some(ProductEvidencePolicy::ExperimentalMixedTitleCurrentProbe))
                &&p.frame_generation_modes.contains(&ProductFrameGeneration::ExperimentalFsr3SdkDefault2x)
                &&!p.frame_generation_modes.contains(&ProductFrameGeneration::ExperimentalFsr3ReadyOff)));
        }
    }

    #[test]
    fn dynamic_production_family_requires_real_mixed_evidence_then_exact_current_probe(){
        // Synthetic evidence ONLY tests the contract shape, never fills a pin.
        let sample=TitleSample{quality:ProductQuality::Performance,resolution:Resolution::P1440,receipt_sha:"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"};
        let mixed=TitleSample{quality:ProductQuality::Balanced,resolution:Resolution::P1080,receipt_sha:"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"};
        let review=DynamicTitleEvidence{baseline_sr_off:sample,baseline_fg:Some(sample),mixed:MixedExtentTitleEvidence{sr:mixed,desktop_resolution:Resolution::P1440,fg:Some(mixed)},ready_off:None};
        let pin=ProductRuntimePin{extent_probe:true,profiles:&[],dynamic_title:Some(review),..APPROVED_PRODUCT_RUNTIME_PROFILES[0]};
        let profiles=pin.profiles();
        assert_eq!(profiles.len(),9);
        assert!(profiles.iter().all(|p|p.evidence_policy==Some(ProductEvidencePolicy::FamilyTitleCurrentProbe)&&p.frame_generation_modes.contains(&ProductFrameGeneration::Off)&&p.frame_generation_modes.contains(&ProductFrameGeneration::ExperimentalFsr3SdkDefault2x)&&!p.frame_generation_modes.contains(&ProductFrameGeneration::ExperimentalFsr3ReadyOff)));
        assert!(profiles.iter().any(|p|p.quality==ProductQuality::Quality&&p.resolution==Resolution::P2160));
        assert!(ProductRuntimePin{extent_probe:false,..pin}.profiles().is_empty());
        assert!(DynamicTitleEvidence{mixed:MixedExtentTitleEvidence{desktop_resolution:Resolution::P1080,..review.mixed},..review}.profiles(ProviderFamily::Base).is_empty());
        assert!(review.profiles(ProviderFamily::Extended).is_empty());
        assert!(DynamicTitleEvidence{baseline_fg:None,..review}.profiles(ProviderFamily::Base).is_empty());
        let sr=DynamicTitleEvidence{baseline_fg:None,mixed:MixedExtentTitleEvidence{fg:None,..review.mixed},..review};
        assert!(sr.profiles(ProviderFamily::Base).iter().all(|p|p.frame_generation_modes==vec![ProductFrameGeneration::Off]));
        assert!(DynamicTitleEvidence{ready_off:Some(sample),..sr}.profiles(ProviderFamily::Base).is_empty());
        // Family proof is not current device admission; exact owned probe is
        // still mandatory and the synthetic pin is not in the production table.
        assert!(filter_current_probe_modes(profiles.clone(),&[]).is_empty());
        let log="CAPABILITY-PROBE input=verbatim reported_verbatim=1 wrapper_volume=11111111 wrapper_index=0000000000000001 effect_volume=11111111 effect_index=0000000000000002 model_volume=11111111 model_index=0000000000000003 adapter=10de:2206 luid=0000000000000001\nCAPABILITY-PROBE before-device video_usage=0 budget=1000000000\nREBORN_PUBLIC_DLSS_SR sdk-path-normalized mapped_verbatim=1 sdk_verbatim=0 verified_file_ids=4\nREBORN_PUBLIC_DLSS_SR sdk-path-form feature_verbatim=0 data_verbatim=0 model_file_verified=1 data_directory_verified=1\nREBORN_PUBLIC_DLSS_SR capability-values reads_ok=1 available=1 needs_driver=0 init_result=0x00000001 expected_success=0x00000001\nREBORN_PUBLIC_DLSS_SR mode-settings mode=Performance enum=0 render=960x540 output=1920x1080 optimal=960x540 min=960x540 max=1920x1080 bounds_verified=1 admitted=1\nCAPABILITY-PROBE result=0 context_present=1 flags=0x29 render=960x540 output=1920x1080 no_dispatch=1\nCAPABILITY-PROBE admitted provider_id=0x5245424f524e5301 destroy=0 handle_cleared=1 no_evaluation=1\nCAPABILITY-PROBE after-capability video_usage=1000 budget=1000000000\n";
        let probe=super::super::product_probe::parse_owned_probe_for(ProductQuality::Performance,Resolution::P1080,true,0,b"",log.as_bytes()).unwrap();
        let exact=filter_current_probe_modes(profiles,&[probe]);
        assert_eq!(exact.len(),1);assert_eq!(exact[0].quality,ProductQuality::Performance);assert_eq!(exact[0].resolution,Resolution::P1080);
        assert!(reviewed_product_profiles(None,None).is_empty());
    }
    use super::*;
    #[test]
    fn queued_startup_quality_changes_only_owned_alias_and_scale(){
        let original="upscaler = fsr\r\ninternal_resolution = 1440p\r\nrender_scale = 50\r\nfsr4_dll_dir = old\r\n# keep me\r\ntexture_detail = 80\r\nunknown = x";
        let changed=replace_restart_quality(original,"new",77).unwrap();
        assert_eq!(changed,"upscaler = fsr\r\ninternal_resolution = 1440p\r\nrender_scale = 77\r\nfsr4_dll_dir = new\r\n# keep me\r\ntexture_detail = 80\r\nunknown = x");
        assert!(replace_restart_quality("render_scale = 50","new",77).is_err());
    }
    #[test]
    fn only_exact_own_menu_diagnostic_names_and_content(){
        assert!(known_diagnostic(".enginehook/report.json").is_some());
        assert!(known_diagnostic("VISE/vise.log").is_some());
        assert!(known_diagnostic("VISE/vise-kelvaroq.log").is_some());
        for name in ["VISE/other.log","VISE/plugins/a.asi","VISE/Vise.log","VISE/vise.log.exe"]{
            assert!(known_diagnostic(name).is_none());
        }
        assert!(validate_own_diagnostic("VISE/vise.log",b"[INFO] loaded plugin 'reborn-settings.asi'").is_ok());
        assert!(validate_own_diagnostic("VISE/vise.log",b"").is_ok());
        assert!(validate_own_diagnostic("VISE/vise.log",b"MZ\0payload").is_err());
        assert!(validate_own_diagnostic("VISE/vise-kelvaroq.log",b"title mapped: entry=kelvaroq_on_title_mapped").is_ok());
        assert!(validate_own_diagnostic(".enginehook/report.json",b"{\"schema\":\"openrage-loader-report/1\",\"mods\":[]}").is_err());
    }

    #[test]
    fn product_runtime_evaluation_is_exact_mode_and_extent() {
        assert!(ProductRuntimeObservation::evaluation_matches(ProductQuality::Quality,
            "REBORN_PUBLIC_DLSS_SR actual-evaluate mode=Quality enum=2 render=1706x960 output=2560x1440"));
        assert!(!ProductRuntimeObservation::evaluation_matches(ProductQuality::Balanced,
            "REBORN_PUBLIC_DLSS_SR actual-evaluate mode=Quality enum=2 render=1706x960 output=2560x1440"));
        assert!(!ProductRuntimeObservation::evaluation_matches(ProductQuality::Quality,
            "REBORN_PUBLIC_DLSS_SR mode-context-admitted-evaluation-pending code=0x00000001"));
    }
    #[cfg(windows)]
    #[test]
    fn prebuilt_and_legacy_aliases_are_recognized_only_in_the_same_workspace(){
        let root=std::path::Path::new("D:/Native/local-providers");
        assert!(known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/distinct-sr-v1-0663ff-prebuilt-v1/sr\""));
        assert!(known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/distinct-sr-v1-0663ff/sr\""));
        assert!(known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/distinct-sr-v1/sr\""));
        assert!(!known_family_alias(root,ProviderFamily::Base,"\"D:/Other/local-providers/distinct-sr-v1-0663ff-prebuilt-v1/sr\""));
        assert!(!known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/foo/sr\""));
        assert!(!known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/distinct-sr-v2-extended/sr\""));
        assert!(known_family_alias(root,ProviderFamily::Extended,"\"D:/Native/local-providers/distinct-sr-v2-extended/sr\""));
        assert!(known_family_alias(root,ProviderFamily::Extended,"\"D:/Native/local-providers/distinct-sr-v2-extended-dynamic-d19541/sr\""));
        assert!(!known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/distinct-sr-v2-extended-dynamic-d19541/sr\""));
        assert!(!known_family_alias(root,ProviderFamily::Extended,"\"D:/Other/local-providers/distinct-sr-v2-extended-dynamic-d19541/sr\""));
        assert!(!known_family_alias(root,ProviderFamily::Extended,"\"D:/Native/local-providers/distinct-sr-v2-extended-dynamic-unknown/sr\""));
        assert_eq!(known_family_alias(root,ProviderFamily::Base,"\"D:/Native/local-providers/distinct-sr-v1-r4-deterministic-review/sr\""),cfg!(feature="native-v121-hotfix-review"));
    }
    #[test]
    fn saved_prewarm_never_admits_unrelated_provider_or_unsaved_profile() {
        let p=Paths::new(std::path::Path::new("D:/Native"),std::path::Path::new("D:/Game"));
        let selected=SelectedNativeRuntime{path:p.runtime.clone(),variant:None};
        let mut o=Options::default();
        let stock="internal_resolution = 1440p\nupscaler = fsr\nrender_scale = 50\nfsr4_dll_dir = \"\"\n";
        let unrelated="internal_resolution = 1440p\nupscaler = fsr\nrender_scale = 50\nfsr4_dll_dir = \"D:/Other/provider\"\n";
        assert!(require_saved_profile_prewarm(&p,Some(stock),&selected,&o).is_ok());
        assert!(require_saved_profile_prewarm(&p,Some(unrelated),&selected,&o).is_err());
        o.expected_settings_revision=Some("a".repeat(64));
        assert!(require_saved_profile_prewarm(&p,Some(unrelated),&selected,&o).is_err());
        o.apply_settings=true;
        assert!(require_saved_profile_prewarm(&p,Some(unrelated),&selected,&o).is_err());
    }

    #[test]
    fn owned_alias_rejects_unrelated_provider() {
        let alias="\"E:/Native/local-providers/distinct-sr-v1/sr\"";
        assert!(alias_is_owned("\"e:/native/local-providers/distinct-sr-v1/sr\"",alias));
        assert!(!alias_is_owned("\"E:/different/provider\"",alias));
        let updated=set_alias("upscaler = fsr\nunknown = keep\nfsr4_dll_dir = \n",alias).unwrap();
        assert_eq!(parse_settings(&updated).unwrap()["fsr4_dll_dir"],alias);
        assert_eq!(parse_settings(&updated).unwrap()["unknown"],"keep");
        assert!(set_alias("fsr4_dll_dir = \nfsr4_dll_dir = x\n",alias).is_err());
    }
    #[test]
    fn logical_off_identity_is_never_replaced_by_effective_host_mode(){
        use ProductFrameGeneration::*;
        let request=ProductGraphicsRequest{upscaler:ProductUpscaler::DlssSr,quality:ProductQuality::Performance,resolution:Resolution::P1440,frame_generation:Off};
        let verified=ProductQuality::Performance.profile(vec![Off,ExperimentalFsr3ReadyOff]);
        let legacy=ProductQuality::Performance.profile(vec![Off]);
        let cfg=NativeDisplayMode::Borderless;
        assert_eq!(effective_fg_mode(request,std::slice::from_ref(&verified),true,cfg),ExperimentalFsr3ReadyOff);
        assert_eq!(request.frame_generation,Off,"logical settings/revision identity must remain intact");
        assert_eq!(effective_fg_mode(request,std::slice::from_ref(&verified),false,cfg),Off);
        assert_eq!(effective_fg_mode(request,std::slice::from_ref(&legacy),true,cfg),Off);
        assert_eq!(effective_fg_mode(request,std::slice::from_ref(&verified),true,NativeDisplayMode::Windowed),Off);
    }
    #[test]
    fn only_explicit_new_candidate_review_can_add_auto_or_dynamic_flags(){
        use ProductFrameGeneration::*;
        for &pin in CANDIDATE_TEST_PRODUCT_PROFILES{
            let legacy=CandidateTestProductPin{ready_off_test:false,auto_setting_test:false,dynamic_base_test:false,..pin};
            assert_eq!(legacy.fg_review(ProductQuality::Performance,ExperimentalFsr3SdkDefault2x),CandidateFgReview::default());
            let Some(&(quality,allowed))=pin.modes.first()else{continue};
            let fixture=CandidateTestProductPin{ready_off_test:true,auto_setting_test:true,
                dynamic_base_test:pin.pin.family()==ProviderFamily::Base,..pin};
            assert_eq!(fixture.fg_review(quality,Off),CandidateFgReview::default());
            let actual=fixture.fg_review(quality,ExperimentalFsr3ReadyOff);
            assert_eq!(actual.auto_settings,allowed);
            assert_eq!(actual.dynamic_base,allowed&&quality.family()==ProviderFamily::Base);
        }
    }
    #[test]
    fn ready_off_is_explicit_and_never_inferred_from_existing_test_pin(){
        use ProductFrameGeneration::*;
        assert!(!Off.needs_owner());
        assert_eq!(Off.host_mode(),"off");
        assert!(ExperimentalFsr3SdkDefault2x.needs_owner()&&ExperimentalFsr3ReadyOff.needs_owner());
        assert_ne!(ExperimentalFsr3ReadyOff.host_mode(),ExperimentalFsr3SdkDefault2x.host_mode());
        assert_eq!(ExperimentalFsr3ReadyOff.host_mode(),"sdk-default-diagnostic-2x-ready-off");
        // Pure fixtures only: a future actual candidate can explicitly opt
        // in without breaking this negative test. No actual pin is granted.
        if let Some(&old)=CANDIDATE_TEST_PRODUCT_PROFILES.first(){
            let unreviewed=CandidateTestProductPin{ready_off_test:false,auto_setting_test:false,dynamic_base_test:false,..old};
            assert!(candidate_test_modes(unreviewed).iter().all(|p|!p.frame_generation_modes.contains(&ExperimentalFsr3ReadyOff)));
            let fixture=CandidateTestProductPin{ready_off_test:true,..old};
            assert!(candidate_test_modes(fixture).iter().any(|p|p.frame_generation_modes.contains(&ExperimentalFsr3ReadyOff)));
        }
    }
    #[test]
    fn exact_three_typed_profiles_and_experimental_fg_not_strict_mode() {
        for (quality, scale, width, height) in [(ProductQuality::Performance,50,1280,720),
            (ProductQuality::Balanced,59,1505,847),(ProductQuality::Quality,67,1706,960)] {
            let req=ProductGraphicsRequest{upscaler:ProductUpscaler::DlssSr,quality,resolution:Resolution::P1440,
                frame_generation:ProductFrameGeneration::Off};
            let p=quality.profile(vec![ProductFrameGeneration::Off]);
            assert_eq!(req.temporal_alias(),("fsr",scale));
            assert_eq!((p.output_width,p.output_height,p.render_width,p.render_height),(2560,1440,width,height));
        }
        for (wire,quality,scale,width,height) in [
            ("dlaa",ProductQuality::Dlaa,100,2560,1440),
            ("quality-custom-77",ProductQuality::QualityCustom77,77,1969,1107)] {
            let req=serde_json::from_value::<ProductGraphicsRequest>(serde_json::json!({
                "upscaler":"dlss-sr","quality":wire,"frameGeneration":"off"})).unwrap();
            let p=quality.profile(vec![ProductFrameGeneration::Off]);
            assert_eq!(req.quality,quality);
            assert_eq!(req.temporal_alias(),("fsr",scale));
            assert_eq!((p.output_width,p.output_height,p.render_width,p.render_height),(2560,1440,width,height));
        }
        for quality in ["ultra-quality","native","77"] {
            assert!(serde_json::from_value::<ProductGraphicsRequest>(serde_json::json!({
                "upscaler":"dlss-sr","quality":quality,"frameGeneration":"off"})).is_err());
        }
        for fg in ["2x","sdk-default-diagnostic-2x","dlss-fg", "strict-2x"] {
            assert!(serde_json::from_value::<ProductGraphicsRequest>(serde_json::json!({
                "upscaler":"dlss-sr","quality":"performance","frameGeneration":fg})).is_err());
        }
        assert!(serde_json::from_value::<ProductGraphicsRequest>(serde_json::json!({
            "upscaler":"dlss-sr","quality":"quality","frameGeneration":"fsr3-sdk-default-2x"})).is_ok());
        assert!(serde_json::from_value::<ProductGraphicsRequest>(serde_json::json!({
            "upscaler":"fsr4","quality":"quality","frameGeneration":"off"})).is_err());
        assert_eq!(APPROVED_PRODUCT_RUNTIME_PROFILES.len(),2);
        assert!(reviewed_product_profiles(None,None).is_empty());
    }
}


#[cfg(test)]
mod r4_c64_ordinary_exact_review_contract {
    use super::*;
    const HOST:&str="64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd";
    const PACKAGE:&str="15f2cee58c20971a67682204d7875ea500d022d564ca9704f6d177f8772bc7d7";
    #[test]
    fn exact_legacy_r4_review_modes_only_and_private_tables_empty(){
        let pins=APPROVED_PRODUCT_RUNTIME_PROFILES;
        assert_eq!(pins.len(),2);
        assert_eq!(super::super::APPROVED_NATIVE_VARIANTS.len(),6);
        assert_eq!(CANDIDATE_TEST_PRODUCT_PROFILES.is_empty(),!cfg!(feature="native-v121-hotfix-review"));
        assert_eq!(super::super::CANDIDATE_TEST_NATIVE_VARIANTS.is_empty(),!cfg!(feature="native-v121-hotfix-review"));
        assert_eq!(super::super::CANDIDATE_TEST_DATA_PINS.is_empty(),!cfg!(feature="native-v121-hotfix-review"));
        let pin=pins[0];
        let variant=super::super::APPROVED_NATIVE_VARIANTS[0];
        assert_eq!(pin.host_sha,HOST);
        assert_eq!(pin.package_receipt_sha,PACKAGE);
        assert!(pin.runtime_matches(variant));
        assert_eq!(pin.family(),ProviderFamily::Base);
        assert_eq!(pin.setup_recipe_sha,"5ad85db92825040651be08eebf49cf75a441f5c5775530d8a22a39b63e7591a1");
        assert_eq!(pin.wrapper_sha,"0663ff787b97be9ee2afdded9ed41cb0b649b2018ae05440f184018fd45260d7");
        assert_eq!(pin.probe_sha256,"f68cc14760b3c118c033fba3daa1bc66fe6bf17e84a6ece1b00d1cd16e0016dc");
        assert_eq!(pin.menu_manifest_blake3,"2bef9c78c9f628cbc94a642c5b807ee5cdf5c725d83b468090faa315754558f5");
        assert!(pin.menu_files.iter().any(|&(p,_,h)|p=="VISE/vise_core.dll"&&h=="e810445a8be1adbb2af9682d2cf298194f587a536b482e42771aceb432f5cd16"));
        let profiles=pin.profiles();
        assert_eq!(profiles.iter().map(|p|p.quality).collect::<Vec<_>>(),vec![ProductQuality::Performance,ProductQuality::Balanced,ProductQuality::Quality]);
        assert_eq!(profiles[0].frame_generation_modes,vec![ProductFrameGeneration::Off,ProductFrameGeneration::ExperimentalFsr3SdkDefault2x]);
        assert!(profiles[1..].iter().all(|p|p.frame_generation_modes==vec![ProductFrameGeneration::Off]));
        assert!(pin.profiles.iter().all(|p|p.sdk_default_ready_off_title_receipt_sha.is_none()));
        assert!(reviewed_product_profiles(Some(variant),None).is_empty());
        // C478 has a distinct package/stock receipt but exactly the same
        // executable/menu/probe/provider and actual C0 title evidence.
        let fresh=pins[1];
        let fresh_variant=super::super::APPROVED_NATIVE_VARIANTS[1];
        assert_eq!(pin.title_evidence_package_receipt_sha,pin.package_receipt_sha);
        assert_eq!(fresh.title_evidence_package_receipt_sha,pin.package_receipt_sha);
        assert_ne!(fresh.package_receipt_sha,pin.package_receipt_sha);
        assert!(fresh.runtime_matches(fresh_variant)&&!fresh.runtime_matches(variant));
        assert!(pin.title_evidence_valid()&&fresh.title_evidence_valid());
        assert_eq!(fresh.profiles(),profiles);
        assert!(reviewed_product_profiles(Some(fresh_variant),None).is_empty());
        let mut bad=fresh;bad.wrapper_sha="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert!(bad.profiles().is_empty());
        let mut bad=fresh;bad.title_evidence_package_receipt_sha="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        assert!(bad.profiles().is_empty());
        let mut bad=fresh;bad.menu_manifest_blake3="cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
        assert!(bad.profiles().is_empty());
        let mut bad=fresh_variant;bad.vendor_manifest_sha256="dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";
        assert!(!same_r4_runtime_after_verified_stock(bad,variant));
        let mut bad=fresh_variant;bad.managed.as_mut().unwrap().conversion_contract="different-contract";
        assert!(!same_r4_runtime_after_verified_stock(bad,variant));
        assert_eq!(super::super::native_update::target(super::super::APPROVED_NATIVE_VARIANTS,super::super::BASE_HOST_SHA).unwrap(),Some(super::super::APPROVED_NATIVE_VARIANTS[5]));
        assert_eq!(super::super::native_update::target(super::super::APPROVED_NATIVE_VARIANTS,super::super::LEGACY_BASE_HOST_SHA).unwrap(),Some(super::super::APPROVED_NATIVE_VARIANTS[4]));

    }
    #[test]
    fn ordinary_admission_note_redacts_and_does_not_claim_evaluation(){
        let pin=APPROVED_PRODUCT_RUNTIME_PROFILES[0];
        let fake="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let line=capability_receipt_note_fields(pin,ProductQuality::Performance,Resolution::P1440,
            ProductFrameGeneration::ExperimentalFsr3SdkDefault2x,ProductFrameGeneration::ExperimentalFsr3SdkDefault2x,
            false,"10de:2206","0123456789abcdef",fake);
        assert!(line.starts_with("REBORN_NATIVE_PRODUCT_CAPABILITY_V1 candidate_test=false mode=Performance enum=0 render=1280x720 output=2560x1440"));
        assert!(line.contains(&format!("probe_receipt_sha256={fake}")));
        assert!(line.contains("no_dispatch=1 no_evaluation=1"));
        assert!(!line.contains("10de:2206")&&!line.contains("0123456789abcdef")&&!line.contains('\\')&&!line.contains('/'));
    }
}
