Rivals Mods Suite 4.0 - Marvel Rivals all-in-one (powered by rivals-cli)
Left sidebar: Skin Swap | No Impact | No Shake | Hitmarker | Conflicts, and Settings at the bottom. Every page has the same header with one Refresh button.
Tools share the game folder, rivals-cli, backups, accent colour and the "one task at a time" lock (a tool refuses to start while another is writing to ~mods).

1. Extract this whole zip, double-click Setup.bat (one time, needs internet). It builds "Rivals Mods Suite.exe" in this folder and removes the old "MR Swapper.exe".
   Needs Python 3.12 for Skin Swap only. rivals-cli.exe, oo2core_9_win64.dll and the .usmap are bundled in tools\.
2. Close Marvel Rivals, run Rivals Mods Suite.exe. The first start copies your settings, cache and backups from %APPDATA%\MR Swapper to
   %APPDATA%\Rivals Mods Suite (nothing is deleted from the old folder). rivals-cli, the usmap and oo2core always come from this zip's tools folder.
   Mappings: the bundled S11.0 .usmap is used by default (its unreadable trailing block is removed automatically). Settings > "Use the newest mappings" is off by default.
   The game folder is auto-detected / read from your Rivals Toolkit settings; otherwise: Settings > General. Settings are shared by every page.

REFRESH (every page): stops the page's running scan and scans again. It never stops a build (a build in progress: the button only says so).
SETTINGS: one page, a card per tool. "Run automatically on start" is in each tool's card, OFF by default. Speed (Light / Balanced / Fast) sets how many
rivals-cli jobs run at once; Fast uses more cores to read the game files faster. Building a mod always runs its sweeps one at a time (two at once corrupt the build mod). Light and Balanced run at below-normal priority.
CANCEL: while a build runs, a red "Cancel build" button appears in the page header. It stops the build; the installed mod stays as it was.
Pages load when first opened and are released again after 3 idle minutes in the background.
CONFLICTS: Refresh runs rivals-cli "mods conflicts --assets" once. Files shared only by Skin Swap and No Shake are listed as Merged (No Shake carries the
sound change of Skin Swap in its montages); everything else is a real conflict, with the mod whose copy loads (higher _<number>_P first, then the name that sorts first).
Optional: Settings > Conflicts > check after a build.

SKIN SWAP
  Expand a hero, click the skin whose LOOK you want. It replaces the Default skin. Pick the sound source, then Build & install (Ctrl+B).
  Built from the game's current files, packed obfuscated with rivals-cli, checked (mods check) and only then installed into ~mods
  (old mod backed up). First start reads the hero Blueprints (a minute or two), then it is cached until the game updates.
  After a game update: Refresh. If extraction looks wrong: Settings > Skin Swap > Clear extraction cache, then Refresh.

NO IMPACT
  Refresh, tick/untick effects, Build mod (Ctrl+B). Every selected Niagara system gets QualityLevelMask = 0 straight from the
  game's current files (rivals-cli asset sweep), the mod is converted to an obfuscated IoStore, verified and installed.
  Your selection is kept in noimpact-profile.json; a selection from the standalone MR No Impact is picked up automatically.
  Effects added by a game update show as "New", removed ones as "Gone".

NO SHAKE  
  Covers Elsa Bloodstone, Winter Soldier, Deadpool and Luna Snow (Human Torch is hidden and switched off for now). Refresh lists each hero's abilities (named from the hero's own
  animation files; MarvelGAS folders are marked Team-Up; CameraInterp files are labelled and follow their ability's switch). Switch
  abilities or whole heroes on/off, then Build mod (Ctrl+B).
  Every build reads the camera files from the game's current files with rivals-cli (asset sweep): CameraShake Amplitude / AmplitudeEnhanced /
  AnimScale = 0 and the CameraInterp Enable* switches = false. Nothing else is touched. The mod is obfuscated, checked (mods check, mods
  overrides) and installed only if every check passes; the old mod stays if anything fails. Name: on the No Shake page, right panel (default zzNoShake_9999999_P). The "Camera movement" switch also covers CameraInterp assets: off keeps camera movement.
  After a game update the page shows "Game updated"; with Run automatically on start (Settings > No Shake) the app rebuilds by itself on the next start. Abilities the
  game adds later are switched on automatically. Packages No Shake changes are left out of Skin Swap builds so No Shake wins.
  ANIMATION MONTAGES: much of the camera movement of these heroes sits in the camera-offset curves inside their animation montages
  (CameraLocationOffset / CameraRotationOffset X, Y, Z). They are listed per ability with a "Montage" chip and are zeroed with it, inside the
  SAME mod as the rest of No Shake (one mod). Each zeroed montage is used only when the game still ships the exact vanilla file it was made from
  (SHA-256 check on every build); a montage changed by a game update is left as the game ships it and listed in the log.
  Skin Swap sounds: Skin Swap records its sound choice per hero (swap-sfx.json). No Shake applies the same sound-tag change to the zeroed
  montages (primary fire, abilities), so swapped sounds stay. If the choice changes the tab shows "update" and rebuilds on the next start.
  If the single-mod build fails the app falls back to two mods (<name> and <name>Anim) and says so in the log.
  Remove installed mod removes every layout.

HITMARKER
  The page scans the game's UI / HQ containers once for WBP_Reticle_FeedBackUI_V2, WBP_Reticle_Reload and the two ring textures,
  saves them (MRSwapperData\hm-game-extract) and loads them instantly from then on. It rescans by itself after a game update;
  Refresh forces it, "Open files..." uses your own copies. Adjust the sliders, name the mod, then "Install into game" (packed obfuscated, checked, installed) or
  Save zip / Save folder as before.

Log panel (every page that has one): drag its top edge to resize (double-click resets).
Hero names come from github.com/donutman07/MarvelRivalsCharacterIDs (refreshed every 12 h, bundled copy when offline).
Crash log: %APPDATA%\Rivals Mods Suite\crash.log.

HITMARKER: Edit selector (Hitmarker / Reload indicator) is at the top of the page. "Load last build" puts back the settings of your last install so you can adjust them.
In the advanced hit table each of the three sets has a switch (Set 1 shield / breakable, Set 2 headshot, Set 3 bodyshot); off = all its values 0%, on = the values return.
Mod name follows the other tools (no spaces, ends with _<number>_P). Drag the line left of the preview to resize that panel.
HERO LISTS (Skin Swap, No Impact, No Shake) have a search box on top. NO SHAKE: "Camera movement kept" lists heroes, then their abilities, that keep their camera movement.
