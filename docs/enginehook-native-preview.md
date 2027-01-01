# Optional Native backend (EngineHook 3.2 stock preview)

Classic remains the default. It retains its existing VISE menu, path tracing,
ray reconstruction, DLSS/NR/FG features, mods, saves and configuration. The
native preview is a separately selected, isolated backend. It is not a retry
or fallback path.

## Provenance and scope

Reviewed upstream EngineHook 3.2:
https://git.gtahub.st/EngineHook/EngineHook
commit dfd0ad8ef48d512ccb2f67bd3d5d20b14c5ddcca (GPL-3.0-or-later, see
upstream LICENSE/NOTICE and the bundled third-party notices).

NVIDIA is the upstream experimental feature. Build the exact reviewed source
with the checked Rust 1.100.1 toolchain, Cargo.lock, and the nvidia feature. The
upstream vendor build contains pinned hashes for D3D12 Agility, DirectStorage
and AMD FidelityFX SDK files. The Reborn launcher currently accepts only
the reviewed stock NVIDIA package contract; it checks the local source-build
receipt, executable SHA-256, vendor files and required licenses. The receipt
is **not** a publisher signature. Do not copy unrelated proxy DLLs, ASI mods
or community providers into this stock folder.

The supported title is game 1.0.2.1, executable SHA-256
e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993.
The title and its archives are only read. The preview is a native D3D12 title
ray-tracing renderer, not native path tracing, and it does not implement DLSS
SR/RR/NR, adaptive NR or FG/MFG. EngineHook's F10 menu is separate from the
Classic VISE menu. HDR/ultrawide are unfinished upstream; the preview is SDR.
The UI reports unavailable options explicitly rather than importing Classic
controls or pretending they work.

## Separate workspace and preflight

By default, all application-managed Native output lives in
the configured Native workspace (the historical default example is `D:\Reborn-EngineHook`): runtime, data, cache, temp, logs, source-build receipt,
workspace owner, and preparation receipt. Never use the source checkout,
Classic install, game folder, live saves or classic cache. The launcher
requires an absolute fixed D: workspace, checks for overlap/reparse points,
and refuses to adopt data without the exact workspace owner receipt.

Source's first-conversion estimate is 190 GiB. Reborn preserves 30 GiB free D:
space. First preparation therefore asks for about 220 GiB free; a matching
owned partial store can count toward the remaining conversion. The source
still validates and checksums its own cache independently.

EngineHook recommends 32 GB installed system RAM. A smaller-RAM smoke test
is an explicit opt-in, not a promise of stability. This preview requires one
conversion worker, at least 6 GiB currently free physical memory and 8 GiB
available commit at startup. It checks available RAM, commit and disk each
second during the child process. Below 2.5 GiB physical, 4 GiB commit, or 30
GiB free D:, it requests graceful close of the reviewed EngineHook windows,
and after a bounded grace closes only the isolated process job if necessary.
The source can resume partial conversion. Never delete unrelated game files
to satisfy a preflight.

The stock first smoke uses 1440p output and genuine FSR4 Performance (50%
render scale) **if this device accepts FSR4**. Rockstar scaling is fixed at
67%; Native no scaling is fixed at 100%. There is no hidden substitution.
Texture detail initially remains 100%, SDR, 60 fps cap, and one worker.
Dedicated VRAM is reported rather than assuming low memory demand. The OS /
driver's own shader cache is driver-managed and not the bulk converted game
cache.

## Native F10 settings readback

After the initial native settings file exists, it owns the player's Native
choices. Status returns observed resolution/upscaler/effective and raw scale,
FSR model, FPS cap, texture detail, conversion worker count and HDR state.
A normal Play/Prepare/Benchmark leaves those bytes unchanged. F10 2160p and
2880p are real upstream choices outside the smaller launcher picker; show and
preserve them. Unknown/unsafe values are reported without being overwritten.
Only a fresh workspace or a one-operation explicit applySettings=true
writes the chosen launcher resolution/upscaler/scale and preview safety
choices (one worker and SDR); the user's other settings remain. Never persist
apply consent or write back a stale status snapshot. Runtime errors from a
refused upstream ini stop rather than intentionally allowing automatic workers.
## Command lifecycle

- Prepare invokes only enginehook prewarm <game exe>, no test limit, dry
  run or fresh-driver-cache option, with explicit isolated data/cache/game/
  config and temporary folder environment variables. Strip inherited
  EngineHook, LARP and VODKA flags.
- Complete requires successful exit, no cancellation, the exact full
  prewarm completion line, and the title/converter's complete stamp and
  final asset manifest/data generation in the owned isolated store. An
  upstream cancelled run may exit zero. It must not by itself mark ready.
- Play checks the separate preparation receipt and invokes enginehook play
  <game exe> --no-mods. Benchmark explicitly invokes the upstream benchmark,
  which uses its own data and disables mods. Neither starts Classic.
- The Native operation shares the launcher's active-operation/installation
  guard and has a dedicated supervised Windows process-tree job. Its output
  logs remain in Native data/logs, not the Classic log folder.

## Future native variant upgrade

A patched community-NR or themed F10 package must have its own reviewed
provenance and capability contract, independent hardware verification, and
reversible package checkpoint. The current receipts bind the exact executable
hash and title, so the stock adapter fails closed if the runtime changes.

Before migrating a reviewed same-converter variant, implement an explicit
compatible-cache upgrade: preserve the old runtime and receipts, verify the
new source uses the exact same content-addressed converter identity/version
and title, record the new package owner only after confirmed approval, and
invalidate/revalidate preparation through the upstream prewarm path.
Do not blindly copy a prepared stamp, duplicate a 190 GiB cache, remove old
generations, or advertise working DLSS5/NR/PT/FG until the actual functional
path has been validated. This migration is not enabled by the stock adapter.
