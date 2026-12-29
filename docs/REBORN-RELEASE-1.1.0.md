## 1.1.0 - The UI Overhaul

A major rebuild of the Vodka Reborn experience, not just a new coat of paint. The launcher has been redesigned with two distinct visual styles, clearer settings, smoother navigation and a redesigned performance overlay, alongside new graphics controls.

### Completely redesigned launcher
- **Obsidian and Tidal** themes, with smoked-glass and iridescent-glass materials, crisp 4K wallpapers, two background choices per theme, matching Reborn branding and theme-aware Windows icons.
- New Home page with quick resolution, preset and upscaling controls, latest save and useful launch information.
- Smooth animated navigation, a new startup screen, refined glass controls, responsive layouts and compact notifications.
- Reorganized Settings with category sidebar, section picker, search, contextual details and clearer grouping of display, graphics, controls and advanced options.
- Redesigned Saves, Mods, Browse Mods and System pages. Save previews use compatible artwork read from your own installation, never artwork bundled with Reborn.

### In-game UI and graphics
- Redesigned F9 performance overlay with consistent compact/full layouts, matching themes and frametime information.
- Reborn's native pause-menu settings remain the main in-game control surface; the old F10 settings overlay is removed.
- **RenoDX HDR (RenoDRT), Reinhard and Filmic (Hable)** tone mapping alongside Original HDR. Change under Display > Brightness and HDR; restart to apply. HDR10 and a compatible game LUT are required; Original is kept if replacement cannot apply.
- Adjustable **Yellow tint reduction** from 0% (original) to 100% (strongest correction) in 5% steps.
- NVIDIA Ray Reconstruction Auto now chooses preset E by default; other supported presets are still selectable.
- Adaptive Neural Rendering defaults to a 40-85% range and an automatic frame-rate target based on base cap and frame-generation multiplier, or a manual target. VRAM estimates reflect the active adaptive range.
- Improved launcher recovery, presentation, settings and controls.

### Compatibility and download
Windows x64 portable release. Existing settings, saves and shader caches are supported; keep a backup when switching builds. Path tracing and Neural Rendering performance vary by hardware, scene and VRAM. The new UI was tested locally, and an initial RenoDX HDR test confirmed HDR10 and the compatible LUT hook; visual results and all graphics combinations have not been exhaustively validated. No game files, personal saves, caches or proprietary graphics runtimes are included.

Download `vodka-reborn-win64.zip` and verify it against `SHA256SUMS.txt`. Extract to a dedicated folder, or update through the Reborn launcher.

### Credits
Thanks to the original Vodka/larp contributors, noasden (VIPT), letilav0 (VISE), and GCSC666 (VODKA-PRO HDR LUT integration, GPL-3.0). RenoDRT and perceptual color math derive from Carlos Lopez Jr.'s RenoDX (MIT); attribution and license notices are included. Reborn is an independent compatibility project; supply your own legally obtained game files.
