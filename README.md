# Common Vibeslop Rust Mod — a code mod for Kingdom Hearts II Re:Written

Skate 3 riding and an MW2 mode for Sora, packed as `CVRM.kh2mod`. The game keys a mod's
choices, settings and cache on its file name: an earlier copy named `skate3-ride.kh2mod`
starts fresh unless its entries in `mods.json`, `mod-cache` and `mod-settings` are renamed
too.

> **Terms.** Code mods for Kingdom Hearts II Re:Written are open source and free: this
> mod's source is published under GPL-3.0-only, it is never sold, and it contains no
> files from any game. Skate 3 is read from **your own legally obtained disc image**,
> which the game asks you to locate as it starts; the data prepared from it stays in the mod's cache
> on your computer. Full terms: `KH2FinalRewrite/docs/modding/MOD-TERMS.md`.

**No Skate 3 data is in this repository**, and none is ever shipped with the mod: you
need your own legally obtained Skate 3 Xbox 360 disc image (`.iso`).

Press **J** (or **L3**) in the field and Sora rides Skate 3's skateboard: Skate 3's own
skater physics, animation graphs and gameplay camera, running on the room's collision.
Sora follows the rider and takes the rider's pose, riding his own Keyblade as the board; Skate 3's
skater sounds play, and Skate 3's trick and score display shows the tricks and the line's
score. Tricks into enemies hit them, and an enemy's hit makes Sora bail. **J** again, or
leaving the area, gets off.

Skate 3 is preloaded while the title screen runs (the game shows "Preloading mods"), so
every ride starts at once.

| Keyboard | Pad | Skate 3 |
| --- | --- | --- |
| W A S D | left stick | lean, steer |
| arrows | right stick | flick tricks |
| Space | A | push |
| Left Shift | B | B |
| F / R | X / Y | X / Y |
| Z / C | LB / RB | bumpers |
| Q / E | LT / RT | triggers |
| Tab | Back | session marker menu |
| 1 / 2 | LB + D-pad Down / Up | place marker / go to marker |

## MW2 mode

Turn **MW2 mode** on in the camp menu (Abilities, MW2), then press its button in the field
(R3 or T by default; M and 4 are the game's own Start keys on PC). Sora is seen from his
own eyes and moves and aims as in Modern Warfare 2: WASD / left stick move, the mouse,
arrows or right stick look, Left Shift / L3 sprint,
Space / A jump, RT, RB or the left mouse button fire, LT or the right mouse button aim,
X / R reload. Shots hit the room's Heartless; each of Sora's own kills is 100 points, a kill streak of
3, 5 and 7 earns a UAV, a Care Package and a Predator Missile (D-pad Right or 5 uses the
oldest). The minimap shows Sora and the Heartless (red) in the KH2 room. No MW2 map is
loaded.

MW2's own sounds and HUD art come from **your own installed Modern Warfare 2 (2009)**.
When the mod is turned on, the game asks to restart; as it starts again it asks you to
locate your Skate 3 disc image, then your **Modern Warfare 2 (2009) install folder** (the
folder with `main` and `zone`), each with Locate or Skip. Either can be changed later in
the launcher's Settings (hold Shift as the game starts). The mod then reads only the
pieces MW2 mode uses, read-only, into the mod's cache (about 10 MB, a second or two):

- sounds: the M4A1's shot, dry fire and reload, the hit marker, footsteps, jump and
  landing, sprint and low-health breathing with the heartbeat, aiming, the kill-streak
  stingers and the announcer's "UAV / Care Package / Predator" lines, the call-in, the
  UAV's ping, the Care Package's smoke and landing, the Predator's launch and blast;
- Donald and Goofy follow Sora as the party always does. An optional setting,
  **Donald and Goofy call-outs** (off by default), has them call out as MW2's squad
  does ("Reloading!", "Contact!", kill confirmations) in two of MW2's multiplayer voices.
  **MW2 sounds** sets the volume;
- HUD: MW2's own, from its HUD menus in the install (`ui_mp/hud_720` in
  `common_mp.ff`): every item's place, anchor corner, colour and picture is read from
  the menus, and what MW2's code draws into them is drawn the same way. Top left the
  minimap (the KH2 room's floors, Sora's arrow, the Heartless as red pings, the UAV
  sweep). Bottom right the weapon bar: a bullet for each round, the reserve count, the
  grenade icons, the compass letters turning behind MW2's mask, and the waiting
  kill-streak reward in the d-pad slot. Bottom left the score bar: the emblem, WINNING /
  TIED / LOSING, Sora's score over the Heartless' (100 for each time they knock him
  out). Along the bottom the XP bar. All text is in MW2's fonts (hudBigFont,
  objectiveFont, hudSmallFont) with their atlas. The crosshair, hit marker, kill feed,
  streak splash and damage overlay are placed by MW2's code and scripts, not its menus:
  those are placed by this mod.

