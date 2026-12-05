# Reload and trigger choreography: key-pose reference (research of 2026-11-28)

Knowledge only, no asset copied. Right-handed shooter assumed: right = firing hand, left = support hand.

- **[P]** read on the cited page (through a small reading model: re-check exact wording before relying on it).
- **[S]** seen only in a search-engine summary of that page. Weak: summaries can be wrong.
- **[M]** real-weapon manual of arms, not Call of Duty.
- **[U]** unsourced animator knowledge. A starting value to tune, not research.

**Headline:** no source gave timing shares, gun tilt/roll values, trigger-finger motion in CoD, or the off-screen fetch.
**All percentages, angles and frame counts below are [U].** IMFDB and the CoD Fandom wiki refused page reads, so their claims are [S].

## 1. Sourced facts

### Call of Duty reload choreography
- MW (2019): empty and tactical reloads differ; the swap from one magazine to the other is shown physically. [P] [Activision 2019][act]
- MW (2019): first-person animations, reloads included, were hand-keyed. [P] [SVG][svg]
- MW (2019): characters often keep the old magazine on a non-empty reload (usually skipped with Sleight of Hand) and discard it when empty. [S] [IMFDB MW2019][i19]
- MW (2019) M4A1 empty: base animation slaps the bolt release with the palm; Sleight of Hand presses it instead. FAL variant uses the bolt release instead of the charging handle. [S] [Fandom SoH][soh]
- MW (2019) Glock-type pistols: without Sleight of Hand the operator releases the slide by pulling it; with it, presses the slide release. [S] [IMFDB MW2019][i19]
- MWIII (2023): "Fast Hands" variants use release controls (Beretta 92FS thumbs the slide release; some rifles/SMGs use the bolt release, not the charging handle). [S] [IMFDB MWIII][i23]
- BO6: USP45 has a slingshot on empty and a thumbed release on Fast Mag; AK-74N and AS Val empty: old magazine kicked out, underhand charging-handle rack; HK94A3 hybrid empty: bolt locked back, then handle slapped. [S] [IMFDB BO6][ib6]
- BO6 S2 Reloaded fixed some Fast Mags adding an extra rechamber at the end of the empty reload. [S] [Sportskeeda][sk6]

### Real weapons [M]
- AR tactical: support hand grasps the magazine in the gun, trigger finger presses the release, old magazine to pocket/dump pouch, new one pushed up then tugged down. [P] [Shooting Illustrated][arM]
- AR empty: magazine ejected to the ground, spare fetched by support hand, pushed up, tugged, bolt catch hit. [P] [same][arM]
- Pistol tactical, two ways: (a) old magazine dropped into support palm, pocketed, then fresh one fetched; (b) fresh one fetched first, held between fingers, old one caught in the same hand. Seat with one firm push, "avoid beating" the base. Gun at chest-level work space, under 45 degrees. [P] [Handgun reloads][pis]
- Pistol empty: firing hand drops the magazine while support hand fetches; seat; then support thumb on slide stop, or overhand slingshot of the slide. [P] [same][pis]
- Bolt: up, back, forward, down, butt kept in the shoulder. Methods: thumb and finger on the knob; open flat hand; trigger finger lifts. The last implies the firing hand. [P] [Bolt drill][bolt]

## 2. Key poses per class ([U]; percent of total reload time)

Reference durations (MW4, a later game; copied from `2026-11-28-reference-warzone.md`, not re-read): [M4][m4] 2600 ms, [VEL 46 SMG][vel] 2633, [Mosin, a marksman rifle][mos] 3333, [Signal 50 sniper][sig] 4967, pistols [Sang 9mm][sang] 2500 and [.50 GS][gs] 2333. One value per gun: unknown whether it is the tactical or the empty time.
"Add" = pose where ammo is counted (end of seating).

### Assault rifle, tactical (magazine retained)
| % | Pose |
|---|---|
| 0-10 | Gun pulls toward centre, muzzle up 10-15 deg, top rolls right 20-30 deg so the well faces the left hand. Left leaves fore-end. |
| 10-30 | Left drops out of frame to the pouch and returns with the fresh magazine. Gun drifts and settles. |
| 30-45 | Fresh magazine held beside the old; right trigger finger presses release; left pulls old one out, both palmed. |
| 45-60 | Fresh magazine angled into the well (touch the lip, then align). |
| 60-68 | Push home, small upward bump on the gun; optional tug. **Add at 68.** |
| 68-85 | Left carries old magazine down out of frame (pouched). |
| 85-100 | Left back to fore-end; gun rolls back with slight overshoot. |

