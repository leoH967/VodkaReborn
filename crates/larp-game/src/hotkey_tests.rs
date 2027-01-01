use super::*;
fn k(name:&str)->Key{Key::parse(name).unwrap().unwrap()}
fn some(name:&str)->Option<Key>{Some(k(name))}
fn all_context()->Context{Context{
    focused:true,gameplay:true,mnk_enabled:true,mouse_captured:true,vehicle_hook:true,
    pt_available:true,advisor_available:true,frame_log_registered:true,top_level_window:true,
    diagnostic_capture:true,diagnostic_passrec:true,..Context::default()
}}

#[test]
fn classic_native_defaults_are_actual_not_assumed(){
    let c=Map::defaults(Renderer::Classic);
    for (a,name) in [
        (Action::Panel,"F9"),(Action::FirstPerson,"F7"),(Action::PtToggle,"F3"),(Action::PtSplit,"F2"),
        (Action::ForceOnFoot,"F5"),(Action::CursorCapture,"F6"),(Action::VehicleAutoCenter,"F8"),
        (Action::AdvisorDismiss,"F11"),(Action::SensitivityDown,"LBracket"),(Action::SensitivityUp,"RBracket"),
        (Action::DiagnosticCapture,"F6"),(Action::DiagnosticPassRecorder,"F8"),
    ]{assert_eq!(c.key(a),some(name))}
    assert_eq!(c.key(Action::SettingsMenu),None);assert!(!Action::SettingsMenu.supported(Renderer::Classic));
    assert_eq!(c.active_actions(k("F10").vk(),&all_context()),[]);
    assert!(c.conflicts().is_empty(),"legacy diagnostic aliases are explicit, not new collisions");
    let n=Map::defaults(Renderer::Native);
    for (a,name) in [
        (Action::Panel,"F9"),(Action::SettingsMenu,"F10"),(Action::FrameLog,"F6"),(Action::VehicleAutoCenter,"F7"),
        (Action::CursorCapture,"F8"),(Action::Fullscreen,"F11"),(Action::SensitivityDown,"LBracket"),
        (Action::SensitivityUp,"RBracket"),
    ]{assert_eq!(n.key(a),some(name))}
    assert_eq!(n.key(Action::FirstPerson),None);assert_eq!(n.key(Action::PtToggle),None);assert_eq!(n.key(Action::AdvisorDismiss),None);
    assert!(n.conflicts().is_empty());
}

#[test]
fn canonical_keys_and_off_aliases(){
    assert_eq!(Key::parse("dIsAbLeD"),Ok(None));assert_eq!(Key::parse("none"),Ok(None));assert_eq!(Key::parse("off"),Ok(None));
    for (alias,name,vk) in [("f4","F4",0x73),("F24","F24",0x87),("PgDn","PageDown",0x22),("ins","Insert",0x2d),("PrtSc","PrintScreen",0x2c),("[","LBracket",0xdb)]{
        let key=k(alias);assert_eq!(key.name(),name);assert_eq!(key.vk(),vk);assert_eq!(Key::from_vk(vk),Some(key));
    }
    for invalid in ["alt","Shift","A","mouse1","F0","F25","0","0x79","ctrl+F4","Enter"]{assert!(Key::parse(invalid).is_err(),"{invalid}")}
    assert_eq!(Key::from_vk(0),None);
}

#[test]
fn preserved_retired_menu_and_legacy_panel_precedence(){
    let m=Map::migrate_legacy(Renderer::Classic,Some("F7"),Some("F7"),None).unwrap();
    assert_eq!(m.key(Action::Panel),some("F7"));assert_eq!(m.key(Action::FirstPerson),some("F7"));
    assert_eq!(m.conflicts(),[Conflict{key:k("F7"),first:Action::Panel,second:Action::FirstPerson}]);
    assert_eq!(m.active_actions(k("F7").vk(),&all_context()),[Action::Panel]);
    assert_eq!(m.active_actions(k("F10").vk(),&all_context()),[]);
    let m=Map::migrate_legacy(Renderer::Classic,Some("Off"),Some("none"),None).unwrap();
    assert_eq!(m.key(Action::Panel),None);assert_eq!(m.key(Action::FirstPerson),None);
}

#[test]
fn native_frame_log_migration_is_physical_function_key_not_number(){
    let m=Map::migrate_legacy(Renderer::Native,Some("Off"),Some("Off"),Some("F12")).unwrap();
    assert_eq!(m.key(Action::Panel),some("F9"));assert_eq!(m.key(Action::FrameLog).unwrap().vk(),0x7b);
    let m=Map::migrate_legacy(Renderer::Native,None,None,Some("off")).unwrap();
    assert_eq!(m.key(Action::FrameLog),None);
}