- The view model: MW2's own hands (`viewmodel_base_viewhands`) holding its own M4A1
  (`viewmodel_m4`), both from `common_mp.ff` with their colour pictures, moved by MW2's
  own animations: idle, fire, reload and empty reload, aiming (MW2's `tag_ads`
  animation brings the sights to the screen's centre), sprint and the first raise. A
  reload lasts as long as MW2's animation, with its sounds at the moments the animation
  names. The mod skins the meshes itself each tick and hands them to the game (host API
  1.2, a mod's own meshes).
- **Hands** (MW2 settings page): Sora's (the default) or MW2's. With Sora's, his own
  arms hold the rifle: his arm, hand and finger bones are turned onto MW2's hand
  animation each tick (his hand sits where MW2's does, a glove's thickness out), the
  rest of his body is not drawn, and the rifle is drawn in the room's depth so his
  fingers can cover it. This reads Sora's usual skeleton; with another one (or without
  the MW2 view model) MW2's hands are shown.
- **Rifle attachment** (MW2 settings page): None, Red Dot Sight, Holographic Sight, ACOG
  Scope, Thermal Scope, Silencer, Grip or Grenade Launcher. The model carries them all;
  the chosen one's parts are shown with their own picture, a sight folds the iron sight,
  shows its reticle and aims with its own animation. They change the look only: the
  rifle shoots the same.

Without the folder the mode is silent with a plain HUD and no view model. Not in this
version: the sights' glass and scope views (zoom, the thermal picture), the grenade
launcher and the other attachments' own functions, and the Care Package's helicopter and
crate and the Predator's missile models (they act without them).

## Install

1. Build `CVRM.kh2mod` (below; no release file is published yet) and put it in
   the game's mods folder.
2. On the title screen open **MODS**, turn **Common Vibeslop Rust Mod** on and restart
   when asked. As the game starts it asks you to locate your Skate 3 Xbox 360 disc image
   (`.iso`), then your Modern Warfare 2 (2009) folder, each with Locate or Skip.
3. The first start after that reads the disc and prepares about 340 MB into the
   mod's cache (`<data folder>/mod-cache/CVRM.kh2mod`; about 170 MB of it is the decoded
   sounds); later starts skip this. Each start then loads the sounds from the cache once.

## What it does and does not do

- Riding, pushing, steering, tricks the simulation knows, walls of the room: from
  Skate 3's engine as SK8-ENGINE/skate-3-rust-engine (`2e16697`) rebuilt it.
- **Instant rides**: the skater, sounds and trick display load once, in the mod's start
  (beside the title screen, under the game's "Preloading mods" panel). A ride only moves
  the loaded skater onto the room's collision.
- **Session marker**: Skate 3's Place Marker and Go To Marker (LB + D-pad Down / Up, or 1
  and 2), and a menu on Back or Tab that holds the ride still while it is open. A marker
  can be placed only while rolling on the ground, as in Skate 3.
- **Enemies**: while the skater is in the air, on a rail or planting, and for a moment
  after each trick, the board and the rider are an attack (Sora's first Keyblade combo hit,
  through the game's own hits). Each trick hits an enemy once. An enemy's hit on Sora wipes
  the skater out, and Skate 3's bail and respawn follow.
- **Sound**: Skate 3's own audio runtime for the skater (its AEMS patches, MixMap, wheel
  and grain rolling beds), fed by the simulation and played on the mod's 48 kHz stream.
  The disc's sounds are EA-XMA; `crates/skate-xma` decodes them in safe Rust (FFmpeg's
  XMA2 decoder and vgmstream's EA layout, ported), so the setup runs no program. Checked
  against FFmpeg on all 7,434 of the disc's streams: every sample within one step of
  PCM16 (the MDCT's rounding order differs).
- **Trick and score display**: Skate 3's `trickdisplay` movie (trick names, the line's
  score and multiplier) run by skate-sim's APT player and drawn on the HUD canvas in its
  1280 x 720 layout. Its colour transforms are drawn exactly: texture times the multiply
  colour, then a white copy of the texture coloured by the add term, added.
