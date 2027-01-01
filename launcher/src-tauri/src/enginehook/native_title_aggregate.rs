//! Normal Native startup aggregate binding. The static table is emitted by the
//! exact marked host's real Settings/Knob/Profile source, not guessed/copied
//! from Classic. Empty/unmatched catalog = no writable capability.
use super::{SelectedNativeRuntime,parse_settings,setting_body,valid_review_sha};
use anyhow::{Context,Result,ensure};
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};
use std::sync::OnceLock;
const DATA:&str=include_str!("native_title_aggregate_catalog.json");
const META:&str=include_str!("native_title_knob_meta.json");
pub(super) const MAX_AGGREGATE_EDITS:usize=16;
pub(super) const MAX_TITLE_EDITS:usize=81;
pub(super) const MAX_EDITS:usize=MAX_AGGREGATE_EDITS+MAX_TITLE_EDITS;
const EXPECTED_KEYS:[&str;81]=["ambient_lighting","sun_cascades","global_illumination","hair","lighting","local_light_maps","planar_reflections","particles","reflections","taa","tessellation","decals","particle_lighting","terrain","trees","imposters","volumetrics_lighting","volumetrics_raymarch","water_lighting","water_simulation","water_tessellation","rt_structure","rt_sun","alpha_transmission","hair_simulation","texture_streaming","grass_sun_occlusion","draw_distance","texture_distance","small_cull","texture_upgrades","vehicle_detail_bias","screen_space_sun","height_map_sun","tinted_alpha_occlusion","particle_occlusion","tree_tessellation","variable_rate_shading","title_upscaler_level","skin_scattering","damage_models","decoration_size","deep_surface","hair_memory","motion_blur","motion_blur_limit","motion_blur_strength","rt_local","rt_far_lights","see_through_shadows","soft_shadows","sharpening","vehicle_textures","hd_vehicles","fog_full_size","water_reflection_width","water_reflection_height","water_waves","weapon_textures","time_cycle","mip_bias","texture_distance_near","texture_distance_medium","texture_distance_low","texture_distance_buildings","texture_distance_objects","texture_distance_hd","texture_distance_orphan_hd","texture_distance_lod","texture_distance_slod1","texture_distance_slod2","texture_distance_slod3","texture_distance_slod4","lens_flare_size","triple_buffering","ai_time_slices","physics","fur","people_prop_textures","rt_moving_things","scene_scale"];
const EXPECTED_PRESET_MEMBERS:[&str;24]=["ambient_lighting","sun_cascades","global_illumination","hair","lighting","local_light_maps","planar_reflections","particles","reflections","tessellation","decals","particle_lighting","terrain","trees","imposters","volumetrics_lighting","volumetrics_raymarch","water_lighting","water_simulation","rt_structure","alpha_transmission","hair_simulation","texture_streaming","grass_sun_occlusion"];
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="kebab-case")]
pub(crate) enum ConsoleProfile{SeriesS,SeriesX,Ps5,Ps5Pro}
impl ConsoleProfile{
    const ALL:[Self;4]=[Self::SeriesS,Self::SeriesX,Self::Ps5,Self::Ps5Pro];
    fn key(self)->&'static str{match self{Self::SeriesS=>"series-s",Self::SeriesX=>"series-x",Self::Ps5=>"ps5",Self::Ps5Pro=>"ps5-pro"}}
    fn parse(v:&str)->Option<Self>{Self::ALL.into_iter().find(|p|p.key()==v)}
    fn index(self)->usize{self as usize}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(rename_all="kebab-case")]
