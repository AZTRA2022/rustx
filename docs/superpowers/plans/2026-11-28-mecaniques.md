# Dernier Souffle — mechanics and playable game (night of 2026-11-28)

**Spec:** `docs/superpowers/specs/2026-11-28-mecaniques-design.md` (state machines, blocking
table §4, values §5, commands and snapshot §6, code changes §7), approved by the user on
2026-11-28 ("the mechanics must also be implemented"), and
`docs/superpowers/specs/2026-11-27-battle-royale-design.md` (security §7).

**Rulings on the design's open questions:** lean on A/E held (no auto lean); 100 health +
3 plates of 50, regeneration after 150 ticks; prone deferred (not implemented, `KeyX`
unused); aim held, crouch toggled. **Priority set by the user:** environment quality,
mechanics, animation; then GUI; breadth (bots, loot, gas) last and cut first.

**Project:** `C:\Users\aztra\projects\dernier-souffle` (everything staged, no commit).

## Global Constraints
- The core is the only authority: fixed 30 Hz step, durations in whole ticks, deterministic
  (same seed and commands give the same match). The page is untrusted and decides no rule.
- Every command validated by the core: JSON object of at most 256 bytes, no unknown field,
  finite bounded numbers, unknown bit rejects the command, rising `seq`; invalid input is
  ignored and never panics. Keep a random/absurd command test on the new fields.
- `game-core`: `serde` and `serde_json` only, no rustx, no I/O, `#![forbid(unsafe_code)]`.
- No remote content at runtime. Comments and identifiers in English, user text in French.
- Skin independent: sizes, eye height, hit shapes and timings are core constants.
- Values marked proposition in the design §5 are used as written; keys are those of §6
  (physical `event.code`).
- Every slice leaves the game playable: update the page enough to try the new mechanic
  (key binding, camera effect, one HUD line) with simple visuals.
- Write tests first. cargo, npm, rustx from PowerShell. UTF-8 without BOM. No git commit or
  push. Never capture the desktop or move windows.
- **Heavy-job lock** `C:\Users\aztra\projects\ds-assets\spike\HEAVY.lock`: required around
  `rustx build`, Blender and any app launch or measurement (create only if absent, delete
  when done, wait if held). `cargo test -p game-core` and `tsc` may run without it.
