# Dernier Souffle — Étape 1 « Fondation » Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** walk on the 600 m island in first person, in a rustx application, with movement and collisions decided by a pure Rust core.

**Architecture:** `game-core` (pure Rust) owns the map and the player and advances at a fixed 30 Hz. The rustx app runs it on a task thread, feeds it validated commands from the page and pushes JSON snapshots back; the map is written once to files the page fetches. The page (Three.js) only draws and reads input.

**Tech Stack:** Rust 2024 (cargo 1.99), `rustx-app` 0.5.2 (CLI `rustx` 0.5.0), `serde` + `serde_json`, TypeScript, three ^0.187.0.

**Spec:** `C:\Users\aztra\projects\rustx\docs\superpowers\specs\2026-11-27-battle-royale-design.md`

**Project root:** `C:\Users\aztra\projects\dernier-souffle` (new). All paths below are relative to it.

**Port source (read it, do not modify it):** `C:\Users\aztra\projects\rustx-bench\lib\island.ts` — terrain, places, roads, object layout, shadow bake, cell renderer.

## Global Constraints

- The page decides no game rule: it sends intentions and draws what it receives (spec §6, §7).
- `game-core` depends on `serde` and `serde_json` only; no rustx, no file or network I/O, no `unsafe` (`#![forbid(unsafe_code)]`).
- Fixed step: `TICK_HZ = 30`. One seed (`u64`) determines the whole map and match.
- Every command from the page is validated by the core; invalid input is ignored, never panics.
- No remote content at runtime. Assets are local copies with their `License.txt`.
- Target machine: i3-4000M, Intel HD 4600, 7.4 GB, Windows 10, 1280x720; aim 60 FPS, floor 30.
- Run cargo and rustx from PowerShell (Git Bash's `link` breaks MSVC). Build output stays in the project's `target/`.
- Write text files without a UTF-8 BOM (PowerShell's `Set-Content -Encoding utf8` adds one and breaks Tailwind).
- **No git commit and no push** (the user has not asked). `git init` is allowed; after a task is approved run `git add -A` so the next task's diff is `git diff`.
- Never take screenshots or move/raise windows on the user's desktop. An app window that opens, measures and closes by itself is allowed.
- Comments and identifiers in English; user-facing text in French.

## Review Focus

1. A command with `NaN`, infinity, huge values, wrong types, unknown fields or megabytes of text: ignored or clamped, no panic, no teleport. (Task 3)
2. Window loses focus or pointer lock while keys are held: the player stops. (Task 5)
3. The process stalls (sleep, drag, debugger): the core runs at most 5 catch-up ticks, then resynchronises. (Task 4)
4. Walking into the sea or the map edge: the player is stopped, never falls out of the world. (Task 3)
5. Spawn or landing inside an object: the spawn point is free of colliders, and a player placed inside one is pushed out. (Tasks 2, 3)

---

## File Structure

```
Cargo.toml                    workspace + app package
src/main.rs                   window
src/bridge.rs                 sim task: pacing, inbox, map export
app/page.rsx                  state `snapshot`, starts the task, hands props to <Game/>
components/Game.tsx           React shell: canvas host, HUD, auto measurement
lib/render.ts                 Three.js world built from the exported map
lib/input.ts                  keyboard / pointer lock -> command objects
crates/game-core/
  Cargo.toml
  models.csv                  generated: id,min_x,min_y,min_z,max_x,max_y,max_z
  src/lib.rs rng.rs terrain.rs catalog.rs map.rs player.rs world.rs protocol.rs
tools/catalog.mjs             reads the GLB files, writes models.csv
assets/map/  assets/ground/grass.jpg     copied from rustx-bench/assets
```

---

### Task 1: Project, RNG and terrain

**Files:**
- Create: project via `rustx new dernier-souffle` (run in `C:\Users\aztra\projects`), `Cargo.toml` (add `[workspace] members = ["crates/game-core"]` and the path dependency), `crates/game-core/{Cargo.toml,src/lib.rs,src/rng.rs,src/terrain.rs}`, `.gitignore` (`target/`, `node_modules/`, `.rustx/`)
- Test: unit tests inside `rng.rs` and `terrain.rs`

**Interfaces — Produces:**
```rust
pub const TICK_HZ: u32 = 30;  pub const DT: f32 = 1.0 / 30.0;
pub struct Rng(u64);                       // splitmix64
impl Rng { pub fn new(seed: u64) -> Self; pub fn next_f32(&mut self) -> f32 /* [0,1) */; pub fn below(&mut self, n: usize) -> usize; }
pub const HALF: f32 = 300.0;  pub const STEP: f32 = 2.0;  pub const N: usize = 301;
pub struct Place { pub key: u8, pub name: &'static str, pub x: f32, pub z: f32, pub r: f32, pub h: f32 }
pub const PLACES: [Place; 7];  pub const ROADS: [(usize, usize); 9];   // values copied from island.ts
pub struct Terrain { heights: Vec<f32> }   // N*N, row = z, column = x
impl Terrain { pub fn generate(seed: u64) -> Self; pub fn height(&self, x: f32, z: f32) -> f32 /* bilinear, clamped to the grid */; pub fn heights(&self) -> &[f32]; }
pub fn road_distance(x: f32, z: f32) -> f32;
```

- [ ] **Step 1: Write the failing tests**
```rust
#[test] fn same_seed_same_sequence() { let (mut a, mut b) = (Rng::new(7), Rng::new(7)); for _ in 0..100 { assert_eq!(a.next_f32(), b.next_f32()); } }
#[test] fn next_f32_stays_in_range() { let mut r = Rng::new(1); for _ in 0..10_000 { let v = r.next_f32(); assert!((0.0..1.0).contains(&v)); assert!(r.below(5) < 5); } }
#[test] fn terrain_is_deterministic() { assert_eq!(Terrain::generate(11).heights(), Terrain::generate(11).heights()); }
#[test] fn places_are_flat_and_dry() { let t = Terrain::generate(11); for p in &PLACES { assert!((t.height(p.x, p.z) - p.h).abs() < 0.2, "{}", p.name); } }
#[test] fn map_border_is_sea() { let t = Terrain::generate(11); for i in -30..=30 { let v = i as f32 * 10.0; assert!(t.height(v, -300.0) < 0.0 && t.height(v, 300.0) < 0.0); } }
#[test] fn height_clamps_outside_the_grid() { let t = Terrain::generate(11); assert_eq!(t.height(1e9, 0.0), t.height(300.0, 0.0)); assert!(t.height(f32::NAN, 0.0).is_finite()); }
```
- [ ] **Step 2:** `cargo test -p game-core` — Expected: compile error / FAIL.
- [ ] **Step 3: Implement** `rng.rs` (splitmix64) and `terrain.rs`, porting `hash`, `vnoise`, `fbm`, `roadAt`, `rawHeight` from `island.ts`. The seed offsets the noise lattice.
- [ ] **Step 4:** `cargo test -p game-core` — Expected: PASS. Then `rustx build --release` from the project root — Expected: `Finished` (the template page still builds with the workspace).
- [ ] **Step 5:** `git init` (first time), `git add -A`.

---

### Task 2: Model catalog and island layout

**Files:**
- Create: `tools/catalog.mjs`, `crates/game-core/models.csv`, `crates/game-core/src/{catalog.rs,map.rs}`, `assets/map/` and `assets/ground/grass.jpg` (copy from `C:\Users\aztra\projects\rustx-bench\assets\`)
- Modify: `crates/game-core/src/lib.rs`

**Interfaces — Consumes:** `Rng`, `Terrain`, `PLACES`, `road_distance`.
**Produces:**
```rust
pub struct Model { pub id: String, pub min: [f32; 3], pub max: [f32; 3] }
pub struct Catalog { pub models: Vec<Model> }
impl Catalog { pub fn builtin() -> Self /* include_str!("../models.csv") */; pub fn index(&self, id: &str) -> Option<u16>; }
pub struct Object { pub model: u16, pub x: f32, pub y: f32, pub z: f32, pub rot: f32, pub scale: f32, pub level: u8 }
/// Vertical box, rotated about Y by `rot` (same convention as three.js `rotation.y`).
pub struct Collider { pub x: f32, pub z: f32, pub hx: f32, pub hz: f32, pub rot: f32, pub y0: f32, pub y1: f32 }
pub struct Map { pub terrain: Terrain, pub catalog: Catalog, pub objects: Vec<Object>, pub colliders: Vec<Collider> }
impl Map { pub fn generate(seed: u64) -> Self; pub fn near(&self, x: f32, z: f32) -> impl Iterator<Item = &Collider>; /* 16 m spatial grid: returns every collider that can touch a 2 m disc at (x,z) */ pub fn spawn_point(&self) -> [f32; 3]; /* outside the south gate of the fortress, free of colliders */ }
```
Collider rules (from the spec's "boîtes de collision"): level 0 objects → their scaled bounding box; level 1 objects → same, except trees (`nature/tree_*`) which get a 0.5 m x 0.5 m trunk box; level 2 objects, docks and boats → no collider. `models.csv` bounds include every node transform of the GLB.

- [ ] **Step 1:** Write `tools/catalog.mjs`: for every `assets/map/<kit>/*.glb`, parse the JSON chunk, compose node matrices (translation, rotation quaternion, scale, matrix), take the union of the transformed POSITION accessor min/max corners, write `id,min_x,min_y,min_z,max_x,max_y,max_z` sorted by id. Run `node tools/catalog.mjs` — Expected: 114 data lines.
- [ ] **Step 2: Write the failing tests**
```rust
#[test] fn catalog_loads() { let c = Catalog::builtin(); assert_eq!(c.models.len(), 114); let w = c.index("castle/wall").unwrap() as usize; assert!(c.models[w].max[1] > c.models[w].min[1]); assert!(c.index("nope").is_none()); }
#[test] fn map_is_deterministic_and_populated() { let (a, b) = (Map::generate(11), Map::generate(11)); assert_eq!(a.objects.len(), b.objects.len()); assert!(a.objects.iter().zip(&b.objects).all(|(p, q)| p.model == q.model && p.x == q.x && p.z == q.z)); assert!(a.objects.len() > 1500); }
#[test] fn every_object_is_inside_the_map() { let m = Map::generate(11); assert!(m.objects.iter().all(|o| o.x.abs() <= 300.0 && o.z.abs() <= 300.0 && o.y.is_finite())); }
#[test] fn spawn_is_free() { let m = Map::generate(11); let [x, y, z] = m.spawn_point(); assert!(y >= m.terrain.height(x, z) - 0.01); assert!(m.near(x, z).all(|c| !c.touches_disc(x, z, 0.6) || y >= c.y1 || y + 1.8 <= c.y0)); }
#[test] fn fortress_gates_are_open() { let m = Map::generate(11); for (x, z) in [(0.0, 36.0), (0.0, -36.0), (36.0, 0.0), (-36.0, 0.0)] { assert!(m.near(x, z).all(|c| !c.touches_disc(x, z, 1.0)), "gate {x} {z}"); } }
#[test] fn near_agrees_with_brute_force() { let m = Map::generate(11); let mut r = Rng::new(3); for _ in 0..500 { let (x, z) = (r.next_f32() * 500.0 - 250.0, r.next_f32() * 500.0 - 250.0); let brute = m.colliders.iter().filter(|c| c.touches_disc(x, z, 2.0)).count(); assert_eq!(m.near(x, z).filter(|c| c.touches_disc(x, z, 2.0)).count(), brute); } }
```
`Collider::touches_disc(&self, x: f32, z: f32, radius: f32) -> bool` is part of this task's interface.
- [ ] **Step 3:** `cargo test -p game-core` — Expected: FAIL.
- [ ] **Step 4: Implement** `catalog.rs` and `map.rs`, porting `layout()`, `put`, `stack` from `island.ts` (same places, scales, counts; the random sequence may differ). `near` must not return a collider twice.
- [ ] **Step 5:** `cargo test -p game-core` — Expected: PASS. `git add -A`.

---

### Task 3: Commands, player movement, collisions, world

**Files:**
- Create: `crates/game-core/src/{player.rs,world.rs,protocol.rs}`
- Modify: `crates/game-core/src/lib.rs`, `crates/game-core/src/map.rs` (add `Map::set_colliders`)

**Interfaces — Consumes:** `Map`, `Collider`, `Terrain`, `DT`.
**Produces:**
```rust
#[derive(Clone, Copy, Default)] pub struct Command { pub seq: u32, pub forward: f32, pub strafe: f32, pub yaw: f32, pub pitch: f32, pub sprint: bool, pub jump: bool }
impl Command { pub fn sanitized(self) -> Option<Command> }   // None if any float is not finite; forward/strafe clamped to [-1,1]; pitch to [-1.5,1.5]; yaw wrapped to [-PI,PI]
pub fn parse_command(text: &str) -> Option<Command>;          // protocol.rs: rejects text longer than 256 bytes; JSON {"seq","f","s","yaw","pitch","sprint","jump"}; unknown fields rejected; result already sanitized
pub struct Player { pub pos: [f32; 3] /* feet */, pub vy: f32, pub yaw: f32, pub pitch: f32, pub on_ground: bool }
pub fn step_player(p: &mut Player, c: &Command, map: &Map);  // exactly one tick of DT
pub struct World { pub map: Map, pub player: Player, pub tick: u64, command: Command }
impl World { pub fn new(seed: u64) -> Self; pub fn submit(&mut self, c: Command) /* keeps it only if seq is newer */; pub fn step(&mut self); pub fn snapshot(&self) -> String /* {"tick","seq","pos":[x,y,z],"ground"} */ }
```
Movement values: walk 4.5 m/s, sprint 7.0 m/s (only when `forward > 0`), diagonal speed not larger than straight, jump speed 4.8 m/s, gravity 14 m/s², body radius 0.4 m, height 1.8 m, step up 0.45 m. Forward is `(-sin yaw, -cos yaw)`, right is `(cos yaw, -sin yaw)`. A jump happens on the tick where `jump` is true and the player is on the ground; holding it does not chain jumps. Ground = the higher of the terrain and the tops of boxes under the body that are at most `step up` above the feet. A move is refused (axis by axis) where terrain height is below -1.0 or `|x|` or `|z|` exceeds 298. Horizontal moves longer than 0.2 m are sub-stepped; penetration is resolved up to 3 passes.

- [ ] **Step 1: Write the failing tests** (a helper `flat_world()` builds a `World` from seed 11 and clears `map.colliders`, rebuilding the grid through `Map::set_colliders(&mut self, Vec<Collider>)`, also part of this task)
```rust
#[test] fn rejects_non_finite() { assert!(Command { forward: f32::NAN, ..Default::default() }.sanitized().is_none()); assert!(Command { yaw: f32::INFINITY, ..Default::default() }.sanitized().is_none()); }
#[test] fn clamps_cheated_speed() { let c = Command { forward: 1e9, strafe: -50.0, pitch: 9.0, ..Default::default() }.sanitized().unwrap(); assert_eq!((c.forward, c.strafe, c.pitch), (1.0, -1.0, 1.5)); }
#[test] fn parser_survives_garbage() { for t in ["", "{", "null", "[1,2]", r#"{"seq":-1}"#, r#"{"seq":1,"f":"a","s":0,"yaw":0,"pitch":0,"sprint":false,"jump":false}"#, r#"{"seq":1,"f":1,"s":0,"yaw":0,"pitch":0,"sprint":false,"jump":false,"pos":[0,0,0]}"#] { assert!(parse_command(t).is_none(), "{t}"); } assert!(parse_command(&"x".repeat(5_000_000)).is_none()); }
#[test] fn walks_at_walking_speed() { let mut w = flat_world(); let a = w.player.pos; w.submit(Command { seq: 1, forward: 1.0, ..Default::default() }); for _ in 0..30 { w.step(); } let d = ((w.player.pos[0]-a[0]).powi(2) + (w.player.pos[2]-a[2]).powi(2)).sqrt(); assert!((d - 4.5).abs() < 0.2, "{d}"); }
#[test] fn diagonal_is_not_faster() { /* forward 1 and strafe 1 for 30 ticks: distance <= 4.7 */ }
#[test] fn wall_stops_the_player() { /* box hx=5, hz=0.2, 2 m in front, y0..y1 covering the body: after 90 sprinting ticks the player's centre is at least 0.4 m short of the box face */ }
#[test] fn low_box_is_stepped_on_high_box_is_not() { /* top 0.4 above feet: ends on top (pos.y == y1 ± 0.01); top 1.0: blocked */ }
#[test] fn jumps_once_and_lands() { /* hold jump 60 ticks: apex between 0.6 and 1.0 m, then on_ground and no second take-off */ }
#[test] fn cannot_enter_the_sea_or_leave_the_map() { /* for 8 yaw directions sprint 3000 ticks: terrain under the player >= -1.0 and |x|,|z| <= 298 at every tick */ }
#[test] fn pushed_out_when_inside_a_box() { /* box centred on the player: after 1 tick touches_disc(pos, 0.39) is false */ }
#[test] fn stale_commands_are_ignored() { /* submit seq 5 forward, then seq 4 backward: player still moves forward */ }
#[test] fn replay_is_identical() { /* two World::new(11), same 600 scripted commands: equal pos bits */ }
#[test] fn real_map_walk_never_penetrates() { /* World::new(11), 20_000 ticks of seeded random commands: after every tick no collider overlapping the body vertically satisfies touches_disc(pos, 0.35) */ }
```
Write each commented test out fully before implementing.
- [ ] **Step 2:** `cargo test -p game-core` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** `cargo test -p game-core` — Expected: PASS, no warnings. `git add -A`.

---

### Task 4: rustx bridge

**Files:**
- Create: `src/bridge.rs`
- Modify: `src/main.rs`, `app/page.rsx`, `Cargo.toml`
- Reference: `C:\Users\aztra\projects\silo\app\layout.rsx:34-41` (task thread + `alive.post`), `C:\Users\aztra\projects\rustx\crates\rustx-webview\src\files.rs` (`rustx::files::url` grants one file and returns its page URL)

**Interfaces — Consumes:** `World`, `parse_command`, `Command`, `PLACES`.
**Produces:**
```rust
pub const SEED: u64 = 11;
pub fn command(text: &str);                 // called by the page's closure: parse_command, keep the newest in a Mutex inbox
pub fn take() -> Option<Command>;
pub struct Pacer { .. }  impl Pacer { pub fn new(now: Instant) -> Self; pub fn due(&mut self, now: Instant) -> u32; }  // ticks to run: at most 5, then the clock resynchronises
pub fn export_map(map: &Map) -> std::io::Result<(PathBuf, PathBuf)>;  // %TEMP%\dernier-souffle\heights.bin (N*N f32 little endian) and map.json {"spawn":[x,y,z],"models":[ids],"objects":[[model,x,y,z,rot,scale,level],...]}
// the loop itself lives in the closure given to `task(...)` in app/page.rsx or in a `bridge::run` it calls, with the
// handle that closure receives (read its type in rustx): build the World, export the map, post its URLs once, then
// loop while the handle is alive: submit take(), step due() times, post the snapshot after stepping, sleep to the next tick
```
Tests that use the global inbox share one test lock, because tests run in parallel.
`app/page.rsx` holds `let mut snapshot: String`, `let mut heights_url: String`, `let mut map_url: String`, `let mut assets_url: String` and passes them to `<Game .../>` with `onCommand={move |v: rustx::Value| crate::bridge::command(&v.text())}`, plus `auto={std::env::var("DS_AUTO").unwrap_or_default()}` and `onResult` writing `auto-results.json`. The big map is never a prop (props are serialised at every render).

- [ ] **Step 1: Write the failing tests** in `bridge.rs`
```rust
#[test] fn pacer_runs_one_tick_per_period() { let t = Instant::now(); let mut p = Pacer::new(t); assert_eq!(p.due(t + Duration::from_millis(34)), 1); assert_eq!(p.due(t + Duration::from_millis(35)), 0); assert_eq!(p.due(t + Duration::from_millis(101)), 2); }
#[test] fn pacer_caps_catch_up_after_a_stall() { let t = Instant::now(); let mut p = Pacer::new(t); assert_eq!(p.due(t + Duration::from_secs(10)), 5); assert_eq!(p.due(t + Duration::from_secs(10)), 0); }
#[test] fn inbox_keeps_the_newest_valid_command() { command(r#"{"seq":1,"f":1,"s":0,"yaw":0,"pitch":0,"sprint":false,"jump":false}"#); command("garbage"); assert_eq!(take().unwrap().seq, 1); assert!(take().is_none()); }
#[test] fn export_writes_the_whole_grid() { let (h, m) = export_map(&Map::generate(SEED)).unwrap(); assert_eq!(std::fs::metadata(h).unwrap().len(), 301 * 301 * 4); assert!(std::fs::read_to_string(m).unwrap().starts_with('{')); }
```
A `jump` seen in any command received between two ticks must survive coalescing (OR it into the newest command) — add `#[test] fn a_short_jump_press_is_not_lost()`.
- [ ] **Step 2:** `cargo test` — Expected: FAIL.
- [ ] **Step 3: Implement.** Until Task 5, `components/Game.tsx` is a placeholder showing the latest `snapshot` as text.
- [ ] **Step 4:** `cargo test` — Expected: PASS. `rustx build --release` — Expected: `Finished`.
- [ ] **Step 5:** `git add -A`.

---

### Task 5: Renderer, input and acceptance measurement

**Files:**
- Create: `lib/render.ts`, `lib/input.ts`
- Modify: `components/Game.tsx`, `package.json` (add `three` and `@types/three` `^0.187.0`), `app/page.rsx` if props change

**Interfaces — Consumes:** props of Task 4; snapshot JSON `{"tick","seq","pos":[x,y,z],"ground"}`; command JSON of `parse_command`.
**Produces:** `createRenderer(host: HTMLElement, data: {heights: Float32Array, map: MapJson, assets: string}): Promise<{ push(snapshot): void, frame(yaw: number, pitch: number, now: number): void, stats(): {calls: number, triangles: number}, dispose(): void }>`; `createInput(target: HTMLElement): { command(seq: number): CommandJson, yaw: number, pitch: number, dispose(): void }`.

Behaviour:
- `render.ts` ports from `island.ts`: cells and per-material merging, three detail levels (280/180/100 m), ground colours with the baked sun shadows, water, sky, fog. Objects come from `map.json`; nothing is placed by the page. `near` plane 0.1.
- Camera at the feet position + 1.65 m, interpolated between the last two snapshots (one tick of delay); yaw/pitch come straight from the mouse.
- Input: click takes pointer lock; movement uses `event.code` (`KeyW/KeyA/KeyS/KeyD`, which is ZQSD on AZERTY), `Shift` sprint, `Space` jump. On `blur`, `pointerlockchange` (released) or `visibilitychange`, all keys are cleared and a stop command is sent.
- A command is sent 30 times per second.
- HUD in French: FPS, snapshots per second, delay between sending a `seq` and the first snapshot carrying it, place name; a line "Cliquez pour jouer".
- With `auto` non-empty: after load, send scripted commands for 20 s (walk through the south gate: forward with yaw 0 from the spawn, then turn and sprint), then report `{"fps","snapshotsPerSecond","delayMsMedian","delayMsP95","distance","calls","triangles","error"?}` through `onResult`.

- [ ] **Step 1:** Implement `input.ts`, `render.ts`, `Game.tsx`.
- [ ] **Step 2:** `rustx build --release` — Expected: `Finished`.
- [ ] **Step 3: Acceptance run** (PowerShell, from the project root): set `$env:DS_AUTO="1"`, start `target\release\dernier-souffle.exe` with the project root as working directory, wait for `auto-results.json` (at most 120 s), stop the process, remove the variable. Expected: no `error`; `snapshotsPerSecond >= 28`; `fps >= 55`; `delayMsMedian <= 80`; `distance >= 40`. If a threshold fails, report the numbers; do not change the thresholds.
- [ ] **Step 4:** `cargo test` still passes. `git add -A`.