#[test]
fn duplicate_updates_do_not_partially_change_existing_valid_map(){
    let mut m=Map::defaults(Renderer::Native);let old=m.clone();
    let r=m.update(&[(Action::CursorCapture,None),(Action::Panel,some("F10"))],&[],false);
    assert!(matches!(r,Err(Error::Conflict{first:Action::Panel,second:Action::SettingsMenu,..})));
    assert_eq!(m,old);
    let r=m.update(&[(Action::Fullscreen,None),(Action::Fullscreen,some("F12"))],&[],false);
    assert_eq!(r,Err(Error::DuplicateEdit(Action::Fullscreen)));assert_eq!(m,old);
    // Valid two-row swap is one transaction, not an intermediate conflict.
    m.update(&[(Action::Panel,some("F10")),(Action::SettingsMenu,some("F9"))],&[],false).unwrap();
    assert_eq!(m.key(Action::Panel),some("F10"));assert_eq!(m.key(Action::SettingsMenu),some("F9"));
}

#[test]
fn new_unsupported_or_navigation_conflict_is_rejected(){
    let mut c=Map::defaults(Renderer::Classic);let old=c.clone();
    assert_eq!(c.update(&[(Action::SettingsMenu,some("F10"))],&[],false),Err(Error::Unsupported(Action::SettingsMenu)));
    assert_eq!(c,old);
    let mut n=Map::defaults(Renderer::Native);let old=n.clone();
    assert_eq!(n.update(&[(Action::SettingsMenu,some("PageUp"))],&[],false),Err(Error::InvalidMenuNavigation(k("PageUp"))));
    assert_eq!(n,old);
}

#[test]
fn known_game_binding_conflict_is_explicit_not_silently_removed(){
    let mut c=Map::defaults(Renderer::Classic);let old=c.clone();let game=[k("F12")];
    assert_eq!(c.update(&[(Action::ForceOnFoot,some("F12"))],&game,false),Err(Error::GameplayConflict{key:k("F12"),action:Action::ForceOnFoot}));
    assert_eq!(c,old);
    c.update(&[(Action::ForceOnFoot,some("F12"))],&game,true).unwrap();
    assert_eq!(game,[k("F12")],"does not rewrite title bindings");
}

#[test]
fn preset_releases_all_requested_function_keys_both_renderers(){
    for renderer in [Renderer::Classic,Renderer::Native]{
        let mut m=Map::defaults(renderer);let changed=m.free_function_keys();assert!(!changed.is_empty());
        for n in [1,2,3,4,5,6,7,8,11,12]{
            assert_eq!(m.active_actions(Key::function(n).unwrap().vk(),&all_context()),[],"F{n}");
        }
        assert_eq!(m.key(Action::Panel),some("F9"));
        assert_eq!(m.key(Action::SettingsMenu),Action::SettingsMenu.default_key(renderer));
        assert_eq!(m.key(Action::SensitivityDown),some("LBracket"));
    }
}

#[test]
fn free_preset_disables_custom_reserved_function_keys_but_preserves_other_choices(){
    let mut m=Map::defaults(Renderer::Native);
    m.update(&[(Action::Panel,some("F4")),(Action::CursorCapture,some("Insert"))],&[],false).unwrap();
    let changed=m.free_function_keys();
    assert!(changed.contains(&Action::Panel));assert!(!changed.contains(&Action::CursorCapture));
    assert_eq!(m.key(Action::Panel),None);assert_eq!(m.key(Action::CursorCapture),some("Insert"));
    assert_eq!(m.key(Action::SettingsMenu),some("F10"));
}

#[test]
fn profile_roundtrip_and_atomic_malformed_or_conflicting_load(){
    let mut m=Map::defaults(Renderer::Native);
    m.update(&[(Action::Panel,some("F14")),(Action::Fullscreen,None)],&[],false).unwrap();
    let saved=m.render();let mut copy=Map::defaults(Renderer::Native);copy.load(&saved).unwrap();assert_eq!(copy,m);
    let old=copy.clone();
    for bad in [
        saved.replace("version=1","version=8"),
        saved.replace("renderer=native","renderer=classic"),
        saved.replace("panel_key=F14","panel_key=F10"),
        saved.replace("fullscreen_key=off\n",""),
        saved.clone()+"panel_key=F15\n",
        saved.clone()+"unknown_key=F13\n",
        saved.replace("panel_key=F14","panel_key=Garbage"),
    ]{assert!(copy.load(&bad).is_err(),"{bad}");assert_eq!(copy,old)}
}

