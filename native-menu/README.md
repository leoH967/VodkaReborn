# Native pause settings on Windows

The Windows preview includes the VISE core, input adapter and a Reborn settings plugin.
The core reads the same settings catalog as F10. Open Pause → Vodka Reborn.
Leave the bundled plugin enabled. To use the optional overlay, enable Settings → Launcher → Behavior → F10 settings overlay before launching.
The stock game Settings page has its own controls. Restart-only changes take effect at the next launch.
Changing an option that affects which other settings appear rebuilds the page.
The menu uses lists for bindings. Its Restore Defaults values reflect the page-opening snapshot.
Use F10 for raw key capture, read-only diagnostics and reset operations that require confirmation.

## Building the runtime

From a Windows x64 Visual Studio developer shell with CMake, Ninja and Git, clone
[VISE](https://github.com/letilav0/vise) into target/vise-ui-ref and check out
fa5e3fc5b0739e554db926a3670884bd28c787e4. Run native-menu/build.ps1 -Destination target/menu-stage
and copy the contents of that new staging directory beside the matching Reborn executable
in a fresh distribution folder. The runtime is built from source under the MIT license.
Use the matching SDK and runtime together. The settings page API is newer than VISE 1.1.0.

## Local verification

From a Windows x64 Visual Studio developer shell, check native tab registration without starting the game.

```powershell
cl /nologo /std:c++20 /EHsc /MT /I target\vise-ui-ref\sdk\include /I target\vise-ui-ref\core\include native-menu\test-tabs.cpp /Fo:target\test-tabs.obj /link /OUT:target\test-tabs.exe /IMPLIB:target\test-tabs.lib
.\target\test-tabs.exe
cl /nologo /std:c++20 /EHsc /MT /I target\vise-ui-ref\sdk\include /I target\vise-ui-ref\core\include native-menu\test-edits.cpp /Fo:target\test-edits.obj /link /OUT:target\test-edits.exe /IMPLIB:target\test-edits.lib
.\target\test-edits.exe
```

The title allocates widgets from a shared pool when switching tabs. Keep each native tab
within the 30-row budget, including when all optional rows are visible. Check LB from
Graphics to the last tab, RB back to Graphics, and a full pass in both directions.
With the FPS panel enabled, check that it stays hidden in both settings pages and
the exit confirmation, then returns when gameplay resumes.

Run `cargo test -p larp-hle native_page_` on Windows to check registration, live edits
and reopening the page with a temporary settings file. The edit simulation covers
a delayed frame during an upscaling change and Back before the next timer tick.
Check reborn_pause_build, reborn_pause_edit and reborn_pause_stamp in dumpbin /exports on the Windows core.
In game, check Pause → Vodka Reborn with mouse, keyboard and controller. Change a live option,
close the menu, reopen it and compare with F10. Confirm the saved value after restarting.
Check the normal Settings entry, controller Back and repeated opening. Verify the Path tracing
tab in a run with a tracing preset and verify the F10 fallback with the plugin disabled.