### Assault rifle, empty
0-8 tilt; 8-22 magazine release, old one falls free or is flicked out; 22-42 left fetches (off screen); 42-56 insert; 56-62 seat (**add 62**);
62-74 left palm strikes bolt catch on the left of the receiver, gun jolts, bolt jumps forward at the hit; 74-88 left to fore-end; 88-100 settle.
Charging-handle variant: left hooks the handle, pulls back, releases (do not ride it forward).

### SMG
- Tactical: same poses as the AR, smaller gun motion, snappier arcs, roll 15-25 deg.
- Empty, MP5-like: 0-15 left pulls the front charging handle back and locks it up; 15-60 magazine swap (**add 60**); 60-75 left slaps the handle down (the hit is the accent); 75-100 regrip.
- Empty, bolt-catch or side-handle SMG: AR empty timing with a rack in place of the slap.

### Bolt-action sniper (box magazine)
- Tactical: 0-12 rifle leaves the aim, lowers and rolls; right hand keeps the grip. 12-30 left strips the old magazine; 30-55 pouches it and brings the fresh one; 55-68 insert; 68-75 slap the base (**add 75**); 75-100 left to fore-end, rifle re-shoulders.
- Empty: 0-60 swap (**add 55**); 60-68 right leaves grip for the bolt knob; 68-76 lift; 76-84 pull back; 84-90 push forward; 90-94 turn down; 94-100 right back to grip. Support hand holds the fore-end during the bolt work.
- If the bolt is already open or locked at empty, start from the pull-back: skip the lift.
- Rechamber after each shot (own animation, share of its length): hold trigger 0-10; hand to knob 10-25; lift 25-35; pull, case leaves, rifle rocks 35-55; push 55-75; down 75-85; regrip, finger returns 85-100.

### Semi-automatic pistol
- Tactical: 0-10 pistol in toward upper centre, muzzle up 20-30 deg, grip base rolled toward left; 10-32 left fetches (off screen); 32-44 right thumb releases, left catches old; 44-60 insert; 60-68 heel of left hand seats (**add 68**); 68-86 old magazine stowed; 86-100 two-hand grip, punch back out.
- Empty: slide locked back from the last shot. 0-8 tilt; 8-18 old magazine drops free; 18-40 fetch; 40-54 insert; 54-62 seat (**add 62**); 62-76 left thumb on slide stop, or overhand grab, pull, let go; slide snaps forward in 1 frame with a muzzle dip; 76-100 regrip.

## 3. Ammo count and cancelling
- The engine stores a tactical length, an empty length and `reloadAddTime`, "how far into the reload animation the ammo is actually added" (CoD4, 2007). [P] [CoD4 viewmodels][vm]
- Add Time is where the counter changes and from which a cancel keeps the ammo; partial and empty reloads each have one (Black Ops, 2010). [P] [Den Kirson][dk]
- MWIII advertises reload cancelling: quick weapon switch away and back after starting a reload. [P] [Charlie Intel][ci]
- Cancel by sprint, switch or melee leaves the gun loaded and skips the rest of the animation (generic wiki entry, undated). [S] [Fandom glossary][gl]
- MW2 (2022) differs: guide says sprint no longer works and the swap must happen before the magazine leaves the gun; it does not say when ammo is added. [P] [Gamer Tweak][gt] Do not treat cancel behaviour as one rule across titles.
- **Not found:** add-time values for MWIII/BO6, and what the screen shows during a cancel.
- [U] Rule to implement: before add, cancel restores the old count and the old magazine; after add, keep ammo and blend (0.1-0.2 s) from the current pose into sprint or holster, no snap. On an empty reload cancelled after add but before the bolt/slide action, replay that action on next draw (a design choice).