#[test]
fn legacy_shadowed_values_retained_but_can_be_resolved(){
    let mut m=Map::migrate_legacy(Renderer::Classic,Some("F7"),Some("F7"),None).unwrap();
    m.update(&[(Action::ForceOnFoot,None)],&[],false).unwrap();
    assert_eq!(m.conflicts().len(),1);
    let old=m.clone();
    assert!(m.update(&[(Action::VehicleAutoCenter,some("F7"))],&[],false).is_err());
    assert_eq!(m,old);
    m.update(&[(Action::FirstPerson,some("F13"))],&[],false).unwrap();
    assert!(m.conflicts().is_empty());
}

#[test]
fn unavailable_features_do_not_claim_physical_keys(){
    let c=Map::defaults(Renderer::Classic);
    let ctx=Context{focused:true,gameplay:true,..Context::default()};
    for a in [Action::PtToggle,Action::PtSplit,Action::ForceOnFoot,Action::CursorCapture,Action::VehicleAutoCenter,Action::AdvisorDismiss,Action::DiagnosticCapture,Action::DiagnosticPassRecorder,Action::SensitivityDown,Action::SensitivityUp]{
        assert!(!c.active_actions(c.key(a).unwrap().vk(),&ctx).contains(&a),"{a:?}")
    }
    let n=Map::defaults(Renderer::Native);
    assert_eq!(n.active_actions(k("F6").vk(),&ctx),[]);
    assert_eq!(n.active_actions(k("F11").vk(),&ctx),[]);
    assert_eq!(n.active_actions(k("F7").vk(),&ctx),[]);
    assert_eq!(n.active_actions(k("F8").vk(),&ctx),[Action::CursorCapture]);
}

#[test]
fn menu_navigation_capture_and_alt_f4_win_when_appropriate(){
    let mut n=Map::defaults(Renderer::Native);
    n.update(&[(Action::Panel,some("PageUp")),(Action::SettingsMenu,some("F4"))],&[],false).unwrap();
    let mut ctx=all_context();
    assert_eq!(n.active_actions(k("PageUp").vk(),&ctx),[Action::Panel]);
    ctx.menu_open=true;assert_eq!(n.active_actions(k("PageUp").vk(),&ctx),[]);
    assert_eq!(n.active_actions(k("F4").vk(),&ctx),[Action::SettingsMenu]);
    ctx.alt=true;assert_eq!(n.active_actions(k("F4").vk(),&ctx),[]);
    ctx.alt=false;ctx.capturing=true;assert_eq!(n.active_actions(k("F4").vk(),&ctx),[]);
    ctx.capturing=false;ctx.focused=false;assert_eq!(n.active_actions(k("F4").vk(),&ctx),[]);
}

#[test]
fn exact_routes_and_legacy_diagnostics_aliases(){
    let mut c=Map::defaults(Renderer::Classic);let ctx=all_context();
    assert_eq!(c.active_on_route(k("F6").vk(),&ctx,Route::Window),[Action::CursorCapture]);
    assert_eq!(c.active_on_route(k("F6").vk(),&ctx,Route::Poll),[Action::DiagnosticCapture]);
    assert_eq!(c.active_on_route(k("F2").vk(),&ctx,Route::Render),[Action::PtSplit]);
    assert_eq!(c.active_on_route(k("F2").vk(),&ctx,Route::Poll),[]);
    c.free_function_keys();assert_eq!(c.active_actions(k("F6").vk(),&ctx),[]);
    let n=Map::defaults(Renderer::Native);
    assert_eq!(n.active_on_route(k("F9").vk(),&ctx,Route::Window),[Action::Panel]);
    assert_eq!(n.active_on_route(k("F9").vk(),&ctx,Route::Poll),[]);
}

