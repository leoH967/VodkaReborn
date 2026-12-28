## 1.0.1 - Adaptive Neural Rendering improvements

### Adaptive Neural Rendering
- Improved FPS sampling, including frame-generation output, and more responsive resolution reductions during sustained dips. Brief fluctuations are ignored.
- Improved resolution recovery near the target FPS, including when GPU utilization is high, and longer cooldowns after unsuccessful increases.
- Smoother NR resolution changes: prepare replacement passes alongside existing ones when VRAM permits, then switch when ready. Increases can be deferred rather than interrupt rendering; low memory can still require rebuilding the current passes.
- Avoid unnecessary adaptation while the game is unfocused. The controller continues to respect user-selected resolution bounds, target FPS, intensity, style and requested pass count.
- Cinematic style and Preset B are now the recommended defaults; existing explicit preferences remain selectable.

### Native settings and launcher
- Native Reborn settings refresh dependent NR options on the current tab: fixed resolution when Adaptive NR is off; min/max and target FPS when enabled.
- Frame-generation-matched menu caps now also apply when opening the map directly.
- Simplified the Mods pages while retaining verification and community-file safety guidance.

### Compatibility
Windows x64 portable update. Full path tracing and Neural Rendering remain experimental. Results vary by hardware, scene and settings; low available VRAM may still cause visible NR interruptions. Existing saves and shader caches can remain in place. No game files are included.
