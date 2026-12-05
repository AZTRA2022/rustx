# Draw/holster, slide and jump choreography: key-pose reference (research of 2026-11-29)

Right-handed shooter: right = firing hand, left = support hand. Knowledge only, no asset copied.

- **[S]** read on the linked page (through a small reading model: re-check exact wording and numbers before freezing them).
- **[P]** seen only in a search-result summary. Weak.
- **[U]** unsourced estimate or inference. A starting value to tune.
- These tags are **not** those of `2026-11-28-reload-choreography.md`, where [P] and [S] mean the reverse.

**Headline:** swap drop and raise durations are sourced; slide, take-off, airtime and landing animation lengths are not (landing 150/300 ms is a Quake III analogue). **No source gave which hand leaves first, hand paths, gun offsets or angles for any of the three situations, or a Call of Duty jump/landing animation.** All poses in section 4 are [U]. No Call of Duty first-person arms talk was found by searching.
**To check by eye against footage:** cant direction and size in the slide; which way each long gun exits; whether the left hand leaves during a slide; whether MW4 raise values are first raises.

## 1. Weapon swap

### Durations
| Gun (game, date) | Drop ms | Raise ms | Drop/raise [U] computed | Tag |
|---|---|---|---|---|
| M4, assault rifle (MW4 Warzone, 25/11/2026) | 667 | 933 | 0.71 | [S] [CODMunity][m4] |
| VEL 46, SMG (MW4 WZ, 25/11/2026) | 550 | 800 | 0.69 | [S] [CODMunity][vel] |
| Signal 50, sniper (MW4 WZ, 17/11/2026) | 1000 | 1300 | 0.77 | [S] [CODMunity][sig] |
| Sang 9mm, pistol (MW4 WZ, 13/11/2026) | 466 | 833 | 0.56 | [S] [CODMunity][sang] |
| .50 GS, pistol (MW4 WZ, 13/11/2026) | 400 | 833 | 0.48 | [S] [CODMunity][gs] |
| Cigma 2B / HE-1, launchers (BO6, 2025 S2, after patch) | 450 | 800 (raise interrupt 250) | 0.56 | [S] [Dexerto][bo6] |
| Same with Fast Hands | 200 | 550 (raise interrupt 100) | 0.36 | [S] [Dexerto][bo6] |

