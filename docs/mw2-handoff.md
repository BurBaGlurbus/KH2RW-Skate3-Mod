# MW2 mode: what to do once MW2 (2009) is bought and installed

This is the handoff for the second part of MW2 mode: MW2's own sounds and HUD art (and
later its gun, hands and animations), read from the player's own Steam install. The
first part, everything that needs no MW2 files, is already in `main` (see
[What is already built](#what-is-already-built)).

**Ground rules, unchanged:**

- MW2 files only ever come from a copy the player legally owns, read on their own PC.
  Nothing from MW2 is committed to this repo, put in a release, or downloaded from the
  internet. The mod reads the install at first start and prepares what it needs into its
  own cache, the same way it already does with the Skate 3 disc image.
- No MW2 map is ever loaded. "The map" means the MW2-style minimap of the current KH2 room.
- The folder that is in Steam's `common` folder today is the AnkerGames repack copied
  there, not a Steam install. Do not read it. If it is still there, delete it (or let
  Steam's installer replace it) before installing the bought copy.

## 1. Buy, install, and confirm it is a real Steam install

1. Buy **Call of Duty: Modern Warfare 2 (2009)** on Steam. The Steam app ids are
   **10180** (campaign) and **10190** (multiplayer). They come together.
2. Delete the old repack folder first, so Steam installs into a clean folder:
   `C:\Program Files (x86)\Steam\steamapps\common\Call of Duty Modern Warfare 2 (2009)`
3. Install it from the Steam library, and let it finish downloading (it is several GB;
   if Steam says only a few hundred MB, it is not a full install).
4. Check, before any MW2 file is read:

| Check | Where | Pass |
| --- | --- | --- |
| Steam wrote the manifest | `C:\Program Files (x86)\Steam\steamapps\appmanifest_10180.acf` (and/or `appmanifest_10190.acf`) | The file exists, is named exactly that (not `.acf.acf`), and its contents name `"appid" "10180"` (or 10190), `"installdir"` matching the folder, and a `"SizeOnDisk"` of several GB. It is not a copy of another game's manifest. |
| Steam knows the library | `steamapps\libraryfolders.vdf` | Lists 10180/10190 with a size that matches the full game. |
| No crack files left | the game folder | **None** of these: `ColdClientLoader.ini`, `Launch Single Player.exe`, `iw4sp_o.exe`, any extra `steamclient.dll` / `steamclient64.dll`, or a `steam_api64.dll` that isn't the game's own `steam_api.dll`. |
| It runs from Steam | Steam library | The game starts from the **Play** button with the Steam overlay working. |

A quick PowerShell check (it reads only names, not game files):

```powershell
$steam = 'C:\Program Files (x86)\Steam\steamapps'
$game  = Join-Path $steam 'common\Call of Duty Modern Warfare 2 (2009)'
Get-ChildItem $steam -Filter 'appmanifest_101[89]0.acf'          # must list a file
Select-String -Path "$steam\appmanifest_101[89]0.acf" -Pattern '"appid"|"installdir"|"SizeOnDisk"'
Get-ChildItem $game -Recurse -Include ColdClientLoader.ini,'Launch Single Player.exe',iw4sp_o.exe,steamclient*.dll -ErrorAction SilentlyContinue   # must list nothing
```

Only once every check passes, share that folder with Claude (or with whoever picks this
up) and say it is the bought copy.

## 2. Merge the game's settings branch first (still pending)

The game side of the settings menu and mouse look (host API 1.1: settings pages,
`mouse_delta`, `mouse_capture`) is on branch `mod-settings-menu` in the
`KH2FinalRewrite-settings` worktree and is **not yet merged into the local
`KH2FinalRewrite` main**. The PC's permission check refused to run the merge, so it has to
be run by hand in the main checkout:

```powershell
cd C:\Users\ANIMA\OneDrive\Documents\GitHub\KH2FinalRewrite
git merge --no-ff mod-settings-menu
```

It doesn't touch the uncommitted files in that checkout (Master Attack and cutscene work).
Until it is merged, the mod's `main` (api `"1.1"`) won't load on the normal build. After
the merge, the normal build loads mods from `KH2FinalRewrite\mods`, with its `mods.json` at
`KH2FinalRewrite\.local\test-room\mods.json`.

## 3. What to read from the install, and where it goes

### How it plugs in

Do it the same way as Skate 3:

- Add a second need to `ride/mod.json`, next to `skate3`:

  ```json
  {
    "id": "mw2",
    "title": "Modern Warfare 2 (2009) install folder",
    "kind": "folder",
    "why": "MW2 mode's sounds and HUD art are read from your own copy of MW2."
  }
  ```

  (Check the SDK's `needs` docs for whether a folder need is `"kind": "folder"`; if the
  host only supports files, the need can be one file inside the install, like
  `iw4mp.exe`, and the mod reads its folder.) Make it **optional**: MW2 mode keeps working,
  silent and with the plain HUD, when it isn't set.
- New module `ride/src/mw2_assets.rs` (like `disc.rs`): on first start, open the install
  read-only, pull out only the listed sounds and images, decode them, and write them to
  the mod cache under `mw2/` (for example `mw2/sound/<name>.pcm` and
  `mw2/hud/<name>.rgba`). Later starts only read the cache. Keep the cache small; raise
  `limits.cache_mb` only if needed.
- New crate `crates/iw4-assets` for reading the install's containers: IW4 keeps assets
  in `zone\<language>\*.ff` fast files (zlib-compressed) and `main\iw_*.iwd` archives
  (zip, images as `.iwi`). [iw4L](https://github.com/vladtrc/iw4L) (Apache-2.0) reads an
  installed IW4 multiplayer folder and is the code reference for these formats. Open the
  real install first and confirm where each asset below actually lives before writing the
  list in code; the names below are what to look for, not checked paths.
- Sound plays through the stream the mod already uses (`sound::stream_push` in
  `ride/src/lib.rs`): decode each effect to 48 kHz stereo PCM once, then mix the effects
  that are playing into the stream each tick. The Skating volume setting already exists;
  add `mw2.volume` the same way.

### Sounds (MW2 mode only, they switch on with it)

| Sound | Used when | Hook in `ride/src/mw2.rs` |
| --- | --- | --- |
| M4A1 fire (close, plus a tail) | each shot | `shoot` |
| Dry fire / empty click | trigger with an empty magazine | `shoot` |
| Reload (mag out, mag in, bolt) | the 130-tick reload | the reload timer |
| Hit marker tick | a round hits a Heartless | `dealt` |
| Kill-streak earned and "UAV online", "Care Package", "Predator Missile" announcer lines | streak 3 / 5 / 7 | `enemy_defeated` |
| UAV sweep, Care Package drop, Predator launch and boost, explosion | using a reward | `use_streak` |
| Footsteps, jump and land, sprint breath | moving | `walk` |
| Aim down sight in and out | ADS | `look` / aim |
| Low-health breathing and heartbeat | Sora under a third of HP | `tick` |
| Death | Sora falls | `died` |
| Weapon raise | entering MW2 mode | `enter` |

**Donald and Goofy:** they already stay in the party in MW2 mode (their kills just earn
no points, as a teammate's kill in MW2). For "sound effects with Donald and Goofy", the
plan is to play MW2's squad callouts ("Reloading!", "Frag out!", "Contact!", "Enemy
down!") as if Donald or Goofy said them, from whichever is closer, when Sora reloads,
spots a Heartless, or a Heartless falls. **Ask burba to confirm this is what was meant**
(the other reading is Donald and Goofy's own KH2 voice lines, which come from KH2, not
MW2, and would need a host API to play the game's voice clips).

### HUD art (replaces the plain drawn HUD when `mw2.hud` is on)

| Art | Replaces in `draw_hud` / `draw_minimap` |
| --- | --- |
| Crosshair lines and the hit marker | the drawn rectangles at the screen centre |
| Ammo counter: weapon icon, bullet strip, the numbers' font if it is an image | the ammo box at bottom right |
| Kill-streak icons (UAV, Care Package, Predator) and their earned / ready states | the streak squares at bottom left |
| Minimap frame, compass ring, the player arrow, the red enemy dot, the UAV sweep | the minimap square at top left (keep drawing the KH2 room's floors inside it) |
| Score popup ("+100") and the kill-streak earned splash | `popup` / `say` text |
| Damage overlay (blood vignette) and direction indicator | new, drawn when Sora is hit |

Images are decoded from `.iwi` (DXT) to RGBA into the cache. Check the SDK's `hud`
module for a textured `hud::triangles` (the first argument is an optional texture); if the
host can't take a mod texture yet, that is a small game-side API change, as `models` was.

## 4. Later parts (bigger; each needs game-side work)

- **Gun and hands (viewmodel):** read the M4A1 and arms models (xmodel) from the install,
  convert to the host's mesh format in the cache, and draw them in front of the camera.
  The host has `model_show` for KH2's own models only, so this needs a new host API to
  upload and draw a mod mesh.
- **MW2 animations on Sora:** retarget the viewmodel and player animations (xanim) to
  Sora's skeleton, like `ride/src/rig.rs` does for Skate 3. Today Sora's body is hidden by
  a shrunk-bones pose in first person.
- **Care Package and Predator models:** currently they act at once with no model.

## What is already built

Merged to `main` in [PR #4](https://github.com/BurBaGlurbus/KH2RW-Skate3-Mod/pull/4)
(`ride/src/mw2.rs`, settings in `ride/mod.json` and `ride/src/options.rs`):

- **Camp menu, Abilities, MW2** page: MW2 mode on/off, MW2 button (R3, L3, D-pad
  Left/Right) and key (T, G, V, B, M), field of view 65 to 90, look sensitivity, invert
  look, aim hold or toggle, MW2 HUD on/off, hit markers on/off.
- **First person:** Sora's controls are locked and the mod moves him itself with raycasts
  (MW2 run speed, sprint, jump, step-up, stops at walls), and the camera sits at his eyes.
  Mouse look with the host's `mouse_delta`; arrows and right stick also look.
- **Rifle** with M4A1 numbers: 750 rounds a minute, 30 a magazine, 120 reserve, reload,
  hip spread, recoil and a little muzzle climb. Shots are hitscan against the room's
  Heartless and strike them with ATKP row 196 (a Shadow falls in 4).
- **Points and kill streaks:** 100 per kill of Sora's own; 3, 5 and 7 kills earn a UAV, a
  Care Package and a Predator Missile (D-pad Right or 5 uses the oldest). The Predator's
  blast is ATKP row 1910.
- **Minimap** of the KH2 room's floors with Sora and the Heartless as red dots (the UAV
  reveals them all).
- **Plain HUD:** drawn crosshair, hit markers, ammo, score, streak squares, popups.

Silent for now, with no MW2 art, gun, hands or animations: that is what this handoff is for.

## Checklist for whoever picks this up

1. Confirm the install passes every check in section 1. Stop if any fails.
2. Confirm the `mod-settings-menu` merge in section 2 is done (`git log --oneline -1`
   in the main checkout shows the merge).
3. Ask burba which reading of "Donald and Goofy" sounds is meant.
4. List the real asset names from the install (names only) and settle the sound and art
   lists above.
5. Build `crates/iw4-assets` and `ride/src/mw2_assets.rs`, the `mw2` need, and the cache
   preparation, then the sounds, then the HUD art.
6. Test in the game with `build.bat` against the merged main. Never commit or upload
   anything read from the install.