- After a successful release build, copy the exe to `play\dernier-souffle.exe` (git-ignored)
  so a working build always exists; never leave `play\` with a broken one.

## Review Focus
1. Brief presses between two ticks are never lost, and a press is consumed once even when the
   core catches up several ticks.
2. No state change before its commit tick when an action is cancelled; ammo, grenades, stims
   and plates are conserved.
3. No rising under a ceiling, no leaning or moving through a wall.
4. A cheating page cannot shorten a duration or gain stock.
5. Focus or pointer-lock loss releases every held input (a held grenade is thrown, per §3).

---

### Task 1: Held/pressed commands, crouch, eye height
`protocol.rs` replaces `sprint`/`jump` by `b` (held) and `p` (pressed) `u16` bit fields with
all actions of §6 reserved; `bridge.rs` ORs them between ticks; crouch (toggle, headroom
check, eye and body height over 6 ticks, speed 2.5); snapshot gains `me` (eye, movement
state and progress) in integers as §6; page: `KeyC`, camera uses the received eye height.
Measure the snapshot stream: report size and snapshots per second in the auto run.
Done when: no press is lost; no rising under a ceiling; auto run thresholds of the
foundation plan Task 5 still pass.

### Task 2: Sprint, tactical sprint, slide
§3 and §5: double press for tactical sprint, endurance with delay and refill, slide (locked
direction, 9.0 to 3.0 m/s, duration, cooldown, cancel by crouch or jump), never into a wall.
Page: field-of-view and camera drop/tilt driven by core state, HUD stamina bar.

### Task 3: Weapons table, swap, reload, aim, sprint-to-fire
New `weapons.rs` (const table of §5, four categories) and `hands.rs`; two slots; fire
consumes a round at a cadence (state your cadence values as propositions); tactical and empty
reload with commit at 70 %; swap with the reversal rule; aim gauge; sprint-to-fire timer;
blocking table §4 for these actions, each cell tested. Export the duration table once to the
page. Page: weapon placeholder in view with procedural motion for each state, muzzle flash,
crosshair that hides while aiming, ammo HUD.

### Task 4: Segment query and lean
`map.rs`/`terrain.rs`: segment against oriented boxes and terrain returning point and normal,
compared with brute force in tests. Lean (§3, §5): gauge, eye and hit shapes shift together,
stopped before the head enters a box. Page: camera offset and roll from the core value.

### Task 5: Grenade
New `projectile.rs`: pin, cook, throw, flight by segments, bounce, rest, fuse, explosion
with line of sight to head/torso/feet; death while cooking drops it. Damage applies to the
player (self damage) and any dummy. Page: arc of the hand, grenade model or sphere, blast
effect, camera shake.

### Task 6: Health, armour plates, stim, regeneration, targets and shooting
§3, §5: health 100, plates 3 × 50, stim and plate with commit ticks, regeneration;
static target dummies on the map (fixed core hit shapes: head, torso, legs); hitscan fire
using the segment query, damage per weapon (state them as propositions); death and restart.
Page: damage feedback, hit marker, health/armour/stock HUD.

### Task 7: Interface
French lobby (play, settings: mouse sensitivity, graphics effects, key list), pause on
pointer-lock loss, HUD layout inspired by modern battle royales with original design
(health and plates bottom left, ammo bottom right, compass top, kill/hit feed), end screen
(victory when all targets are down, death) with restart, local sounds only if licensed.
Settings persisted with validation on read.

### Task 8: Quality arena (after the spike passes review)
Port the spike's scene loader and effects from `rustx-bench` into the game; the street corner
becomes the starting arena. `bridge.rs` reads and validates `scene.json` (size caps, finite
numbers, counts) and passes the boxes to the core (`game-core` stays free of I/O). The old
island stays available as a fallback. Auto run measures ms per frame in the arena.

### Revision 2026-11-28 (after the user played the build)
The user's priorities, in order: **hands and full-body animation** (every joint, fluid,
realistic), then **materials**, then **secondary physics** (gravity, recoil, momentum,
impact). Order: finish Task 4, then 9a, 9b, 9c, 10, 11. Tasks 6, 5 and 7 (health and
targets, grenade, menus) come after.

### Task 9s: Weapon data sheets (after Task 4, before 9b)
Design §13. Move the const table of `weapons.rs` into one JSON file per weapon, embedded with
`include_str!`, validated (bounds, no unknown field) at start and by tests; blocks identity,
ammunition, fire (cadence in tenths of a tick), handling and presentation; the page receives
the presentation and durations once. Attach the four models of `ds-assets\armes-vehicules-ui`
(licences registered) in place of the boxes. Recoil, spread, ballistics and damage blocks come
with Tasks 11 and 6. Adding a weapon needs no rule change.
The presentation block holds the sockets (grip, foregrip, magazine well, sight, muzzle) and
the first-person pose timelines used by 9b. Each model needs a separate magazine node: list the
nodes (`ds-assets\rig\tools\glb.py`) and split it out in Blender where missing.

### Task 9a: Animation clips on the canonical rig
Retarget the extra Mixamo clips (`Downloads\assets-jeu\mixamo\anims\extra`) with the tools
of `ds-assets\rig`; check each on Swat (grip, loop seams, finger motion, mantle height);
record event frames (magazine out and in) in `clips.json`; render first-person previews from
the head camera.

### Task 9b1: First-person arms, two-bone IK, fingers, locomotion states
9a showed that full-body captures put the hands out of view in first person; they serve only
the third-person body (rig report `ds-assets\rig\report-clips.md`: left-hand gap about 10 cm,
forearm up to 116 degrees from the pack aim, right hand never visible at hip, cut shoulder
seen as a dark slab). First person is authored: keyed poses driven by the core's state and
progress. Rig rules: `ds-assets\rig\CONTRACT.md` sections 4 and 9.
- **Arms:** `ds-assets\rig\out\skins\swat_fp_arms.glb` (the reference skin), copied to
  `assets/characters/`. It is Mixamo content: git-ignored (`/assets/characters/`), usable in
  the game, never published; add a registry line. Without the file the game still runs, with
  weapons and no arms.
- Arms render in the weapon camera (55 degrees) and layer, anchored to the camera as in
  contract section 9 (`socket_fp_camera`). The arm rig is **not** a child of the weapon group
  (recoil and sway must not drag the shoulders); the IK targets are. They hide with the weapon
  when the scope picture shows.
- **IK:** two-bone on `LeftArm`/`LeftForeArm` and the right pair, elbow pole vectors, wrist
  limits, no non-finite value for any target. Right palm on `grip`, left palm on `support`,
  read from the weapon sheets (not `rig\weapons.json`). Pistol: two-hand grip, the left elbow
  never crosses the right arm.
- **Fingers:** grip pose (right) and support pose (left) on every finger joint, per weapon
  where needed; the trigger finger lies along the trigger.
- **States:** hip, aim, walk, run, sprint, tactical sprint, crouch. Hip framing as the
  reference `ds-assets\references\04-fp-weapon-inspect-valley.webp` (view only): gun low
  right, canted, both arms seen. The cut shoulder never enters the frustum.
- **Pose data:** page side, `lib/poses.ts`, keyed by weapon id with a category default
  (the core decides no pose; the sheet schema does not change).
- **Acceptance:** `check.mjs` asserts for all four weapons and every state that both palms are
  within 1.5 cm of their sockets, both hand bones project inside the frame, no cut-shoulder
  vertex is in the frustum, and wrist and elbow limits hold. The auto mode writes one downscaled
  image per state (validated fixed names, auto mode only, under the 6 MB cap each) and **fails**
  if a hand is out of frame or an image is refused. Report frame time before and after.

**Rejected by the user on 2026-11-28** (render "catastrophic"): the acceptance measured contact,
not framing, and reference 04 is an inspect shot. Rework brief: `task-9b1r-brief.md` in the
dernier-souffle SDD workspace (hip references 01, 02, 03; arm coverage and elbow checks; finger
wrap against the weapon mesh). Task 9b2 waits for the user's framing approval.

### Task 9b2: Action animations (after 9b1)
Split in two (at most three items per agent). Both: page only, no core or snapshot change
(`hands`/`hstep`/`empty` drive reload, draw and holster; `move`/`step` the slide; a change from
`Air` to a ground state is the landing; `shots` the trigger); if a core change seems needed, stop
and say so. The 9b1 rework checks keep passing at the start and end of every action (framing
boxes, raw arm coverage, upper arms out of frame, visible left glove, grip against the mesh).
Auto mode writes one sheet per action sampled along its progress (rows: weapons; columns:
samples), looked at beside references 01, 02, 03 before the user sees anything. New checks:
palm within 2 cm of what it carries, hands out of frame only while fetching below, bounded hand
movement between frames (no snap), no non-finite value.

#### Task 9b2a: Reload, trigger, cancel blends
- Tactical and empty reload: left hand leaves the support (`hand_off`), takes the magazine node
  out, brings it back seated exactly at the core's 70 % commit, empty reload adds the bolt or
  slide action per weapon (`levier_armement` on corbeau, `culasse` on the others), hand back
  (`hand_on`); wrists, elbows and fingers move through each key.
- Trigger squeeze per shot.
- Cancelled actions blend back from the current pose, never snap.

#### Task 9b2b: Draw, holster, slide, jump and landing
- Draw and holster from below the screen; slide; jump and landing arm poses (the camera landing
  dip stays in 9c). Hands may leave the frame only on the first and last frames of draw and
  holster.

### Task 9c: Motion layers
Procedural layers over the clips, page only: inertia and sway when turning, starting and
stopping, breathing, step bob, landing dip, visual recoil kick. Replace the flat yellow muzzle
flash (placeholder seen in `auto-weapons.png`) with a textured, short flash that lights the
weapon.

### Task 10: Materials
Weapon and gloves/arms: correct metalness and roughness, environment light on the view
model, wear. Scene: 2K textures in compressed formats where measured affordable, grime and
edge wear, denser grass, repair patches and interior fill fixed, non-repeating far skyline.
CC0 or CC BY only; measure milliseconds and memory.

### Task 11: Secondary physics (design §12 approved 2026-11-28, "ok physique")
Three tasks, in order. Values from the "proposed" column of
`docs/superpowers/research/2026-11-28-reference-warzone.md`; per-weapon values go in the
weapon sheets (§13). No physics engine, no penetration, no ragdoll.
- **11a Recoil and spread:** the core applies each weapon's recoil pattern to the view and
  sends it in the snapshot (the page cannot remove it, the mouse compensates it); return to
  rest; deterministic spread cone (aim, movement, jump, slide). Page: camera follows, weapon
  kick, crosshair opening.
- **11b Momentum:** acceleration and braking over a few steps, weak air control, slow-down
  after a landing; movement speeds of the research (sprint 6.9, tactical 7.4, crouch 2.2,
  aim x0.65). Page: weapon momentum and camera shake from core values.
- **11c Ballistics and impacts:** bullets are projectiles with speed and drop, advanced step
  by step with the segment query (no thin wall crossed), bounded number alive; impact events
  (point, normal, material) bounded per snapshot (4 KB cap holds). Page: decals, dust,
  sparks, wood chips, tracers, casings, with fixed pools.
- Fall damage, flinch and death (rig clip with ground offset) come with Task 6, which hits
  targets with these projectiles instead of hitscan.

### Task 9 remainder
Animated full-body dummies, with Task 6.