## 4. Trigger pull and action motion
- Separate animations exist for fire, last shot, ADS fire and rechamber (CoD4). [P] [CoD4 viewmodels][vm]
- [M] Press; trap the trigger back at the shot; let it forward to reset (some shooters reset while the slide cycles), take up slack, press again. [P] [Trigger reset][trg]
- **Not found:** any source on finger or bolt/slide motion in MWIII/BO6.
- [U] Semi-auto at 30 fps: index pad rests on trigger; take-up rotates the last two joints a few degrees (1 frame, may overlap the shot); break; hold 1-2 frames; release part-way to reset over 2-3 frames. Only the index moves; thumb and other fingers hold.
- [U] Slide: full rear on frame 1 after the shot, case ejects, home by frame 2-3. Last shot: stays back.
- [U] Full auto: finger stays back for the whole burst, releases once. Bolt/charging port cycles each shot (at ~800 rpm, 75 ms, alternate open/closed rather than ease). MP5-type front handle does not move when firing.

## 5. Screen framing during reload
- MW (2019): reloading while aiming keeps the weapon on target instead of swinging it aside. [P] [Activision 2019][act]
- **Not found:** whether the magazine well comes to centre, rise/roll amounts, or visibility of the fetch.
- [U] Keep the well and left hand inside the lower-centre third at removal and insert; let the fetch leave the bottom-left edge for only a few frames' worth of travel each way; keep the target area above the sights clear; ADS reload uses about half the roll and travel.

## 6. Draw, holster, slide
- Draw (`raiseAnim`) and stow (`dropAnim`) are separate animations with their own durations. [P] [CoD4 viewmodels][vm]
- MW (2019) pistols often play a brass check on first pull-out. [S] [IMFDB MW2019][i19] MWIII plays a cocking animation on spawn. [P] [Dexerto][dx]
- **Not found:** arm motion for draw, holster or the movement slide.
- [U] Stow: gun drops down-right and rolls out, left hand lets go first. Draw: rises from bottom-right, overshoots slightly, left hand arrives late. Slide: gun cants 15-30 deg and drops a little, support hand may leave to brace, return on stand-up.

[m4]: https://ggranked.com/games/call-of-duty-warzone/meta/weapons/m4
[vel]: https://ggranked.com/games/call-of-duty-warzone/meta/weapons/vel-46
[mos]: https://ggranked.com/games/call-of-duty-warzone/meta/weapons/mosin-nagant
[sig]: https://ggranked.com/games/call-of-duty-warzone/meta/weapons/signal-50
[sang]: https://ggranked.com/games/call-of-duty-warzone/meta/weapons/sang-9mm
[gs]: https://ggranked.com/games/call-of-duty-warzone/meta/weapons/50-gs
[act]: https://blog.activision.com/call-of-duty/2019-07/Modern-Warfare-Initial-Intel-Detailing-Advancements-in-Animation-and-Authenticity
[svg]: https://www.svg.com/1458087/call-of-duty-without-special-effects/
[i19]: https://www.imfdb.org/wiki/Call_of_Duty:_Modern_Warfare_(2019)
[soh]: https://callofduty.fandom.com/wiki/Sleight_of_Hand
[i23]: https://www.imfdb.org/wiki/Call_of_Duty:_Modern_Warfare_III_(2023)
[ib6]: https://www.imfdb.org/wiki/Call_of_Duty:_Black_Ops_6
[sk6]: https://www.sportskeeda.com/call-of-duty-game/all-weapon-balance-changes-black-ops-6-season-2-reloaded
[arM]: https://www.shootingillustrated.com/content/skills-check-ar-15-reloading-drills/
[pis]: https://www.shootingillustrated.com/content/handgun-reloads-how-to-expert-tips
[bolt]: https://www.shootingillustrated.com/articles/2019/2/25/skills-check-bolt-running-speed-drill/
[vm]: https://wiki.zeroy.com/index.php?title=Call_of_Duty_4%3A_ViewModels
[dk]: http://denkirson.blogspot.com/2012/09/call-of-duty-black-ops.html
[ci]: https://charlieintel.com/call-of-duty/all-movement-changes-in-modern-warfare-3-266608
[gl]: https://callofduty.fandom.com/wiki/Call_of_Duty_Wiki:Glossary
[gt]: https://gamertweak.com/reload-cancel-mw2-warzone-2/
[trg]: https://www.shootingillustrated.com/articles/2018/11/27/trigger-reset-should-you-use-it
[dx]: https://dexerto.com/call-of-duty/mw3-players-demand-removal-of-gun-cocking-animation-during-respawn-2440463