#[test]
fn window_press_repeat_release_and_disable_preserve_full_press_ownership(){
    let mut n=Map::defaults(Renderer::Native);let ctx=all_context();
    let mut route=WindowPressRouter::default();let f11=k("F11").vk();
    let first=route.event(f11,true,false,&n,&ctx,|_|true);
    assert_eq!(first,WindowResult{fired:vec![Action::Fullscreen],consume:true});
    assert!(route.was_taken(f11));
    assert_eq!(route.event(f11,true,true,&n,&ctx,|_|panic!("repeat must not fire")),WindowResult{fired:vec![],consume:true});
    n.update(&[(Action::Fullscreen,None)],&[],false).unwrap();
    assert!(route.event(f11,false,false,&n,&ctx,|_|panic!()).consume,"retire previous taken press");
    assert!(!route.was_taken(f11));
    assert!(!route.event(f11,true,false,&n,&ctx,|_|panic!("disabled")).consume);
    assert!(!route.event(f11,false,false,&n,&ctx,|_|panic!()).consume);
    n.update(&[(Action::Fullscreen,some("F12"))],&[],false).unwrap();
    assert_eq!(route.event(k("F12").vk(),true,false,&n,&ctx,|_|true).fired,[Action::Fullscreen]);
}

#[test]
fn window_seed_and_remap_capture_do_not_treat_held_key_as_new_press(){
    let n=Map::defaults(Renderer::Native);let mut ctx=all_context();let mut route=WindowPressRouter::default();let f9=k("F9").vk();
    route.seed(&[f9]);assert!(!route.event(f9,true,false,&n,&ctx,|_|panic!()).consume);
    route.event(f9,false,false,&n,&ctx,|_|panic!());
    ctx.capturing=true;assert!(!route.event(f9,true,false,&n,&ctx,|_|panic!()).consume);
    ctx.capturing=false;assert!(!route.event(f9,true,false,&n,&ctx,|_|panic!()).consume);
    route.event(f9,false,false,&n,&ctx,|_|panic!());
    assert!(route.event(f9,true,false,&n,&ctx,|_|true).consume);
    route.seed(&[]);assert!(!route.was_taken(f9),"release while inactive clears mute");
}

#[test]
fn poll_advisor_consumes_only_if_action_actually_fired_and_never_on_repeat(){
    let c=Map::defaults(Renderer::Classic);let ctx=all_context();let mut router=PressRouter::default();let f11=k("F11").vk();
    router.sample(&[],&c,&ctx,Route::Poll,|_|panic!());
    assert_eq!(router.sample(&[f11],&c,&ctx,Route::Poll,|a|{assert_eq!(a,Action::AdvisorDismiss);false}),PollResult::default());
    assert_eq!(router.sample(&[f11],&c,&ctx,Route::Poll,|_|panic!()),PollResult::default());
    router.sample(&[],&c,&ctx,Route::Poll,|_|panic!());
    assert_eq!(router.sample(&[f11],&c,&ctx,Route::Poll,|_|true),PollResult{fired:vec![Action::AdvisorDismiss],blocked:vec![f11]});
    assert_eq!(router.sample(&[f11],&c,&ctx,Route::Poll,|_|panic!()),PollResult{fired:vec![],blocked:vec![f11]});
    router.sample(&[],&c,&ctx,Route::Poll,|_|panic!());assert!(!router.was_taken(f11));
}

#[test]
fn poll_remapping_a_held_passthrough_key_waits_for_release_and_focus_regain(){
    let mut c=Map::defaults(Renderer::Classic);let mut ctx=all_context();let mut r=PressRouter::default();let f13=k("F13").vk();
    r.sample(&[],&c,&ctx,Route::Poll,|_|panic!());r.sample(&[f13],&c,&ctx,Route::Poll,|_|panic!());
    c.update(&[(Action::Panel,some("F13"))],&[],false).unwrap();
    assert_eq!(r.sample(&[f13],&c,&ctx,Route::Poll,|_|panic!()),PollResult::default());
    r.sample(&[],&c,&ctx,Route::Poll,|_|panic!());ctx.focused=false;
    r.sample(&[],&c,&ctx,Route::Poll,|_|panic!());ctx.focused=true;
    assert_eq!(r.sample(&[f13],&c,&ctx,Route::Poll,|_|panic!()),PollResult::default());
    r.sample(&[],&c,&ctx,Route::Poll,|_|panic!());
    assert_eq!(r.sample(&[f13],&c,&ctx,Route::Poll,|_|true).fired,[Action::Panel]);
}

#[test]
fn path_tracing_disabled_or_moved_is_no_longer_reserved_at_old_key(){
    let mut c=Map::defaults(Renderer::Classic);let ctx=all_context();
    c.update(&[(Action::PtSplit,None),(Action::PtToggle,some("F14"))],&[],false).unwrap();
    assert_eq!(c.active_on_route(k("F2").vk(),&ctx,Route::Render),[]);
    assert_eq!(c.active_on_route(k("F3").vk(),&ctx,Route::Render),[]);
    assert_eq!(c.active_on_route(k("F14").vk(),&ctx,Route::Render),[Action::PtToggle]);
}
