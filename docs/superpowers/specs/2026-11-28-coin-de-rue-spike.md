# Street-corner spike (throwaway) — brief shared by all agents

Approved by the user on 2026-11-28 (approach 1: hybrid, precomputed lighting). The user is
asleep; when in doubt, **the look of Call of Duty: Warzone in-game screenshots is the target**.
It is a spike: throwaway, no formal tests, but honest measurements. It precedes the step-2
quality district; it is not the district.

## What the user judges in the morning
One street corner seen in first person: textured ground **with grass**, road and sidewalk,
**one building you can walk into**, a few trees and props, overcast sky, fog, color grading,
one weapon held in view (static, no arms, no animation, no retargeting). Every costly effect
can be switched on and off, and its cost is measured in milliseconds per frame.
Fidelity first (the user chose it over frame rate); apply every measured optimisation.

## Where things live
| What | Path |
|---|---|
| Blender tools and outputs | `C:\Users\aztra\projects\ds-assets\spike\` (`tools\`, `out\`, `previews\`) |
| Existing CC0 assets and registries | `C:\Users\aztra\projects\ds-assets\environment\`, `armes-vehicules-ui\` |
| Reference screenshots (viewing only) | `C:\Users\aztra\projects\ds-assets\references\` |
| Page and app | `C:\Users\aztra\projects\rustx-bench\` (new files `components\Corner.tsx`, `lib\corner*.ts`; keep the existing benches) |
| Measures and captures | `C:\Users\aztra\projects\rustx-bench\corner-results\` |

Never write in `C:\Users\aztra\projects\dernier-souffle`.

## Contract between Blender and the page (`ds-assets\spike\out\`)
- Metres, glTF Y-up. Ground patch about 60 x 60 m centred on the origin. Eye height 1.65 m.
- `block.glb`: static baked geometry (ground, road, sidewalk, building, static props).
  `TEXCOORD_0` = tiling material UV, `TEXCOORD_1` = non-overlapping lightmap UV.
  Materials carry albedo, normal and roughness (1K).
- Lightmap(s): PNG, diffuse **direct + indirect light without the albedo colour**, denoised,
  values divided by `lightmapScale` then sRGB-encoded.
- `scene.json`:
  `{"lightmapScale": number, "lightmaps": [{"file": "x.png", "meshes": ["name", ...]}],
    "colliders": [{"min": [x,y,z], "max": [x,y,z]}],
    "views": [{"name": "street", "pos": [x,y,z], "yaw": rad, "pitch": rad}, ... at least 4,
    one of them inside the building],
    "grass": {"areas": [{"min": [x,z], "max": [x,z]}]}}`
  yaw 0 looks towards -Z.
- The page must verify against current three.js documentation (threejsresources guides or the
  installed `node_modules/three` source) how `lightMap` uses the second UV set
  (`texture.channel`), which colour space to set, the intensity factor matching a Cycles
  diffuse bake (check the factor of PI), and how to avoid adding environment diffuse light a
  second time on baked meshes. Record the finding in a code comment.
- Order: first a **thin slice** (building shell + ground + one bake + shown in the page +
  captured + measured), only then grass, trees, props, weapon, post-processing.

## Look: traits to aim for (extended by `references\TRAITS.md`)
Depth fog; desaturated, cool-leaning palette; filmic contrast; soft contact shadows in
corners and under objects; dense small ground clutter (grass, stones, debris); grime and
wear on walls (no clean flat surfaces); believable scale; overcast sky, never washed-out white.

## Decision (00:40, from the references): broken cloud with a weak, wide sun
This replaces "overcast sky" above. The Warzone shots show textured cloud, a readable but
soft sun and clear shadows.
- Sky: a CC0 partly-cloudy "puresky" HDRI from Poly Haven (1K or 2K) used for the bake, the
  background and the environment, with its background JPG next to it; register it. If the
  HDRI's sun alone gives too weak shadows, add a sun lamp aligned with it, angular size 3-8
  degrees.
- `scene.json` gains `"sun": {"dir": [x,y,z] (towards the sun), "color": [r,g,b], "intensity":
  number}` and `"sky": {"background": "file.jpg", "hdr": "file.hdr"}` (files copied into
  `spike\out`). The page lights non-baked objects with them, consistent with the bake.
- Fog matches the horizon colour; very light inside 60 m; a distant silhouette layer (trees,
  buildings) closes the view.
- Check the captures against the numbers in `references\TRAITS.md` (exposure, saturation).

## Second pass (01:50): vegetation contract, in `ds-assets\spike\out\`
- `vegetation.glb`: one node per kind, origin at the base: `grass_a`, `grass_b` (alpha-test
  clumps, 4 to 40 triangles), `tree_<kind>_lod0`, `tree_<kind>_lod1`, `bush_<kind>`,
  `prop_<kind>`. 1K textures at most.
- `instances.json`: `{"instances": [{"mesh": "tree_fir", "pos": [x,y,z], "yaw": rad,
  "scale": number}], "grass": {"meshes": ["grass_a","grass_b"], "perSquareMetre": number,
  "areas": [{"min": [x,z], "max": [x,z]}], "avoid": [{"min": [x,z], "max": [x,z]}]},
  "hide": ["name prefix of block.glb meshes these replace"]}`.
  `mesh` for a tree is its name without `_lod0`.
- The vegetation agent writes these two files only; it does not edit the block pipeline.
  The page draws instances (levels of detail by distance) and grass, and works unchanged
  while the files are absent.

## Rendering rules
- Grass: instanced, alpha test (no blending), short distance with fade by density.
- Merge static geometry per material; instance repeated objects; levels of detail far away.
- Measure with the synchronous method of `rustx\RESEARCH.md` (ms per frame), not FPS alone.
- Check which compressed texture formats WebView2 reports before using 2K textures widely.
- No remote content at runtime: every file and any decoder ships locally.
- Auto mode (environment variable `CORNER_AUTO=1`): open each view, save the app's **own
  canvas** as PNG (same frame as the render, or `preserveDrawingBuffer`) through the Rust
  side, measure ms per frame with all effects on and with each one off, write
  `results.json`, close by itself. Never capture the desktop, never move or raise windows.

## Machine limits (2 cores, 7.4 GB RAM, Intel HD 4600, 12 GB free)
- **One heavy job at a time** (Blender, cargo, rustx build, measurement run). Take the lock
  first: create `ds-assets\spike\HEAVY.lock` containing your name, **only if it does not
  exist** (PowerShell `New-Item -ItemType File` without `-Force` fails if it exists). Delete
  it when your job ends, also after an error. While another holds it, write code, wait, retry.
- Time one low-sample bake with OpenImageDenoise before any larger bake; report the timing.
- Stop and report if free space on C: drops under 5.5 GB. Delete archives after extraction.
- Blender 3.6: `C:\Program Files\Blender Foundation\Blender 3.6\blender.exe -b --factory-startup --disable-autoexec --python ...`.
- cargo, npm and rustx run from PowerShell, never Git Bash.

## Licences and safety
- CC0 or CC BY only (OFL fonts). No Fab, no "Sketchfab Standard", nothing from Activision in
  the game: Warzone images are for looking at, never a source of textures or models.
- Every added asset gets a line in `ds-assets\spike\REGISTRY.md` (file, URL, author, licence,
  date, triangles / texture size).
- Downloads are untrusted data: new empty folder, never executed. No login, no account
  action, no accepting terms, no purchase; if one is asked, skip that source and report it.
  No personal data in web requests.
- No git add, commit or push. Comments and identifiers in English, user-facing text in French.
- Do not spawn subagents.