pub(crate) enum GraphicsPreset{Title,Low,Medium,High,Ultra}
impl GraphicsPreset{
    const ALL:[Self;5]=[Self::Title,Self::Low,Self::Medium,Self::High,Self::Ultra];
    fn index(self)->usize{self as usize}
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct KnobEdit{key:String,choice:String}
#[derive(Clone,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(tag="kind",content="value",rename_all="kebab-case",deny_unknown_fields)]
pub(crate) enum Edit{ConsoleProfile(ConsoleProfile),GraphicsPreset(GraphicsPreset),TitleKnob(KnobEdit)}
/// Individual keys are canonical tokens from the exact reviewed host catalog,
/// never free-form INI keys or arbitrary numeric bits. One direct edit per key.
pub(super) fn validate_edits(edits:&[Edit])->Result<()>{
    ensure!(edits.len()<=MAX_EDITS&&edits.iter().filter(|e|!matches!(e,Edit::TitleKnob(_))).count()<=MAX_AGGREGATE_EDITS,"Native title edit sequence is too long");
    let mut seen=BTreeSet::new();
    for edit in edits{if let Edit::TitleKnob(e)=edit{ensure!(EXPECTED_KEYS.contains(&e.key.as_str())&&token(&e.choice)&&seen.insert(e.key.as_str()),"Invalid or repeated Native title edit");}}
    Ok(())
}
#[derive(Clone,Debug,PartialEq,Eq,Serialize)]
#[serde(rename_all="camelCase")]
pub(super) struct Readback{console_profile:Option<ConsoleProfile>,graphics_preset:Option<GraphicsPreset>,title_values:BTreeMap<String,String>}
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub(super) struct View{pub(super) saved:Readback,pub(super) preview:Option<Readback>,pub(super) console_profiles:Vec<ConsoleProfile>,pub(super) title_knobs:Vec<KnobView>}
#[derive(Debug,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Metadata{schema:u8,knobs_source_sha256:String,ownership_source_sha256:String,rows:Vec<MetaRow>}
#[derive(Debug,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct MetaRow{key:String,group:String,section:String,applies_in_game:String,source_group:String,risk_expected:bool,hardware_dependent:bool,values:Vec<String>}
fn metadata()->Result<&'static Metadata>{
    static REVIEW:OnceLock<Result<Metadata,String>>=OnceLock::new();
    REVIEW.get_or_init(||serde_json::from_str(META).map_err(|e|e.to_string())).as_ref().map_err(|e|anyhow::anyhow!("Invalid Native title display metadata: {e}"))
}
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
struct KnobChoiceView{key:String,label:String,writable:bool}
#[derive(Clone,Debug,Serialize)]
#[serde(rename_all="camelCase")]
pub(super) struct KnobView{key:String,label:String,group:String,section:String,applies_in_game:String,about:String,risk:Option<String>,hardware_dependent:bool,choices:Vec<KnobChoiceView>}
#[derive(Debug,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Choice{key:String,bits:u32,label:String}
#[derive(Debug,Deserialize)]
#[serde(rename_all="kebab-case")]
enum Kind{Level,LevelHigh,Switch,Choices}
#[derive(Debug,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
struct Row{key:String,kind:Kind,shipped:Option<u32>,own:Option<u32>,noted_default:Option<u32>,choices:Vec<Choice>,profiles:[String;4],presets:[String;5],source_group:String,applies_in_game:String,label:String,about:String,risk:Option<String>}
impl Row{
    fn choice(&self,raw:&str)->Result<&str>{
        if raw=="title"{return Ok("title")}
        if matches!(self.kind,Kind::LevelHigh)&&raw.eq_ignore_ascii_case("ultra"){return Ok("high")}
        self.choices.iter().find(|c|c.key.eq_ignore_ascii_case(raw)||c.label.eq_ignore_ascii_case(raw)).map(|c|c.key.as_str()).with_context(||format!("Native title.{} has an unknown saved choice; preserved",self.key))
    }
    fn effective(&self,key:&str)->Option<u32>{if key=="title"{self.shipped.or(self.own).or(self.noted_default)}else{self.choices.iter().find(|c|c.key==key).map(|c|c.bits)}}
    fn ini_key(&self)->String{format!("title.{}",self.key)}
    fn valid_action(&self,key:&str)->bool{matches!(key,"-"|"title")||self.choices.iter().any(|c|c.key==key)}
    fn preset_member(&self)->bool{self.presets[0]=="title"}
    fn direct_choice(&self,key:&str)->bool{
        // Do not infer a hardware capability from static source or GPU name.
        // VRS may be left to the title or explicitly switched to its own
        // verified off value. Positive hardware-dependent VRS waits for proof.
        (key=="title"||self.choices.iter().any(|c|c.key==key))&&
        (self.key!="variable_rate_shading"||key=="title"||self.own.is_some()&&self.effective(key)==self.own)
    }
    fn view(&self,meta:&MetaRow)->KnobView{
        let mut choices=vec![KnobChoiceView{key:"title".into(),label:"Title default".into(),writable:self.direct_choice("title")}];
        choices.extend(self.choices.iter().map(|c|KnobChoiceView{key:c.key.clone(),label:c.label.clone(),writable:self.direct_choice(&c.key)}));
        KnobView{key:self.key.clone(),label:self.label.clone(),group:meta.group.clone(),section:meta.section.clone(),applies_in_game:self.applies_in_game.clone(),about:self.about.clone(),risk:self.risk.clone(),hardware_dependent:meta.hardware_dependent,choices}
    }
}
#[derive(Debug,Deserialize)]
#[serde(rename_all="camelCase",deny_unknown_fields)]
pub(super) struct Catalog{schema:u8,host_sha256:String,source_commit:String,source_tree:String,export_sha256:String,rows:Vec<Row>}
fn digest(v:&str,n:usize)->bool{v.len()==n&&v.bytes().all(|b|b.is_ascii_hexdigit())}
fn safe_caption(v:&str,max:usize)->bool{!v.is_empty()&&v.len()<=max&&!v.chars().any(char::is_control)}
fn token(s:&str)->bool{!s.is_empty()&&s.len()<=64&&s.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b"+./_-".contains(&b))}
impl Catalog{
    fn validate(&self)->Result<()>{
        ensure!(self.schema==2&&valid_review_sha(&self.host_sha256)&&digest(&self.source_commit,40)&&digest(&self.source_tree,40)&&valid_review_sha(&self.export_sha256),"Native title catalog identity incomplete");
        ensure!(self.rows.iter().map(|r|r.key.as_str()).eq(EXPECTED_KEYS)&&self.rows.iter().filter(|r|r.preset_member()).map(|r|r.key.as_str()).eq(EXPECTED_PRESET_MEMBERS),"Native title catalog reviewed inventory differs");
        let meta=metadata()?;
        ensure!(meta.schema==1&&meta.knobs_source_sha256=="b5c78a69d698ad3263a527985e78729d084b9f9711fc0159dd21b872b00d629c"&&meta.ownership_source_sha256=="3c11872ef4db5191d4a441e4e11c3722c2645c0ae83605cbc224c29f5cca110d"&&meta.rows.iter().map(|r|r.key.as_str()).eq(EXPECTED_KEYS),"Native display metadata does not match reviewed source");
        for (row,info) in self.rows.iter().zip(&meta.rows){
            ensure!(info.values.iter().map(String::as_str).eq(std::iter::once("title").chain(row.choices.iter().map(|c|c.key.as_str())))&&matches!(info.section.as_str(),"graphics"|"advanced")&&info.applies_in_game==row.applies_in_game&&info.source_group==row.source_group&&info.risk_expected==row.risk.is_some()&&matches!(row.applies_in_game.as_str(),"Now"|"TitleReset"|"NextLaunch")&&info.hardware_dependent==(row.key=="variable_rate_shading")&&safe_caption(&row.label,160)&&safe_caption(&row.about,256)&&row.risk.as_deref().is_none_or(|v|safe_caption(v,256)),"Native title {} metadata and actual host choices differ",row.key);
        }
        ensure!(self.rows.iter().find(|r|r.key=="variable_rate_shading").is_some_and(|r|r.own==Some(0)),"Native variable rate shading default differs");
        let mut keys=BTreeSet::new();
        for row in &self.rows{
            ensure!(token(&row.key)&&keys.insert(row.key.as_str())&&!row.choices.is_empty()&&row.choices.len()<=32,"Invalid or duplicate Native title catalog row");
            let mut choices=BTreeSet::new();let mut bits=BTreeSet::new();
            for choice in &row.choices{ensure!(token(&choice.key)&&choices.insert(choice.key.as_str())&&bits.insert(choice.bits)&&choice.key!="title"&&!choice.label.chars().any(char::is_control),"Invalid or duplicate Native title choice");}
            ensure!(row.profiles.iter().chain(row.presets.iter()).all(|v|row.valid_action(v)),"Unknown Native title catalog action");
            ensure!(if row.preset_member(){row.presets.iter().all(|v|v!="-")}else{row.presets.iter().all(|v|v=="-")},"Incomplete Native Graphics preset row");
        }
        Ok(())
    }
    pub(super) fn for_runtime(selected:&SelectedNativeRuntime)->Option<&'static Self>{
        static CATALOG:OnceLock<Option<Catalog>>=OnceLock::new();
        let catalog=CATALOG.get_or_init(||serde_json::from_str::<Catalog>(DATA).ok().filter(|c|c.validate().is_ok())).as_ref()?;
        let v=selected.variant?;
        catalog.matches_reviewed_runtime(&v).then_some(catalog)
    }
    fn matches_reviewed_runtime(&self,v:&super::ApprovedNativeVariant)->bool{
        if v.commit==self.source_commit&&v.source_tree==self.source_tree&&v.sha256.eq_ignore_ascii_case(&self.host_sha256){return true}
        // Exact release-host compatibility, not a wildcard for future builds.
        // All 49 source files in the settings crate and deterministic export
        // were compared against the originally exported 9afa824 source.
        // Both published normal/legacy runtime packages have the same exact
        // host triplets. Reuse only this original catalog and reviewed pins.
        if self.source_commit!="9afa82467e806088e21e421717e21dff2c267bbc"||
            self.source_tree!="0f5a9537c07a05100e47c2d98a5e72bbd76b21d5"||
            self.host_sha256!="d9b5fa98c57bb30e616b1933ffbb102342eab8fe31854e9b9af721d1e6355a45"||
            self.export_sha256!="d205872f82e6bfaf0775bc0a664e527a927a14a942a4402f0d4dcb502784160f"||v.managed.is_none(){return false}
        matches!((v.commit,v.source_tree,v.sha256),
            ("64b53a15a6392dd96647462e36df0f42a77ac287","4c462e01065ed0254e10acbe42d20b5178ce9e78","64c40941e5a883c4a3e72c602028c8c87669c7b52cd496726557880acd25fccd")|
            ("ebb480437154af57d11ab709cf7ec220810f25f3","714cd22a448583036b651d1c7fd59f74fd04f1fc","e5d2bbef41149913cee1c086f60899a50922ed83d8bbaa80d666e27ab1dd8ca8"))
    }
    fn console_profiles(&self)->Vec<ConsoleProfile>{
        // The Native live menu consults actual hardware before VRS edits. A
        // console whose static row requests a non-own VRS value is not offered
        // by this launcher binding without that independent card capability.
        ConsoleProfile::ALL.into_iter().filter(|p|self.rows.iter().find(|r|r.key=="variable_rate_shading").is_some_and(|r|{
            let key=&r.profiles[p.index()]; key!="-"&&r.effective(key)==r.own
        })).collect()
    }
    pub(super) fn read(&self,text:&str)->Result<Readback>{
        let map=parse_settings(text)?;
        let chosen=match map.get("console_profile").copied().unwrap_or("none"){"none"=>None,v=>Some(ConsoleProfile::parse(v).context("Native saved console profile annotation is unknown")?)};
        let values:Vec<_>=self.rows.iter().map(|r|r.choice(map.get(r.ini_key().as_str()).copied().unwrap_or("title"))).collect::<Result<_>>()?;
        let same=|p:ConsoleProfile|self.rows.iter().zip(&values).all(|(r,saved)|{let asked=&r.profiles[p.index()];asked=="-"||r.effective(saved)==r.effective(asked)});
        let console_profile=chosen.into_iter().chain([ConsoleProfile::SeriesX]).chain(ConsoleProfile::ALL).find(|p|same(*p));
        let graphics_preset=GraphicsPreset::ALL.into_iter().find(|p|self.rows.iter().zip(&values).filter(|(r,_)|r.preset_member()).all(|(r,saved)|r.presets[p.index()]==*saved));
        let title_values=self.rows.iter().zip(values).map(|(r,value)|(r.key.clone(),value.to_owned())).collect();
        Ok(Readback{console_profile,graphics_preset,title_values})
    }
    pub(super) fn view(&self,text:&str)->Result<View>{
        let meta=metadata()?;
        let title_knobs=self.rows.iter().zip(&meta.rows).map(|(row,info)|row.view(info)).collect();
        Ok(View{saved:self.read(text)?,preview:None,console_profiles:self.console_profiles(),title_knobs})
    }
    pub(super) fn apply(&self,text:&str,edits:&[Edit])->Result<String>{
        self.read(text)?;
        ensure!(!edits.is_empty(),"Native title edit sequence is empty");
        validate_edits(edits)?;
        let mut changes=BTreeMap::new();
        for edit in edits{
            match edit{
                Edit::ConsoleProfile(p)=>{
                    let p=*p;
                    ensure!(self.console_profiles().contains(&p),"Native console profile is not offered for this verified catalog");
                    changes.insert("console_profile".to_owned(),p.key().to_owned());
                    for row in &self.rows{let value=&row.profiles[p.index()];if value!="-"{changes.insert(row.ini_key(),value.clone());}}
                }
                Edit::GraphicsPreset(p)=>for row in self.rows.iter().filter(|r|r.preset_member()){
                    changes.insert(row.ini_key(),row.presets[p.index()].clone());
                },
                Edit::TitleKnob(edit)=>{
                    let row=self.rows.iter().find(|r|r.key==edit.key).context("Title knob is not in the exact Native catalog")?;
                    ensure!(row.direct_choice(&edit.choice),"Native title.{} choice is not offered by the exact runtime catalog",row.key);
                    changes.insert(row.ini_key(),edit.choice.clone());
                },
            }
        }
        // The normal exact revision/owned writer still owns actual persistence.
        // Preserve every unrelated line, BOM, line ending, and inline comment.
        let bom=text.starts_with('\u{feff}');let source=text.strip_prefix('\u{feff}').unwrap_or(text);let mut out=String::new();if bom{out.push('\u{feff}');}
        let line_end=if source.contains("\r\n"){"\r\n"}else{"\n"};
        for line in source.split_inclusive('\n'){
            let body=line.strip_suffix("\r\n").or_else(||line.strip_suffix('\n')).unwrap_or(line);
            let ending=&line[body.len()..];let content=setting_body(body);
            if let Some((key,_))=content.split_once('=')&&let Some(value)=changes.remove(key.trim()){
                out.push_str(key.trim());out.push_str(" = ");out.push_str(&value);
                let suffix=&body[content.len()..];if !suffix.is_empty(){out.push(' ');out.push_str(suffix);}out.push_str(ending);
            }else{out.push_str(line);}
        }
        for (key,value) in changes{if !out.is_empty()&&!out.ends_with('\n')&&out!="\u{feff}"{out.push_str(line_end)}out.push_str(&key);out.push_str(" = ");out.push_str(&value);out.push_str(line_end);}
        self.read(&out)?;Ok(out)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn choice(key:&str,bits:u32)->Choice{Choice{key:key.into(),bits,label:key.into()}}
    fn fixture()->Catalog{
        // Small synthetic test-only model; never a real profile catalog or pin.
        let ordinary=Row{key:"ambient_lighting".into(),kind:Kind::Level,shipped:Some(2),own:None,noted_default:None,
            choices:["low","medium","high","ultra"].into_iter().enumerate().map(|(i,k)|choice(k,i as u32)).collect(),
            profiles:["low","high","medium","ultra"].map(str::to_owned),presets:["title","low","medium","high","ultra"].map(str::to_owned),source_group:"Light".into(),applies_in_game:"TitleReset".into(),label:"Ambient lighting".into(),about:"Synthetic".into(),risk:None};
        let vrs=Row{key:"variable_rate_shading".into(),kind:Kind::Switch,shipped:Some(0),own:Some(0),noted_default:None,
            choices:vec![choice("off",0),choice("on",1)],profiles:["off","title","off","on"].map(str::to_owned),presets:["-";5].map(str::to_owned),source_group:"Gpu".into(),applies_in_game:"NextLaunch".into(),label:"Variable rate shading".into(),about:"Synthetic".into(),risk:Some("Synthetic".into())};
        Catalog{schema:2,host_sha256:String::new(),source_commit:String::new(),source_tree:String::new(),export_sha256:String::new(),rows:vec![ordinary,vrs]}
    }
    #[test]fn saved_effective_console_not_annotation(){let c=fixture();let r=c.read("console_profile = series-s\n").unwrap();assert_eq!(r.console_profile,Some(ConsoleProfile::SeriesX));assert_eq!(r.graphics_preset,Some(GraphicsPreset::Title));}
    #[test]fn preserves_unrelated_and_orders_aggregate_ops(){let c=fixture();let old="\u{feff}# Keep\r\nfsr4_dll_dir = \"C:/owned/sr\"\r\nrender_scale = 50\r\nunknown = keep # note\r\ntitle.ambient_lighting = title # old\r\n";
        let next=c.apply(old,&[Edit::ConsoleProfile(ConsoleProfile::SeriesS),Edit::GraphicsPreset(GraphicsPreset::High)]).unwrap();
        assert!(next.starts_with("\u{feff}# Keep\r\nfsr4_dll_dir = \"C:/owned/sr\"\r\nrender_scale = 50\r\nunknown = keep # note\r\n"));assert!(next.contains("title.ambient_lighting = high # old\r\n"));
        let r=c.read(&next).unwrap();assert_eq!(r.console_profile,Some(ConsoleProfile::SeriesX));assert_eq!(r.graphics_preset,Some(GraphicsPreset::High));
        let next=c.apply(&next,&[Edit::ConsoleProfile(ConsoleProfile::SeriesS)]).unwrap();assert_eq!(c.read(&next).unwrap().console_profile,Some(ConsoleProfile::SeriesS));}
    #[test]fn unsafe_vrs_console_is_not_offered_or_writable(){let c=fixture();assert!(!c.console_profiles().contains(&ConsoleProfile::Ps5Pro));assert!(c.apply("",&[Edit::ConsoleProfile(ConsoleProfile::Ps5Pro)]).is_err());}
    #[test]fn invalid_existing_choice_or_duplicate_never_rewritten(){let c=fixture();assert!(c.apply("title.ambient_lighting = invalid\n",&[Edit::GraphicsPreset(GraphicsPreset::High)]).is_err());assert!(c.apply("title.ambient_lighting = high\ntitle.ambient_lighting = low\n",&[Edit::GraphicsPreset(GraphicsPreset::High)]).is_err());}
    fn direct(key:&str,choice:&str)->Edit{Edit::TitleKnob(KnobEdit{key:key.into(),choice:choice.into()})}
    #[test]fn typed_title_choice_preserves_provider_and_unrelated_members(){let c=fixture();let old="render_scale = 50\nfsr4_dll_dir = owned\n# keep\n";
        let next=c.apply(old,&[Edit::GraphicsPreset(GraphicsPreset::High),direct("ambient_lighting","low")]).unwrap();
        assert!(next.starts_with(old));let r=c.read(&next).unwrap();assert_eq!(r.title_values.get("ambient_lighting").map(String::as_str),Some("low"));
        assert_eq!(r.graphics_preset,Some(GraphicsPreset::Low));
        assert_eq!(c.read(&c.apply(&next,&[direct("ambient_lighting","title")]).unwrap()).unwrap().title_values["ambient_lighting"],"title");
    }
    #[test]fn invalid_duplicate_unsupported_and_unproved_vrs_choices_refuse(){let c=fixture();
        for edits in [vec![direct("ambient_lighting","unexpected")],vec![direct("ambient_lighting","LOW")],vec![direct("unknown","low")],vec![direct("ambient_lighting","low"),direct("ambient_lighting","high")],vec![direct("variable_rate_shading","on")]]{assert!(c.apply("",&edits).is_err());}
        assert!(c.apply("",&[direct("variable_rate_shading","off")]).is_ok());
    }
    #[test]fn reviewed_public_hosts_restore_full_settings_without_wildcard_approval(){
        let catalog:Catalog=serde_json::from_str(DATA).unwrap();
        catalog.validate().unwrap();
        assert_eq!(catalog.rows.len(),81);
        for &v in super::super::APPROVED_NATIVE_VARIANTS{
            let selected=SelectedNativeRuntime{path:std::path::PathBuf::from("synthetic-selected-path"),variant:Some(v)};
            let c=Catalog::for_runtime(&selected).expect("Current/previous exact published Native host must offer reviewed settings");
            let view=c.view("render_scale = 50\nfsr4_dll_dir = \"D:/Native/local-providers/owned/sr\"\n").unwrap();
            assert_eq!(view.title_knobs.len(),81);
            assert_eq!(c.rows.iter().filter(|r|r.preset_member()).count(),24);
            let changed=c.apply("render_scale = 50\nfsr4_dll_dir = \"D:/Native/local-providers/owned/sr\"\n",&[direct("ambient_lighting","low")]).unwrap();
            assert!(changed.contains("fsr4_dll_dir = \"D:/Native/local-providers/owned/sr\""));
            assert_eq!(c.read(&changed).unwrap().title_values["ambient_lighting"],"low");
            for invalid in [super::super::ApprovedNativeVariant{sha256:"unknown",..v},super::super::ApprovedNativeVariant{commit:"unknown",..v},super::super::ApprovedNativeVariant{source_tree:"unknown",..v},super::super::ApprovedNativeVariant{managed:None,..v}]{
                assert!(Catalog::for_runtime(&SelectedNativeRuntime{path:selected.path.clone(),variant:Some(invalid)}).is_none());
            }
        }
        assert!(Catalog::for_runtime(&SelectedNativeRuntime{path:std::path::PathBuf::new(),variant:None}).is_none());
    }
    #[test]fn inactive_catalog_and_synthetic_fixture_cannot_be_an_approval(){assert!(fixture().validate().is_err());let c:Catalog=serde_json::from_str(DATA).unwrap();if c.host_sha256.is_empty(){assert!(c.validate().is_err());}}
}