- **The board is Sora's Keyblade**: the game's own model of the Keyblade he has drawn
  (Kingdom Key, `W_EX010`, or the one equipped), laid flat along Skate 3's deck at its
  real size with the tip at the nose and its top where the rider's feet stand. The
  Keyblade in his hand and the command menu are hidden while he skates.
- **Needs the game's newer mod API**: the `attack` and `models` permissions, `hud::hide`,
  `control::hide_weapon`, `player::weapon_model` and the preload panel (KH2FinalRewrite
  branch `mod-api-models-attacks`).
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

On Windows, double-click **`build.bat`** (or run `build.bat -Install "<mods dir>"` to
also copy the mod into the game's mods folder). It finds clang in `WASM_CLANG`, LLVM's
`C:\Program Files\LLVM`, the Android NDK under `%LOCALAPPDATA%\Android\Sdk\ndk`, or the
`PATH`, then runs `pack.ps1`:

```powershell
$env:WASM_CLANG = "C:\path\to\clang.exe"
.\pack.ps1                       # out\CVRM.kh2mod
.\pack.ps1 -Install <mods dir>   # and a folder mod there
```

## Credits

- Skate 3's skater simulation, animation graphs, camera and disc setup:
  [SK8-ENGINE/skate-3-rust-engine](https://github.com/SK8-ENGINE/skate-3-rust-engine)
  at commit `2e16697797c8358d16f747a8259354ff2921041a` (GPL-3.0; `vendor/skate-engine/LICENSE`,
  `vendor/skate-engine/UPSTREAM-README.md`). Its test fixtures are left out.
- The rewrite's bone retarget and disc image reader: Kingdom Hearts II Re:Written
  (Apache-2.0).
- The EA-XMA decoder (`crates/skate-xma`) ports FFmpeg's `wmaprodec.c` XMA2 decoder
  (LGPL-2.1-or-later) and vgmstream's EA SNR handling (`ea_eaac.c`, ISC).
- Skate 3 belongs to Electronic Arts; Kingdom Hearts to Square Enix and Disney; Call of
  Duty: Modern Warfare 2 to Activision. No game's files are here.

## Layout

| Folder | What | License |
| --- | --- | --- |
| `ride/` | the mod: getting on and off, input, the rider's pose on Sora, the camera, sound, the trick display (`score.rs`), MW2 mode (`mw2.rs`, its install pieces in `mw2_assets.rs`) | GPL-3.0-only |
| `crates/iw4-assets` | reads MW2 (2009)'s fast files, iwd archives, iwi images and wavs, by name (the layouts as observed in the PC install) | GPL-3.0-only |
| `ride/src/rig.rs` | rider-to-Sora bone retarget, from the rewrite's removed `skate_rig.rs` | Apache-2.0 origin, here GPL-3.0-only |
| `crates/skate-sim`, `crates/skate-disc` | the Skate 3 simulation and disc setup, as the rewrite carried them before T767 | GPL-3.0-only |
| `crates/skate-source` | the rewrite's Xbox 360 disc image reader | Apache-2.0 origin |
| `crates/skate-vfs` | the engine's file reads, sent to the mod's cache | GPL-3.0-only |
| `crates/skate-xma` | EA-XMA to PCM16: FFmpeg's XMA2 / WMA Pro decoder and vgmstream's EA SNR layout, in safe Rust | GPL-3.0-only (ports FFmpeg, LGPL-2.1-or-later, and vgmstream, ISC) |
| `vendor/skate-engine` | skate-core, skate-data, skate-dynamics, skate-audio, skate-audio-fma at `2e16697`, their file reads sent through `skate-vfs` | GPL-3.0-only (its `LICENSE`) |

Changes against upstream: every file read the riding needs goes through `skate-vfs`
(a code mod has no file system); skate-disc's preparation writes into the cache directly
(no staging folder, the marker written last), and prepares the trick display and the
sounds too, decoding EA-XMA with `skate-xma` instead of running vgmstream.

## Test hook

A file `test-ride.txt` in the mod's cache holding a tick number makes the mod get on at
that tick and push from then on (with an ollie every three seconds), logging Sora's
position, state and trick count every second. A file `test-mw2.txt` holding a tick makes
the mod enter MW2 mode from then (with MW2 mode turned on in its settings), turn to the
nearest Heartless, fire for a while, aim down the sights for a while and use earned
rewards by itself. Both are for unattended
checks of the game; players never need them.
