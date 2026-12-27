## Vodka Reborn 1.0.0 — first release

Built on original Vodka 0.9.2. This is an independent community fork, not an official Rockstar or Vodka release. Game files, saves, caches and proprietary runtime libraries are not part of the package.

### Graphics and path tracing
- Integrated VIPT 0.3.4 by noasden, including its GPL-licensed Rust renderer, HLSL sources and compiled shaders. This adds optional ray-traced global illumination, shadows, reflections, glass and water with NVIDIA Ray Reconstruction.
- Path tracing is off by default. Choose Light, Normal, High or Max under Graphics > Experimental. Ray Reconstruction is managed by path tracing while it is enabled; switching it off restores the saved preference.
- In-game F10 Path tracing tab, F2 original/path-tracing split-screen (original left, PT right), and F3 toggle; F1 is free again. Controller-accessible controls.
- Allows the INT8 DLSS frame-generation provider to work alongside path tracing; avoids loading the separate MFG unlocker when INT8 takes priority. This is launcher-side compatibility, not a guarantee that any specific multiplier works in-game.
- Updated memory estimation to include VIPT's main 435 MiB buffer and avoid double-counting Ray Reconstruction. Adjusted shader/pipeline integration and replacement shader fingerprint for the packaged build.

### Launcher improvements
- Separate application identity, installation path, executable names, branding, and GitHub release updater. Original Vodka can remain installed.
- Automatically detects existing Vodka data and shader cache folders; each can be shared or switched back independently. No copying or moving saves, and the original installation is not changed.
- Full Browse mods view with Portwatch discovery, search, category filters, sort, release file details and download/install previews. Community reports are not verified Reborn compatibility.
- Preview ZIP installs and place supported mod files, preserve existing files, track file paths and SHA-256 receipts, and remove only confirmed matching package files. Modified files, settings and ambiguous files are preserved.
- Reorganized Installed mods: clear filename and source alignment, on/off switch and Uninstall actions, profile section, and a back action from the browser.
- Newly installed catalog mods retain their upstream repository and release tag for update checks.
- Fixed the benchmark download endpoint for the pinned VIrage package; checksum validation remains enabled.

### Credits
- skuza and all original Vodka/larp contributors — the 0.9.2 base.
- noasden / VIPT 0.3.4 — full path-tracing renderer, shader implementation and original PT controls. Source: https://github.com/noasden/VIPT; GPL-3.0. See docs/VIPT-upstream.md and scripts/vipt-shaders.ps1.
- Portwatch VI — community mod catalog and compatibility reports; each mod remains credited to its own upstream author.
- VIrage developers — benchmark package; Lago hosts the checksum-matched mirror.
- The original upstream contributors and third-party notices remain in README.md, LICENSE, and the original changelog.

### Compatibility and testing
Path tracing is experimental, requires Windows and an NVIDIA RTX GPU with DLSS and Ray Reconstruction runtimes installed, and can substantially reduce FPS and increase VRAM consumption. AMD support inherited from upstream is experimental. Earlier development builds passed shader compilation, launcher UI and launch-configuration tests. No claim is made that PT rendering, 4x frame generation, benchmark or mod workflows have been fully verified in-game on every configuration. Back up saves before changing shared folders. The portable package does not distribute the game or runtime DLLs.
