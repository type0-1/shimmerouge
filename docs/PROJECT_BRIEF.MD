# Shimmerogue: Project Brief
 
> A roguelite Nuzlocke layer for Pokémon Black 2 / White 2 on macOS, with rare variants you can actually see in battle.
 
This is a personal fan project, and the brief is a living document. Anything marked **(draft)** or **(to verify)** is an idea or assumption that hasn't been confirmed yet, not a decision.
 
---
 
## 1. The vision
 
Shimmerogue sits alongside the real game, running in an emulator, and turns every playthrough into a **roguelite run**. It watches the game live (game → app) and reaches back in to change it (app → game):
 
- Every wild encounter **rolls for a rare variant tier**. Rare variants are **recoloured on the real in-game battle sprite**, live.
- **Nuzlocke-style rules are enforced in real time** by a "referee."
- After each badge you **draft 1 of 3 cards** (blessings, curses, gambles), and the app makes their effects real in-game.
- **Route events, golden runs, heat levels and boss modifiers** keep runs varied.
- A permanent **Vault** keeps rare finds and unlocks across runs, so **every run counts, even failed ones**.
### Why this exists
I love Pokémon and ROM hacks but rarely finish runs. I also love idle-game rarity tiers (like the shiny/gilded/void/prismatic variants in the fan game Tallgrass): the "wait… is that a rare one?!" moment. Shimmerogue combines that rarity rush with a roguelite "one more run" loop and live rule enforcement, on top of games I already want to play.
 
