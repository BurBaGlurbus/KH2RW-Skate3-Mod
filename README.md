# Skate 3 Riding — a code mod for Kingdom Hearts II Re:Written

> **Terms.** Code mods for Kingdom Hearts II Re:Written are open source and free: this
> mod's source is published under GPL-3.0-only, it is never sold, and it contains no
> files from any game. Skate 3 is read from **your own legally obtained disc image**,
> which you choose on the Mods screen; the data prepared from it stays in the mod's cache
> on your computer. Full terms: `KH2FinalRewrite/docs/modding/MOD-TERMS.md`.

**No Skate 3 data is in this repository**, and none is ever shipped with the mod: you
need your own legally obtained Skate 3 Xbox 360 disc image (`.iso`).

Press **J** (or **L3**) in the field and Sora rides Skate 3's skateboard: Skate 3's own
skater physics, animation graphs and gameplay camera, running on the room's collision.
Sora follows the rider and takes the rider's pose. **J** again, or leaving the area, gets
off.

| Keyboard | Pad | Skate 3 |
| --- | --- | --- |
| W A S D | left stick | lean, steer |
| arrows | right stick | flick tricks |
| Space | A | push |
| Left Shift | B | B |
| F / R | X / Y | X / Y |
| Z / C | LB / RB | bumpers |
| Q / E | LT / RT | triggers |

## Install

1. Build `skate3-ride.kh2mod` (below; no release file is published yet) and put it in
   the game's mods folder.
2. On the title screen open **MODS**, select **Skate 3 Riding**, press **Right** and
   choose your Skate 3 Xbox 360 disc image (`.iso`). (On Linux or Android, write its path
   into `mods.json`, as the game's modding tutorial shows.)
3. Restart the game. The first start reads the disc and prepares about 160 MB into the
   mod's cache (`<data folder>/mod-cache/skate3-ride`); later starts skip this.

## What it does and does not do

- Riding, pushing, steering, tricks the simulation knows, walls of the room: from
  Skate 3's engine as SK8-ENGINE/skate-3-rust-engine (`2e16697`) rebuilt it.
- Getting on takes one long tick (about a second: the skater is built), so the game
  pauses briefly.
- **No board is drawn.** Host API v1 cannot draw a model, so Sora rides an invisible
  board. (The old built-in version drew his Keyblade as the board.)
- **No sound.** Skate 3's sounds are EA-XMA; the old built-in version converted them by
  running vgmstream, a separate program. A code mod cannot start programs, and there is
  no Rust decoder for them here, so the ride is silent. The mod could play them through
  the host API's sound stream once a WebAssembly-safe decoder exists.
- No score HUD (Skate 3's trick display); the skater's simulation runs without it.
- The bone map from the rider to Sora is the one the rewrite used (P_EX100); fingers and
  face are not retargeted.

## Build

Needs Rust (the `rust-toolchain.toml` installs 1.99.0 and `wasm32-unknown-unknown`) and
a clang that can target WebAssembly, for two C dependencies (zstd and BLAKE3): LLVM's
clang, or the Android NDK's (`toolchains/llvm/prebuilt/windows-x86_64/bin/clang.exe`).

**It builds against the game's code mod SDK by path:** clone this repository beside a
`KH2FinalRewrite` checkout, so that `../KH2FinalRewrite/modding/sdk` exists:

```
GitHub/
  KH2FinalRewrite/     the game (its modding/sdk is the kh2mod crate)
  KH2RW-Skate3-Mod/    this repository
```

```powershell
$env:WASM_CLANG = "C:\path\to\clang.exe"
.\pack.ps1                       # out\skate3-ride.kh2mod
.\pack.ps1 -Install <mods dir>   # and a folder mod there
```

## Credits

- Skate 3's skater simulation, animation graphs, camera and disc setup:
  [SK8-ENGINE/skate-3-rust-engine](https://github.com/SK8-ENGINE/skate-3-rust-engine)
  at commit `2e16697797c8358d16f747a8259354ff2921041a` (GPL-3.0; `vendor/skate-engine/LICENSE`,
  `vendor/skate-engine/UPSTREAM-README.md`). Its test fixtures are left out.
- The rewrite's bone retarget and disc image reader: Kingdom Hearts II Re:Written
  (Apache-2.0).
- Skate 3 belongs to Electronic Arts; Kingdom Hearts to Square Enix and Disney. Neither
  game's files are here.

## Layout

| Folder | What | License |
| --- | --- | --- |
| `ride/` | the mod: getting on and off, input, the rider's pose on Sora, the camera | GPL-3.0-only |
| `ride/src/rig.rs` | rider-to-Sora bone retarget, from the rewrite's removed `skate_rig.rs` | Apache-2.0 origin, here GPL-3.0-only |
| `crates/skate-sim`, `crates/skate-disc` | the Skate 3 simulation and disc setup, as the rewrite carried them before T767 | GPL-3.0-only |
| `crates/skate-source` | the rewrite's Xbox 360 disc image reader | Apache-2.0 origin |
| `crates/skate-vfs` | the engine's file reads, sent to the mod's cache | GPL-3.0-only |
| `vendor/skate-engine` | skate-core, skate-data, skate-dynamics, skate-audio, skate-audio-fma at `2e16697`, their file reads sent through `skate-vfs` | GPL-3.0-only (its `LICENSE`) |

Changes against upstream: every file read the riding needs goes through `skate-vfs`
(a code mod has no file system); skate-disc's preparation writes into the cache directly
(no staging folder, the marker written last).

## Test hook

A file `test-ride.txt` in the mod's cache holding a tick number makes the mod get on at
that tick and push from then on, logging Sora's position every second. It is for
unattended checks of the game; players never need it.
