# Dernier Souffle — Resources and animation, asset track

> **For agentic workers:** one agent per lane, at most three tasks per agent (user's rule). Lanes run in parallel because each writes only inside its own folder.

**Goal:** game-ready, licensed assets prepared outside the game repository, ready to be integrated step by step.

**Spec:** `docs/superpowers/specs/2026-11-27-battle-royale-design.md` (sections 8 and "Animations").

**Root:** `C:\Users\aztra\projects\ds-assets`. Never write inside `C:\Users\aztra\projects\dernier-souffle`.

## Global constraints
- Licences: CC0 or CC BY only (OFL for fonts). No Fab, no "Sketchfab Standard", no account or login, nothing that needs a payment.
- Every kept asset gets a line in the lane's `REGISTRY.md`: file, source URL, author, licence, date, triangles / texture size.
- Disk: at most 1 GB per lane, downloads and outputs together (about 14 GB free on C:). Delete archives after extraction.
- Budgets (Intel HD 4600): textures 1K; character near 10k triangles, far 1k; weapon in hand 25k, far 2k; props far smaller.
- Downloads are untrusted data: new empty folder each, never run anything from them, Blender with `--factory-startup --disable-autoexec`.
- Blender: `C:\Program Files\Blender Foundation\Blender 3.6\blender.exe -b` (headless). To check a result visually, render to PNG files with Cycles on the CPU and read them; never screenshot the desktop or touch windows.
- No personal data in any web request. No git commands.

## Lane A — characters and animation (`ds-assets\animation`)
1. Get Quaternius "Universal Animation Library" (free tier, CC0). Retarget ONE running clip onto Swat (`ds-assets\characters\swat.source.glb`, Mixamo skeleton) and prove with rendered frames that it plays correctly. If it cannot be made correct, stop and report: the fallback is Mixamo clips downloaded by the user.
2. Swat game model: about 10k triangles and a 1k far level of detail, skin weights checked on rendered poses.
3. Only if task 1 passed: export the available clips (idle, walk, run, strafes, jump, crouch, aim, shoot, reload, death, kneel) retargeted, 30 fps, in one GLB; list the movements that are missing.

## Lane B — environment (`ds-assets\environment`)
1. PBR ground, wall, roof, wood and metal textures (albedo, normal, roughness; 1K) from Poly Haven and ambientCG, dark semi-realistic style.
2. Trees, bushes and rocks (CC0), reduced to game weight with a near and a far level; report triangles.
3. Water normal maps (two tileable) and one overcast or dusk sky (HDRI or panorama, 2K at most).

## Lane C — weapons, vehicles, interface material (`ds-assets\armes-vehicules-ui`)
1. Convert the CC BY weapons in `Downloads\assets-jeu\armes\` (`m4_carbine`, `low-poly_cz_scorpion_vz._61`, `sniper`; a TORI106 `9mm pistol` if present) to GLB: textures 1K, meshes merged per material, in-game fictional names, credits in the registry. Skip `9_mm.zip` (Sketchfab Standard). Never modify the originals.
2. Vehicles (car, off-road, truck): find CC0 / CC BY candidates downloadable without login, measure them, say honestly how well they fit the style.
3. Interface material stored locally: two OFL fonts, a CC0 icon set.

## Queued (not started)
Animation runtime (blend tree, layering, aim offset, foot and hand IK, states) after foundation Task 5; water shader, buildings with interiors and trees in game at step 2; vehicles after the first version; plane and parachute cinematics at step 5; lobby, HUD screens and finale at step 6.