### What makes it different
- **Pokémon Emerald Rogue** (ROM hack) and **PokéRogue** (web game) already do Pokémon-as-roguelite as standalone games.
- Shimmerogue is a **layer over the real games** that **doesn't modify the ROM**. It works by reading and writing memory while the game runs, so the design can later extend to other games and hacks, with progression carrying across them.
### Out of scope
- No fake live chat / fake audience feature.
- No ROM distribution. The user dumps their own cartridge.
- No "Poké"/"Pokémon" in the project name. Avoid official artwork in the app UI (the in-game sprites are the game's own).
---
 
## 2. The game ↔ app loop
 
**Game → app (watching):**
- Entering a new area → roll for a route event
- Wild battle starts → read the enemy species, roll its variant
- A party member faints → mark it dead, update the run
- Gym badge obtained → open the draft
- Whiteout / team wiped → end the run
**App → game (acting):**
- Variant rolled → recolour the enemy battle sprite (palette writes, animated per frame)
- Event or draft reward → put items in the bag, change stats or levels
- Level cap reached → block further EXP
- Rule about to break → pause the game with a warning
- Variant perks → apply real stat or behaviour changes
Example: step into grass → battle starts → app rolls *Prismatic* → the sprite cycles rainbow colours mid-battle → you catch it → it goes into the Vault forever → the run continues.
 
---
 
## 3. Features (full design, mostly draft)
 
### 3.1 Variant tiers (draft odds and perks)
Each wild encounter gets a hidden roll. A reveal moment (sound and flash, with a short sparkle beat before the reveal) announces a variant.
 
| Tier | Baseline odds | Visual (palette effect) |
|---|---|---|---|
| Dewkissed | 1/125 | soft pastel version of normal colours |
| Stormborn | 1/625 | electric blues, periodic lightning flicker |
| Eclipsed | 1/3,125 | near-black, brightest colours → gold ("gold rim") |
| Prismatic | 1/6,250 | full rainbow, hue cycling constantly |
| Fossil-touched | 1/12,500 | sepia / stone grey, statue-like |
| Void | 1/62,500 | deep black/purple, slowly drifting and pulsing |
 
Variants are collectible and cosmetic: they do not grant inherent stat, rule, or death effects. Small optional perks may come from earned run effects or meta-progression, not from a variant's tier. These baseline odds preserve the existing tier gaps and give a combined variant chance of 1.0176% (about 1 in 98 encounters); playtests can tune the baseline later.
 
Extras:
- Personal records: rarest find, luckiest run, longest dry streak.
- Occasional "near miss" message (e.g. "3 away from Eclipsed").
- Optional later: try to trigger the game's real shiny sparkle animation for variants (experimental).
### 3.2 Runs and the referee
- **A run** = one full main-story attempt. It ends on a team wipe, too many strikes, or beating the Champion; badges are milestones, not run boundaries.
- **Modes (draft):** Classic (standard Nuzlocke), Chaos (more curses, more rewards), Custom.
- **Rules enforced live (draft set):**
  - One encounter per route/area
  - Fainted = dead (locked out of the party), unless a scarce earned revive effect is spent
  - Level caps (EXP blocked above the next gym leader's ace level)
  - Optional: no items in battle
- **Enforcement levels**, from easy to hard:
  1. Detect and call out → strikes and penalties
  2. Pause the game with a warning screen until acknowledged
  3. Actually enforce (cap EXP, lock dead Pokémon, undo item effects)
### 3.3 The draft
After every badge, pick 1 of 3 cards (common / rare / legendary rarity). Examples (draft):
- **Blessings:** re-roll your next encounter; one free revive this split; boosted variant odds on the next route.
- **Curses:** no Pokémon Centers until the next badge; your lead can't switch out; wild Pokémon +3 levels.
- **Gambles:** beat the next gym with zero faints for triple loot; fail and lose a random team member.
- **Golden card** (~1/50): run-changing, e.g. "every encounter this split rolls twice for variants."
### 3.4 Route events
When you enter a new area, roll for an event (~1 in 4, draft). Examples:
- **Wandering merchant:** buy rare items with currency (the script adds them to the bag).
- **Cursed shrine:** sacrifice a team member to upgrade another's variant tier.
- **Fog of war:** the encounter is hidden until caught, and you can't run.
- **Bounty:** catch something here within 3 minutes for a reward card.
- **Double encounter:** a second catch here, randomly blessed or cursed.
- **Haunted grass:** boosted variant odds, but wild Pokémon are +5 levels.
- **Gift egg:** a random egg that hatches after N steps.
- **Rare (~1/50):** rival ambush (a scaled-up fight; winning drops a legendary card); **variant storm** (every encounter on this route rolls twice).
### 3.5 Golden runs
- ~1/100 chance at run start, with a big reveal.
- Boosted variant odds (e.g. Dewkissed ~5× more common, Void actually findable), 4 draft cards instead of 3 with one guaranteed rare, and double rewards. The run gets a gold-bordered card in the Vault.
- Downside: dying loses a chunk of banked currency.
- Rarer **Void run** (~1/1,000): every encounter is at least Dewkissed.
### 3.6 Heat levels
Unlocked after beating the game. Each level adds a permanent rule and raises rewards (draft):
1. Gym leader teams +3 levels
2. No items in battle
3. Stricter level cap (5 below the leader's ace)
4. Pokémon Centers heal only once per town
5. A random curse is forced at every badge
6+. Further stacking modifiers
Clearing a heat level earns an emblem in the Vault for that game.
 
### 3.7 Other systems
- **Boss modifiers:** each gym leader gets a random twist (e.g. "this leader's team is all Stormborn", "an extra Pokémon"). You can see it in advance so you can plan for it.
- **Relics:** run-only passive items from rare events (e.g. lead gets +10% EXP).
- **Seeded runs:** share a code so a friend gets identical rolls and events; compare results.
- **Haunted Nuzlocke mode (later idea):** fainted Pokémon become spirits that give a blessing or curse depending on how they died.
### 3.8 The Vault and meta-progression
- Every variant ever found is kept permanently, even from failed runs.
- Currency is earned from every run, based on progress and risk taken.
- An unlock tree of new card types, starting perks (revive token, starter re-roll, peek at a route's encounter), and new event types.
- A trophy wall: a card for every run (final team, badges, playtime). Golden runs get gold borders; abandoned runs get cracked "unfinished" cards.
- Progress should eventually carry across games (BW2 now; other games later).
---
 
## 4. Target platform and technical approach
 
- **Machine:** macOS (to verify: Apple Silicon or Intel).
- **First game:** Pokémon **White 2** (Black 2 should share the same layout; to verify).
- **Emulator:** plain melonDS has **no scripting**, so it's only for checking that the game runs. Options for memory access:
  - **Option A (fastest test):** RetroArch + the **melonDS DS** libretro core, using RetroArch's network command interface (`READ_CORE_MEMORY` / `WRITE_CORE_MEMORY` over UDP) from an external script. **To verify:** that this core exposes the memory map those commands need.
  - **Option B:** our own macOS app embedding the melonDS core (libretro or direct), giving full memory access and a native UI. This is the likely long-term route (souldew does something similar and live-reads Gen 1–7 on macOS).
  - DS Lua scripting exists in DeSmuME and BizHawk (melonDS core), but those are mainly Windows/Linux tools.
### Known hard parts (DS / Gen 5)
1. **Encrypted Pokémon data:** Gen 4/5 party data is encrypted and block-shuffled in memory (keyed by PID/checksum). The algorithm is well documented by the fan and RNG communities (e.g. Project Pokémon).
2. **Moving addresses:** DS data isn't at fixed addresses like on GBA, so it has to be found by following pointers. Find stable base pointers for White 2.
3. **Battle sprite recolouring (highest risk):** BW/BW2 battle sprites are animated and drawn by the DS **3D engine**, so their colours likely live in **texture palette VRAM**, not a simple OBJ palette. This needs research: find where the enemy sprite's palette lives during battle and whether per-frame writes recolour it without flicker or reset. Fallback: build the variant visuals on GBA (FireRed/Emerald) first, where palette swaps are well understood.
4. **Detecting game state:** in battle vs overworld, wild vs trainer, current map/area ID, badge flags, faints, whiteouts.
### Suggested architecture (draft)
- **Bridge:** reads and writes emulator memory (UDP to RetroArch at first; native later).
- **Game adapter (White 2):** knows the addresses and pointers, decrypts party data, exposes clean events (`battle_started`, `wild_encounter(species)`, `fainted(slot)`, `badge_earned(n)`, `area_changed(id)`, `whiteout`).
- **Rules engine:** run state, referee, cards, events, rolls (seeded RNG for seeded runs).
- **Effects:** palette animations, item injection, EXP capping, pausing.
- **UI:** a macOS companion window (team, active rules, cards, run timer, reveals, Vault).
- Keep the game-specific adapter separate so other games (BW1, Gen 4, FireRed/Emerald) can be added later.
---
 
## 5. V1: "the Prismatic test"
 
**Goal:** prove the core magic works in White 2 on my Mac. Nothing else.
 
**V1 is done when:** I walk into grass in White 2, a wild Pokémon appears, the app rolls a variant, and that Pokémon is **visibly recoloured in battle**.
 
Steps:
1. Run White 2 in a setup with memory read/write (start with Option A; move to Option B if it's too limited).
2. Read the party live: decrypt and show species, level and HP in a simple window or terminal output.
3. Detect a wild battle and read the enemy species.
4. Roll a variant with **test odds** (e.g. 1 in 3) so it's quick to see.
5. Recolour the enemy battle sprite (start with a static recolour, then an animated one like Prismatic hue cycling).
**Not in V1:** runs, referee, cards, events, Vault, heat levels, UI polish.
 
**Suggested order:** do a quick spike on **step 5 (sprite recolour) early**, because it's the riskiest. If it can't be done on DS, decide early whether to fall back to GBA for visuals.
 
---
 
## 6. Later roadmap (rough)
1. V1: the Prismatic test
2. Variant system complete (all tiers, reveal moment, Vault storing finds)
3. Runs and referee (encounter rule, fainted = dead, level caps, run end)
4. The draft after badges
5. Route events, golden runs
6. Heat levels, boss modifiers, relics, seeded runs
7. More games: Black 2, BW1, Gen 4, FireRed/Emerald (GBA via mGBA Lua scripting)
8. Optional hardware: an ESP32 desk gadget that lights up for rare finds
---
 
## 7. Resolved baseline decisions
- Variants are primarily cosmetic and collectible; any future perks are modest, optional run/meta effects rather than inherent tier abilities.
- Faints are permadeath by default. A scarce, explicitly earned revive effect is the only exception.
- A run covers the full main story through the Champion, with badges as progress milestones.
- Keep the six current tier names and their relative rarity gaps. Baseline odds are 1/125, 1/625, 1/3,125, 1/6,250, 1/12,500 and 1/62,500 respectively, for 1.0176% combined.
- Use the Tauri + SvelteKit app with embedded melonDS for playable sessions; keep the RetroArch bridge as the existing live data path until its replacement is ready.
- The backend owns run time and emits `run:update` once per second; the frontend does not keep an independent authoritative clock.

### Unblocked work (frontend-only)
These tasks can proceed before the embedded emulator becomes a dashboard data source. They must not imply that embedded gameplay is already synchronized with the run HUD.

- [x] **Separate player controls from diagnostics.** Move GPU palette flood/probe tools out of the normal Emulator controls into an explicit developer-only diagnostics area. Keep pause, speed, input, and save actions in the player-facing surface.
- [x] **Persist view preferences.** Remember dashboard compact mode and Emulator canvas scale across app restarts using local UI storage; no backend or run-state changes are needed.
- [x] **Accessibility pass.** Verify keyboard focus, readable status changes, accessible names, and reduced-motion behavior across the setup screen and Emulator controls.
- [ ] **Resolve warning presentation copy.** Decide whether a rule warning should be repeated in both the dashboard and game window, and finalize the user-facing wording. The event contract currently leaves this open.

### Defer until session unification
Embedded game telemetry in the dashboard, starting a run from an embedded save, dashboard pause/speed controls, and automatic battle recoloring all depend on the shared game-session source. Keep these together as one cross-layer task rather than building a second, partially connected dashboard path.
 
## 8. Constraints and notes
- Legal: use a White 2 copy dumped from my own cartridge; never commit ROMs, BIOS/firmware files, or save files to the repo. Add them to `.gitignore`.
- No "Poké"/"Pokémon" in the project name.
- I'm new to programming, so explain steps clearly, keep setup simple, and prefer small, testable increments.
 