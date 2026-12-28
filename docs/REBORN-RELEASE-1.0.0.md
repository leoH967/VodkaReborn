## Vodka Reborn 1.0.0 — First release

Vodka Reborn is an independent Windows-focused community fork of original Vodka 0.9.2, focused on graphics quality, quality of life and memory efficiency.

### Graphics and rendering
- **Full path tracing** via integrated VIPT 0.3.4: optional ray-traced global illumination, shadows, reflections, glass and water with NVIDIA Ray Reconstruction. Four presets (Light, Normal, High, Max), off by default.
- Manage path tracing in the launcher or the Reborn pause menu's Experimental section; live toggle, profiles and split-screen comparison when the renderer is loaded. F2 compares original rendering (left) and path tracing (right); F3 toggles path tracing.
- Ray Reconstruction is managed while path tracing is enabled; switching off restores the saved preference. Path tracing and the INT8 DLSS frame-generation provider can be selected together.
- **Adaptive Neural Rendering:** automatically adjusts the NR model resolution to target displayed FPS (including frame generation), preserving selected NR strength, style and requested pass count. Optional, with minimum/maximum resolution and target FPS controls. Resolution sliders support 25–100% in 1% increments; the controller uses 5% steps with hysteresis and cooldown.
- Live NR resolution in the performance panel, plus a VRAM estimate that accounts for VIPT and NR resolution.

### Native pause menu and smoothness
- **Native, game-styled Vodka Reborn settings** under Pause → Vodka Reborn, with controller and keyboard navigation, native tabs and controls for graphics, display, experimental, controls, bindings, DualSense, controller and advanced settings. VISE and the necessary Reborn plugin are bundled; no separate VISE installation required.
- Reborn icon, native Exit Game confirmation, restart-required labels, and relevant setting visibility. The F10 overlay is optional and off by default; it remains available for certain advanced controls and diagnostics.
- Performance panel automatically hides while using the pause menu.
- **Frame-generation-matched menu FPS:** pause menus aim for the gameplay cap multiplied by the supported FG multiplier, using real rendered frames without enabling generation in the menu. For example, 30 FPS capped gameplay with 2× FG targets 60 real menu FPS. Gameplay returns to its original cap.

### Memory and streaming
- More efficient VRAM headroom accounting when DLSS/FSR frame generation is active, with distinct VRAM-pressure and full-memory indicators.
- Higher residency priority for a frequently accessed GPU heap to help keep it in dedicated VRAM.
- Bounded-batch BCPack decoding for large textures, retaining the existing fast decoder for small textures and a fallback. Designed to lower temporary RAM use without changing decoded texture output.

### Launcher and mod management
- Separate Vodka Reborn identity, installation paths, executable names and GitHub release updater.
- One-click detection and sharing of original Vodka saves and shader cache; switch them independently without manually copying files.
- Browse mods with Portwatch discovery, GitHub release previews, search, categories and sorting; install supported ZIP contents, manage mod switches and profiles, check for updates and uninstall with file receipts that protect modified files.
- VISE integration notices and plugin management.
- Built-in VIrage benchmark integration with checksum-validated package downloads.

### Credits
- skuza and all original Vodka/larp contributors — original 0.9.2 base.
- [noasden / VIPT](https://github.com/noasden/VIPT) — VIPT 0.3.4 path tracing (GPL-3.0).
- [letilav0 / VISE](https://github.com/letilav0/VISE) — native UI and plugin runtime (MIT); bundled with Reborn-specific changes.
- [Vodka-RDNA](https://github.com/VGLALALA/vodka-rdna) and jaxe — bounded texture decoding and GPU residency code (GPL-3.0-or-later); [Vodka Continued](https://git.gtahub.st/ClemEsBot1/vodka-continued) — related GPU residency optimization research.
- Portwatch VI — community mod discovery and reports; VIrage developers and Lago — benchmark and mirror. Individual mods retain their own credits.

### Compatibility
Early Windows x64 release. Path tracing and Neural Rendering are experimental; actual performance, memory savings and compatibility vary. NVIDIA RTX with the required DLSS/Ray Reconstruction runtimes is required for path tracing. No exact in-game FPS improvement or multiplier compatibility is guaranteed. The adaptive toggle/menu transitions have not been exhaustively retested on every configuration. Back up saves before sharing folders. The package contains no game files, user saves, caches or proprietary graphics runtime libraries.