- Heavy vs light: sniper drop is 1.5x and raise 1.4x the AR's (SMG raise: 0.86x the AR's). [U] computed from the rows above.
- Pistols are only clearly faster to **put away** (400-466 against the AR's 667); their raise (833) is no faster than the SMG's (800). [U] reading of the table.
- **Open question:** CODMunity "Raise Speed" may be a first raise, not an ordinary one. Older files separate them: Black Ops 2 first raises AR 1.4-1.7 s, SMG 1.0-1.25, sniper 1.75, pistol 0.85-1.1, against normal raises of 0.25-0.75 s [S, as reported by a third-party project, not checked in game files] [PR 180][pr]. A guide says an MW2 (2022) pistol switch takes about 0.5 s [P] [Prima][prima].
- Project spec today (`../specs/2026-11-28-mecaniques-design.md`), drop/raise ms: AR 333/500, SMG 267/400, precision 400/600, pistol 200/300: about half of MW4, by choice.

### Structure, quick swap, first draw
- Separate drop and raise animations with their own times (CoD4, 2007). [S] [CoD4 viewmodels][vm]
- The MW2 (2009) weapon asset also has quickDrop, quickRaise, firstRaise, emptyRaise and emptyDrop times. [S] [codresearch][mw2]
- Black Ops 1 community-mod file (dual-wield upgraded CZ75, may not be stock): drop, raise, quick and empty variants all 0.3 s, first raise 1 s; the quick and empty variants reuse the same pull-out/put-away clips. [S] [BO1-Reimagined][cz]
- Quick variants of long weapons are shorter: RPK (same mod) 0.35/0.65 s against 0.7/0.95 [P] [file][rpk]; RPG (CoD4 mod) 0.25/0.75 against 0.467/0.90 [P] [file][rpg].
- MW (2019) pistols often play a brass check on the first draw of a life. [P] [IMFDB][imf]
- BO6: raise animations played on respawn became fully interruptible. [S] [Dexerto][bo6]

### Interrupted swaps
- BO6 lists "raise interrupt time" apart from raise time (table). [S] No source read defines it. [U] It may mean "cancellable from here" (250/800 = 0.31), which is not the same as "can fire". **Key a `ready` (can fire) fraction separately from the end of the animation**; section 4 puts it deliberately later (0.75-0.85) [U].
- Quake III (engine ancestor, not CoD): drop 200 ms, raise 250 ms. A new request mid-drop does not restart the drop, and the weapon requested when it ends is raised; a request mid-raise starts a new drop. [S] [bg_pmove.c][qpm]
- CoD4 Promod "double switch": switching back before the old gun has finished dropping returns it ready to fire at once; switching twice quickly cancels the new gun's raise. [P] [Promod wiki][dsw]
- Project spec differs from Quake: pressing the current weapon's key during holster reverses into a draw "already advanced by as much". **Pose consequence [U]: draw(t) must roughly equal holster(1 - t)**, with overshoot only as a small extra near the end, or the reversal pops. Redirecting mid-draw (draw to holster) needs the same property.

### Choreography (all [U])
- Holster: left hand leaves first (rifle about 0.25 of the drop, sniper 0.40, pistol 0.10) and exits bottom-left; right hand stays on the grip and takes the gun out bottom-right.
- Long guns roll top-outward, muzzle dips and swings left across the body (as onto a sling). Pistol tips muzzle-down toward the right hip.
- Swap the models while both are out of frame (drop end, raise start).
- Draw: mirror path, gun arrives first, left hand last (mirrored: rifle 0.65-0.75, sniper 0.55-0.60, pistol 0.80-0.90), small overshoot. The mirror order makes reversal consistent.
- Quick swap to pistol: if durations allow overlap, left hand pushes the long gun down-left while the right already reaches for the pistol; start the pistol raise at about 0.8 of the long-gun drop. The current spec is strictly sequential: then only shorten the drop (x0.6).
- Heavy guns: later acceleration, one slow settle. Light guns: earlier peak speed, smaller faster overshoot.

## 2. Slide

- MW (2019): hold slide while sprinting; short boost, low profile. [S] [Activision movement][mov] The same page credits sliding with accuracy and recoil benefits. [S]
- MW (2019) slide-to-fire about 350 ms, MW2022 about 520 ms (one creator's measurement). [P] [EssentiallySports][ess]
- BO6 S3: SMG slide-to-fire 320 to 300 ms, dive-to-fire 400 to 380. [P] [Sportskeeda][sk]
- MW III (2023): you fire in Tac-Stance by default while sliding (on aiming): gun unshouldered, held canted. [S] [TechRadar][tac] No angle given.
- MW4 Warzone S1: less gun movement at the hip, in slides and jumps; faster slide-to-fire. [S] [mw4.gg][mw4] No values.
- Third-party project's claim, "judged from footage, roughly": BO3 and Modern Warfare hold the rifle canted through a slide; its own pose cants **left**, tips up, pulls in, with a small overshoot and a thump, much less when aimed. [S] [PR 180][pr]
- Black Ops 1 mod file: `slideInTime` 0.5 s, slide-in animation field empty. [S] [BO1-Reimagined][cz]
- **Not found:** roll angle, left/right arm behaviour, exit animation, any sniper or pistol difference.

### Proposal (all [U]; project slide = 800 ms, firing and reloading allowed)
- Entry 0-0.22 (about 175 ms): from sprint carry, cant top-left, pull in and drop, overshoot, thump. Hold with a faint ground shake. Exit 0.75-1.
- AR/SMG: both hands stay on (firing allowed). Right grip, left fore-end, left elbow drops.
- Sniper: both hands, less roll (heavy), sits lower.
- Pistol: right hand only; left leaves toward the ground as a brace (off frame), back by 0.9. Skip the departure if a reload starts.
- Firing: add recoil on top of the slide pose; do not leave the pose. Aiming: roll x0.3, translations x0.
- Cancel (jump, stand, bump): blend from the current pose to the target over 150-200 ms, never snap.

## 3. Jump, airtime, landing

- MW (2019): jumping greatly reduces accuracy. [S] [Activision movement][mov]
- Warzone, BO6 2025 S2: sprint-to-fire penalty when jumping cut from 35 % to 10 %. [S] [Dexerto][bo6]
- MW4 WZ S1: less gun movement in jumps. [S] [mw4.gg][mw4]
- MW (2019): weapon animation adds motion on stairs so the gun is not "bolted to the camera", and the gun trails the head on look. [S] [Activision animation][act] Nothing on jumps or landings.
- No jump or land field in the MW2 asset fields or the BO1 CZ75 file read. [S] [codresearch][mw2], [BO1-Reimagined][cz] [U] inference: jump/land may be procedural there.
- Quake III landing (lineage, not CoD): weapon and view event on landing, 150 ms deflect [S] then 300 ms return [S] [cg_local.h][qcl]; tiers short/medium/far with landChange -8/-16/-24 (ratio 1:2:3) [S] [cg_event.c][qev]; the weapon drops by landChange x 0.25 [S] [cg_weapons.c][qwp] (Quake units, not metres). Tier thresholds are on an impact "delta" >7, >40, >60, not a height. [S] [bg_pmove.c][qpm]
- Hard landing in Warzone: raise delay after a **parachute** landing cut 30 % (MW2022 era) [P] [Sportskeeda][para]; BO6 landing-shock effect threshold moved from 50 % to 55 % [P] [Gfinity][gfi]; a perk-linked combat roll exists in recent Warzone [P] [Sportskeeda][roll].
- Project values to key against (own spec and research, mostly estimates): jump 5.3 m/s, g 14, so about 0.76 s airtime [U]; landing slowdown above 2 m and a stronger one above 6.5 m [U].

### Proposal (all [U] except the 150/300 ms analogue)
- Take-off (about 250 ms): gun lags **down** as the camera rises, then floats slightly above rest. Hands stay on.
- Air: gun floats, muzzle drifting up while falling; no loop shake.
- Landing (450 ms): dip bottom at 0.333, return to rest at 1.0, eased. Soft below 2 m, medium 2-6.5 m, hard above 6.5 m, amplitudes 1:2:3. Hard: left hand slips and regrips (0.33-0.7), one small rebound.
- Sprint jump: blend sprint carry to hip over take-off, no faster than sprint-to-fire x1.10. Landing back into sprint: add the dip on top of the sprint carry.
- Make jump and landing **additive** layers over hip, sprint, reload or swap.

## 4. Key poses (all [U])

**Conventions.** Values are **deltas from the weapon's rest pose** (hip, unless a row says otherwise), camera-relative. x right, y up, z toward viewer (negative = forward), metres. Degrees: pitch about +x (positive = muzzle up), yaw about +y (positive = muzzle left), roll about +z (positive = **top tilts left**). Order yaw, pitch, roll (three.js `YXZ`), pivot at the grip. p = progress 0-1 of that phase.

### Holster (p of drop time); draw = reverse
| Class | p | x, y, z | pitch, yaw, roll | Hands |
|---|---|---|---|---|
| AR | 0 | 0, 0, 0 | 0, 0, 0 | both on |
| AR | 0.15 | 0, -0.01, 0 | 1, 3, -3 | both on |
| AR | 0.35 | 0.04, -0.07, 0.02 | -10, 12, -15 | left gone (from 0.25) |
| AR | 0.65 | 0.12, -0.20, 0.05 | -25, 22, -30 | right only |
| AR | 1 | 0.20, -0.45, 0.08 | -40, 30, -45 | out of frame |
| SMG | same p | AR x0.85 | AR x0.85 | as AR, left leaves at 0.20 |
| Sniper | 0 | 0, 0, 0 | 0, 0, 0 | both on |
| Sniper | 0.20 | -0.01, -0.02, 0.02 | 3, 4, -5 | both (weight gathers) |
| Sniper | 0.45 | 0.03, -0.08, 0.05 | -5, 15, -18 | left leaves at 0.40 |
| Sniper | 0.70 | 0.10, -0.22, 0.08 | -18, 28, -30 | right only |
| Sniper | 1 | 0.18, -0.52, 0.12 | -30, 38, -40 | out of frame |
| Pistol | 0 | 0, 0, 0 | 0, 0, 0 | two-hand |
| Pistol | 0.20 | 0.01, -0.02, 0.03 | 8, 0, -5 | left gone (from 0.10) |
| Pistol | 0.50 | 0.06, -0.12, 0.08 | -15, -3, -20 | right only |
| Pistol | 1 | 0.14, -0.40, 0.15 | -65, -5, -30 | out of frame |

Draw (p of raise time): `draw(p) = holster(1 - p)`, hands included, plus one additive extra that eases from 0 at (row p - 0.15) to the row value and back to 0 at p = 1.
| Class | p | extra x, y, z | extra pitch, yaw, roll | Note |
|---|---|---|---|---|
| AR, SMG | 0.82 | 0, 0.012, -0.005 | 2, -2, 3 | overshoot; `ready` about 0.75 |
| Sniper | 0.85 | 0, 0.008, 0 | 1, -1, 2 | one slow settle; `ready` about 0.85 |
| Pistol | 0.75 | 0, 0.005, -0.02 | 3, 0, 0 | punch out; `ready` about 0.75 (one hand, left joins after) |

### Slide (p of slide duration), delta from hip
| p | AR/SMG x, y, z | AR/SMG pitch, yaw, roll | Phase |
|---|---|---|---|
| 0 | from sprint carry | from sprint carry | entry |
| 0.10 | -0.02, -0.02, 0.02 | 2, 2, 14 | canting |
| 0.22 | -0.05, -0.045, 0.05 | 6, 5, 28 | overshoot, thump |
| 0.32 | -0.04, -0.03, 0.04 | 4, 4, 22 | hold |
| 0.75 | -0.04, -0.03, 0.04 | 4, 4, 20 | exit starts |
| 0.90 | -0.015, -0.01, 0.015 | 1, 1, 7 | rising |
| 1 | 0, 0, 0 | 0, 0, 0 | to crouch or hip rest |

Sniper: roll x0.6, y x1.3, others as AR. Pistol: x, y, z x0.7; roll x1.3; left hand away 0.15-0.90.

### Jump and landing, AR baseline, delta from the underlying pose
| Phase, p | x, y, z | pitch, yaw, roll |
|---|---|---|
| Take-off (250 ms), 0 | 0, 0, 0 | 0, 0, 0 |
| Take-off, 0.30 | 0, -0.025, 0.005 | -3, 0, 0 |
| Take-off, 0.70 | 0, 0.008, 0 | 2, 0, 1 |
| Take-off 1 = Air 0 | 0, 0.012, 0 | 3, 0, 2 |
| Air (p of airtime), 0.5 | 0, 0.015, 0 | 2, 0, 2 |
| Air, 1 (falling) | 0, 0.020, -0.005 | 4, 0, 1 |
| Land (450 ms), 0 | current air pose | current air pose |
| Soft, 0.333 | 0.005, -0.025, 0.01 | -3, 0, -1 |
| Medium, 0.333 | 0.010, -0.050, 0.02 | -6, 0, -3 |
| Hard, 0.333 | 0.015, -0.075, 0.03 | -9, 1, -5 |
| Hard, 0.70 | 0, 0.006, 0 | 1, 0, 1 |
| Land, 1 | 0, 0, 0 | 0, 0, 0 |

Air longer than planned: hold the p = 1 pose. Pistol: translations x0.8, rotations x1.2. Sniper: translations x1.2, landing 550 ms.

[m4]: https://codmunity.gg/weapon/mw4/m4
[vel]: https://codmunity.gg/weapon/mw4/vel-46
[sig]: https://codmunity.gg/weapon/mw4/signal-50
[sang]: https://codmunity.gg/weapon/mw4/sang-9mm
[gs]: https://codmunity.gg/weapon/mw4/50-gs
[bo6]: https://www.dexerto.com/call-of-duty/all-weapons-buffs-and-nerfs-in-black-ops-6-warzone-season-2-3043403/
[pr]: https://github.com/JedBorseth/shooter/pull/180
[prima]: https://primagames.com/gaming/modern-warfare-2-how-to-pistol-swap-and-draw-your-secondary-faster
[vm]: https://wiki.zeroy.com/index.php?title=Call_of_Duty_4%3A_ViewModels
[mw2]: https://codresearch.dev/index.php/Weapon_Asset_(MW2)
[cz]: https://github.com/Jbleezy/BO1-Reimagined/blob/master/weapons/sp/cz75dw_upgraded_zm
[rpk]: https://github.com/Jbleezy/BO1-Reimagined/blob/master/weapons/sp/rpk_zm
[rpg]: https://github.com/dan2k3k4/bp-cod4/blob/master/weapons/thecompany/rpg_mp
[imf]: https://www.imfdb.org/wiki/Call_of_Duty:_Modern_Warfare_(2019)
[qpm]: https://sources.debian.org/src/ioquake3/1.36%2Bsvn2287-1/code/game/bg_pmove.c
[dsw]: https://codpromod.fandom.com/wiki/The_Double-Switch
[mov]: https://blog.activision.com/call-of-duty/2019-10/The-Basics-of-Call-of-Duty-Modern-Warfare-Movement
[ess]: https://www.essentiallysports.com/esports-news-sliding-is-poor-in-call-of-duty-modern-warfare-ii-than-modern-warfare-reboot-from-infinity-ward/
[sk]: https://www.sportskeeda.com/call-of-duty-game/all-weapon-balance-changes-black-ops-6-season-3
[tac]: https://www.techradar.com/gaming/modern-warfare-3-tac-stance
[mw4]: https://mw4.gg/news/warzone-season-1-patch-notes/
[act]: https://blog.activision.com/call-of-duty/2019-07/Modern-Warfare-Initial-Intel-Detailing-Advancements-in-Animation-and-Authenticity
[qcl]: https://sources.debian.org/src/ioquake3/1.36%2Bsvn2287-1/code/cgame/cg_local.h
[qev]: https://sources.debian.org/src/ioquake3/1.36%2Bsvn2287-1/code/cgame/cg_event.c
[qwp]: https://sources.debian.org/src/ioquake3/1.36%2Bsvn2287-1/code/cgame/cg_weapons.c
[para]: https://sportskeeda.com/esports/all-changes-movement-ttk-warzone-2-season-3-reloaded-patch
[gfi]: https://www.gfinityesports.com/article/warzone-bo6-season-1-patch-notes
[roll]: https://www.sportskeeda.com/call-of-duty-game/news-what-point-this-cod-fans-furious-latest-change-warzone
