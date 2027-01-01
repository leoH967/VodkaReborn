# Native pause settings on Windows

The Windows preview includes the VISE core, input adapter and a Reborn settings plugin.
The core reads the same settings catalog as F10. Open Pause → Vodka Reborn.
Leave the bundled plugin enabled. To use the optional overlay, enable Settings → Launcher → Behavior → F10 settings overlay before launching.
The stock game Settings page has its own controls. Restart-only changes take effect at the next launch.
Changing an option that affects visibility refreshes the current tab in place.
The plugin registers all rows, then asks the core which rows to hide before opening
the page. Later updates apply together on the next Settings UI tick.
The menu uses lists for bindings. Its Restore Defaults values reflect the page-opening snapshot.
Use F10 for raw key capture, read-only diagnostics and reset operations that require confirmation.

## Building the runtime

From a Windows x64 Visual Studio developer shell with CMake, Ninja and Git, clone
[VISE](https://github.com/letilav0/vise) into target/vise-ui-ref and check out
f7af7c8d46e415b46e5e8013a2dcfb96a3d71090 (v1.2.2). From the Reborn checkout run
the staging build.

    .\native-menu\build.ps1 -Destination target/menu-stage

Use a fresh staging folder. For an offline build, pass -ImGuiSource with an
existing ImGui v1.91.6 source directory. The bundled runtime is built under the
MIT license. Stage the core, adapter, and settings ASI together beside the
matching Reborn executable in a fresh distribution folder.

The Reborn patch adds a batch visibility API for settings catalog rules and
keeps VISE 1.2.2's native controller-row dependencies. Reborn's two callbacks
follow the official Game UI table. The core DLL also handles the earlier
private table when the bundled reborn-settings.asi requests its legacy size.


### VISE 1.2.2 port validation

The exact source pin above is the live annotated v1.2.2 tag's commit
(tag object a11f07a40a2652c556c5494fb75be9b0d9b689a3). The earlier release-prep
commit 2cf1cce was superseded by the same release's final Windows-guard fix
for Linux compilation. The pinned checkout's original VISE 1.2.1 predecessor
add83ec was not modified. The existing Reborn overlay is byte-for-byte
unchanged: all 40 hunks applied and reversed cleanly against v1.2.2 source.
Source application and isolated Release output are verified: all 19 selected upstream CTest cases and four Reborn fixtures passed. The core and XInput DLL version resources report 1.2.2; checked host, adapter and ASI exports retain the required compatibility. Actual in-game menu behavior remains a separate validation step.

Keep the package scope unchanged: only VISE core, XInput adapter and the
Reborn settings ASI with existing profiles, MIT license and vise.ini. The
upstream bundled-secondary pause flag must not move Vodka Reborn or Exit
game; these entries explicitly retain TOP_LEVEL and local icon indices 7/6.
Do not import new VISE menu/trainer, VFS, textures, Luau, Manager, Studio,
installer or release-binary packages by this upgrade. Their new capabilities
are not part of the Reborn runtime merely because the upstream release has
them. Core UI picture retirement, phone focus, hook chaining, thread
suspension and Win32 version-resource changes are relevant to the shipped
core/adapter, but not yet measured. Keep the existing Classic script guard,
profiles, ASI compatibility and native menu behavior.

When a separate build window is available, use a fresh output directory
with the exact upstream source pin and existing offline ImGui source; do not
overwrite the prior tested 1.2.1 stage. Build the core, XInput adapter and
custom ASI as above, then verify version metadata on both VISE DLLs
(ProductName VISE and FileVersion 1.2.2), actual export names/ordinals,
the custom ASI init/shutdown and the Reborn host pause exports. The custom
ASI retains its own Reborn version, not an invented VISE file version.

In addition to the existing Reborn test-tabs, test-edits and test-visibility
fixtures, configure the isolated source with VISE_BUILD_HOSTS=ON and
BUILD_TESTING=ON, then build the actual offline core tests/host targets.
Run the CTest cases vise.offline.core.pause_menu_abi, game_ui, handset_frames,
map_sprite_variants, entry_hook, inline_hook, plugin_hook, early_hook,
near_hook, callback_drain, shutdown, save_blob, and vise.core.hook_chaining,
picture_retirement, font_archive. Preserve the tests covering official and
legacy Game UI prefix layouts, visibility batch/teardown, 16 tabs, 30 rows per
tab and local icons. Re-test legacy BUNDLED vs explicit TOP_LEVEL behavior
and rejection of combined flags. Do not call unapproved plugins or alter
save files to make a fixture pass. After normal isolated build and offline
tests, do the actual in-game menu smoke listed below using a reversible
staged install and matched baseline. A later test result must distinguish
the core runtime from optional VFS/texture plugins that are not shipped.

Official release source:
https://github.com/letilav0/VISE/releases/tag/v1.2.2
https://github.com/letilav0/VISE/compare/add83ec4e47a6b3587b64420a4822de003b539fc...f7af7c8d46e415b46e5e8013a2dcfb96a3d71090

## Local verification

From a Windows x64 Visual Studio developer shell, check native tab registration without starting the game.

```powershell
cl /nologo /std:c++20 /EHsc /MT /I target\vise-ui-ref\sdk\include /I target\vise-ui-ref\core\include native-menu\test-tabs.cpp /Fo:target\test-tabs.obj /link /OUT:target\test-tabs.exe /IMPLIB:target\test-tabs.lib
.\target\test-tabs.exe
cl /nologo /std:c++20 /EHsc /MT /I target\vise-ui-ref\sdk\include /I target\vise-ui-ref\core\include native-menu\test-edits.cpp /Fo:target\test-edits.obj /link /OUT:target\test-edits.exe /IMPLIB:target\test-edits.lib
.\target\test-edits.exe
```

After building the VISE runtime, test its visibility changes against the static library.
This uses isolated settings rows and does not launch the game.

```powershell
cl /nologo /std:c++20 /EHsc /MD /I target\vise-ui-ref\sdk\include /I target\vise-ui-ref\core\include /I target\vise-ui-ref\compat\common /I target\vise-ui-ref\compat\scripthookvi\include native-menu\test-visibility.cpp /Fo:target\test-visibility.obj `
    /link /OUT:target\test-visibility.exe /LIBPATH:target\vise-native\core /LIBPATH:target\vise-native\compat `
    vise_offline_core.lib vise_dx12_overlay.lib vise_compat_common.lib vise_imgui.lib winhttp.lib xinput9_1_0.lib `
    ws2_32.lib gdi32.lib windowscodecs.lib ole32.lib d3d12.lib dxgi.lib user32.lib d3dcompiler.lib dwmapi.lib shell32.lib oleaut32.lib uuid.lib advapi32.lib
.\target\test-visibility.exe
```

The title allocates widgets from a shared pool when switching tabs. Keep each native tab
within the 30-row budget, including when all optional rows are visible. Check LB from
Graphics to the last tab, RB back to Graphics, and a full pass in both directions.
With the FPS panel enabled, check that it stays hidden in both settings pages and
the exit confirmation, then returns when gameplay resumes.

Run `cargo test -p larp-hle native_page_` on Windows to check registration, live edits
and reopening the page with a temporary settings file. The edit simulation covers
a delayed frame during an upscaling change and Back before the next timer tick.
Use dumpbin /exports on the Reborn executable to check reborn_pause_build,
reborn_pause_edit, reborn_pause_stamp, reborn_pause_row_hidden and reborn_pause_visible.
Check vise_core_get_gameui_api on vise_core.dll and vise_plugin_init and
vise_plugin_shutdown on reborn-settings.asi.
In game, check Pause → Vodka Reborn with mouse, keyboard and controller. Change a live option,
close the menu, reopen it and compare with F10. Confirm the saved value after restarting.
Check the normal Settings entry, controller Back and repeated opening. In Experimental,
enable Neural Rendering and toggle Adaptive several times without leaving the tab.
With Adaptive off, check that only fixed resolution appears in the resolution controls.
With Adaptive on, check for minimum, maximum and target FPS instead. Disable Neural
Rendering and verify all its dependent settings disappear. Reopen the page and check
the saved state. Verify Path tracing in Experimental with a tracing preset and verify
the F10 fallback with the plugin disabled.
