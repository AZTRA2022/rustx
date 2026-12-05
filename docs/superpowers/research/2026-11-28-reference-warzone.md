# Référence Warzone pour Dernier Souffle (recherche du 2026-11-28)

Jeu de référence: **Call of Duty: Warzone, ère Modern Warfare 4, saison 1** (en ligne depuis les 5-6 novembre 2026), sauf mention.
Faits et techniques seulement: noms et ressources du jeu restent originaux.

- **[L]** lu sur la page citée (l'outil de lecture restitue la page via un petit modèle: revérifier un chiffre avant de le figer).
- **[R]** lu seulement dans un résumé de recherche. **[E]** mon estimation ou mon calcul.
- 1 pas = 1/30 s. `pas = ms × 30 / 1000`. Cadence en dixièmes de pas = `18000 / (coups/min)`.

## 1. Armes

Chiffres **[L]**, pages datées du 13 au 20/11/2026. Entre parenthèses: conversion en pas **[E]**.

| Statistique | Fusil M4 [1] | PM VEL 46 [2] | Marksman Mosin [3] | Sniper Signal 50 [4] | Pistolet Sang 9mm [5] | Pistolet .50 GS [6] |
|---|---|---|---|---|---|---|
| Chargeur / réserve | 30 / 120 | 40 / 160 | 5 / 20 | 7 / 28 | 13 / 52 | 7 / 28 |
| Coups/min (dixièmes de pas) | 811 (22) | 952 (19) | 44 (409) | 111 (162) | 370 (49) | 167 (108) |
| Rechargement, une seule valeur, ms | 2600 (78) | 2633 (79) | 3333 (100) | 4967 (149) | 2500 (75) | 2333 (70) |
| Visée entrée / sortie, ms | 235 (7) / 240 | 185 (5,6) / 195 | 340 (10) / 380 | 540 (16) / 474 | 150 (4,5) / 170 | 180 (5,4) / 200 |
| Sprint→tir, ms | 180 (5,4) | 110 (3,3) | 240 (7,2) | 283 (8,5) | 80 (2,4) | 80 (2,4) |
| Sortir / ranger, ms | 933 / 667 (28/20) | 800 / 550 (24/17) | 1167 / 833 (35/25) | 1300 / 1000 (39/30) | 833 / 466 (25/14) | 833 / 400 (25/12) |
| Vitesse balle, m/s (m par pas) | 900 (30) | 565 (18,8) | 675 (22,5) | 850 (28) | 410 (13,7) | 460 (15,3) |
| Dégâts par distance | 0-40 m: 34; 41-58: 31; 59+: 26 | 0-12: 32; 13-21: 28; 22+: 23 | 0-69: 150; 70+: 140 | 0-14: 235; 15-49: 145; 50+: 140 | 0-17: 40; 18+: 30 | 0-10: 50; 11-19: 45; 20+: 35 |
| Tête / torse / bas du torse et jambes | 41 / 34 / 30 | 38 / 32 / 25 | 300 / 165 / 135 | 305 / 188 / 141 | 78 / 60 / 48 | 100 / 75 / 75 |
| Multiplicateur tête CODMunity [7] | 1,2 | 1,3 | non lu | 2,3 | non lu | 1,5 |
| Portée instantanée (hitscan) [7] | 45 m | 28,25 m | non lu | 42,5 m | non lu | 23 m |
| Recul en visée « kick » V / H, °/s | 16,2 / 2,3 | 52,2 / 4,2 | 17,3 / 4,9 | 15,6 / 3,6 | 15,9 / 1,6 | 104,5 / 30,1 |
| Recul en visée « control » V / H, °/s | 43,1 / 12,3 | 39,6 / 12,5 | 78,8 / 45,5 | 19,8 / 8,4 | 41,6 / 10,3 | 45,8 / 14,4 |
| Recul à la hanche « kick » V / H, °/s | 34,2 / 21,9 | 44,4 / 3,6 | 69,3 / 19,5 | 146,2 / 33,7 | 49,7 / 5,8 | 157,1 / 29,7 |
| Flinch infligé / subi (×) | 0,71 / 0,235 | 0,735 / 0,20 | 1,0 / 0,50 | 1,0 / 0,615 | 1,05 / 0,175 | 1,05 / 0,175 |
| Flottement / balancement en visée [7] | 0,4° / 0,09° | 0,54° / 0,09° | non lu | 0,63° / 0,1° | non lu | 0,12° / non lu |

- Motif de recul CODMunity [7], en % de la hauteur d'écran **[L]**: M4, 30 balles: montée 15,6, dérive 0,6 (gauche), dispersion 1,2. VEL 46, 40 balles: 30,1 / 1,6 / 2,4.
- Temps pour tuer CODMunity [7] **[L]** (avec accessoires), à 0-10 / 10-40 / 40-80 / 80-120 m: M4 592 / 594 / 766 / 875 ms; VEL 46 567 / 752 / 876 / 946 ms.
- **Accessoires** [7] **[L]**, tous en pourcentages: poignée M4 −10 % recul H, −3 % V, +6 % « ADS Speed »; canon −10 % recul H et V, −2 % marche et sprint; chargeur 60 balles +26 % temps ou vitesse de rechargement (sens non précisé); munition rapide +20 % vitesse de balle, +6 % portée; lunette 7× du Signal +40 % recul, −6 % « ADS Speed ». Le sens de « ADS Speed » et « Reload Speed » est ambigu (durée ou vitesse).

**Désaccords entre sources (non tranchés)**
- La page de comparaison M4 [8] donne visée 274 ms, sprint→tir 191 ms, 595 m/s; les pages d'arme [1][7] donnent 235 / 180 / 900. Probablement multijoueur **[E]** (son temps pour tuer de 296 ms = 5 balles, soit environ 150 points).
- Les tableaux par zone de [3][4][5][6] ne coïncident pas avec les paliers par distance (ex. .50 GS: torse 75, palier 50).
- Rapport tête/haut du torse selon [1][2][4][6], calculé **[E]**: 1,21 / 1,19 / 1,62 / 1,33, contre 1,2 / 1,3 / 2,3 / 1,5 chez [7].
- Dexerto [9], 5/11/2026 (titre « Season 1 », sous-titre « Season 4 »): tête M4 1,25→1,3, portées M4 et VEL bien plus courtes qu'en [1][2]. Probablement multijoueur **[E]**: écarté.
- Les valeurs M4 citées en section 5 de la spec (2600, 235/240, 180, 667, 933) sont toujours celles de [1].

[1] [ggranked M4, 20/11](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/m4) · [2] [VEL 46](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/vel-46) ·
[3] [Mosin](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/mosin-nagant) · [4] [Signal 50](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/signal-50) ·
[5] [Sang 9mm](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/sang-9mm) · [6] [.50 GS](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/50-gs) ·
[7] CODMunity, 13-25/11: [M4](https://codmunity.gg/weapon/mw4/m4), [VEL 46](https://codmunity.gg/weapon/mw4/vel-46), [Signal 50](https://codmunity.gg/weapon/mw4/signal-50), [.50 GS](https://codmunity.gg/weapon/mw4/50-gs) ·
[8] [comparaison M4, 21/11](https://codmunity.gg/compare/mw4/m4-vs-patriot-xmr) · [9] [Dexerto](https://dexerto.com/call-of-duty/all-weapon-buffs-and-nerfs-in-modern-warfare-4-warzone-season-1-3425115)

## 2. Mouvement et physique secondaire

| Élément | Chiffre | Jeu, date, fiabilité |
|---|---|---|
| Marche: fusil / PM / marksman / sniper / pistolet | 4,70 / 4,77 / 4,57 / 4,44 / 5,05 m/s | MW4 S1 **[L]** [1-5] |
| Sprint, mêmes armes sauf marksman et pistolet: ggranked; CODMunity | 6,40 / 6,55 / 6,04; 6,92 / 7,08 / 6,53 m/s | MW4 S1 **[L]**, écart d'environ 8 % |
| Sprint tactique (fusil / PM / sniper) | CODMunity 7,37 / 7,59 / 6,99; ggranked 7,26 / 7,47 / 6,88 m/s | MW4 S1 **[L]** |
| Sprint tactique: gain et durée | environ +0,5 m/s, jusqu'à 4 s à endurance pleine | S1, mw4.gg citant les notes, 5/11 **[L]** [10]; ggranked dit 6 s (sans doute périmé **[E]**) |
| Accroupi (fusil / PM / sniper) | 2,2 / 2,25 / 1,8 m/s | MW4 S1 **[L]** [1][2][4] |
| En visée (M4; deux valeurs affichées) | 2,99 et 3,44 m/s (×0,64 à ×0,73 de la marche) | MW4 S1 **[L]**; rapport **[E]** |
| Glissade: sprint requis; délai entre deux | −50 ms; −400 ms (aucune valeur absolue) | S1 [10] **[L]** |
| Glissade→saut | attente −200 ms, pénalité de hauteur −25 % | S1 [10] **[L]** |
| Sauts répétés | fenêtre de ralentissement −150 ms | S1 [10] **[L]** |
| Bêta: glissade distance / vitesse; sprint WZ | −10 % / −9 %; +3 à 5 % | MW4 bêta, 28-29/08/2026 **[L]** secondaire [11] |
| Dégâts de chute: début / mortel (avant la mise à jour) | 6,5 m / 13 m | **Warzone saison 5, août 2024** (ère MWIII) **[L]** [12] |
| Après la mise à jour: survie jusqu'à | 16 m (34 m avec l'atout Mountaineer) | même source, test d'un créateur **[L]** |
| Flinch | multiplicateurs par arme (tableau 1), unité non documentée | MW4 S1 **[L]** |
| Portée instantanée moyenne | environ 35 m, puis balistique | S1, timesaver.gg citant des notes du 11/11 **[L]**, non vérifié [13] |
| Impacts | `DecalGeometry` projette une marque sur un maillage; déformation possible aux angles | three.js **[L]** [14] |
| Types de surface | Unreal permet 62 types nommés librement (la page ne décrit pas les effets) | doc Epic **[L]** [15] |

[10] [mw4.gg, 5/11](https://mw4.gg/news/warzone-season-1-patch-notes/) · [11] [neuralboost](https://neuralboost.gg/blog/modern-warfare-4-movement-guide) ·
[12] [Charlie INTEL, 2/08/2024](https://www.charlieintel.com/call-of-duty/secret-warzone-fall-damage-nerf-makes-meta-perk-even-more-op-334715/) ·
[13] [timesaver.gg](https://timesaver.gg/blog/mw4-hitscan-update-35m-ballistic-changes-explained) · [14] [DecalGeometry](https://threejs.org/docs/pages/DecalGeometry.html) ·
[15] [Physical Materials](https://dev.epicgames.com/documentation/en-us/unreal-engine/physical-materials-user-guide-for-unreal-engine)

## 3. Animation et matériaux (applicables à three.js)

| Technique | Ce que dit la source (**[L]** sauf mention) | Application three.js (**[E]**) |
|---|---|---|
| Bras en vue subjective séparés du corps monde [16] | champ de vision propre, géométrie rétrécie vers la caméra contre la traversée des murs; une représentation monde distincte porte les ombres et les reflets | maillage bras+arme pour soi, corps complet pour les autres et l'ombre |
| Seconde passe [17] | `autoClear`, `clearDepth()` existent | `autoClear=false`; monde; `clearDepth()`; arme avec sa caméra (champ fixe) |
| IK des mains [18] | `CCDIKSolver` pour `SkinnedMesh`: cible, effecteur, chaîne, itérations, angles, `blendFactor` | un os cible par point d'attache (poignée, garde-main, chargeur); poids 0 quand la main quitte l'arme |
| Calques additifs [19] | `AnimationUtils.makeClipAdditive(clip, image de référence, clip de référence, fps)` | base (tenue) + respiration, tir, réception en additif |
| Événements de rechargement [20] | Unreal « Animation Notifies »: sons, effets, logique à un instant de l'animation | le cœur valide au pas prévu; la page cale chargeur, son et culasse sur la même fraction |
| Ressorts [21][22] | solution exacte indépendante de la cadence; `d = 4·ln2 / demi-vie`, `y = d/2`, `e = exp(−y·dt)`, `j0 = x−c`, `j1 = v+j0·y`, `x = e(j0+j1·dt)+c`, `v = e(v−j1·y·dt)`, avec `c` = cible (vitesse cible nulle); Juckett couvre sur-, sous- et amortissement critique | recul visuel, inertie, balancement, réception |
| Lisibilité [23][24][25] | Helsby (GDC 2015): bras, arme et caméra sont les mouvements les plus persistants; Boehm (GDC 2017, compte rendu): ne pas cacher le réticule pendant le rechargement; Duffin (GDC 2013): besoins propres aux mains, corps et armes | garder le centre de l'écran dégagé |
| Secousse de caméra [26] | **[R]** en 3D, rotation seulement (la translation peut entrer dans un mur) | secousse en rotation |
| Canaux PBR [27] | rugosité = canal vert, métal = bleu, occlusion = rouge; textures de données en `NoColorSpace` | une texture ORM par matériau |
| Valeurs PBR [28] | métal 0 ou 1 (intermédiaire = transition); couleur de base non métal 50-240 sRGB, métal 170-255; réflectance par défaut 0,5 (4 %) | contrôle automatique des textures |
| Tissu et vernis [29][28] | `MeshPhysicalMaterial`: sheen, clearcoat, coût par pixel plus élevé | sheen pour les gants textiles seulement |
| Usure et crasse [30] | rugosité variée, motifs distincts entre matériaux proches, crasse faite sur mesure surtout dans la rugosité; arme: visée 20 000 triangles, max 30 000; moins de texels loin de la caméra (Sutton, 343 Industries, pas un studio CoD) | idem |
| Techniques Call of Duty [31][32] | WWII (2018): mipmaps normale+brillance, cartes de cavités, diffus à diffusion multiple; Infinite Warfare: matériaux multicouches (résumés seulement) | filtrer la rugosité avec la normale contre le scintillement |

[16] [First Person Rendering](https://dev.epicgames.com/documentation/unreal-engine/first-person-rendering?lang=en-US) · [17] [WebGLRenderer](https://threejs.org/docs/pages/WebGLRenderer.html) · [18] [CCDIKSolver](https://threejs.org/docs/pages/CCDIKSolver.html) ·
[19] [AnimationUtils](https://threejs.org/docs/pages/AnimationUtils.html) · [20] [Animation Notifies](https://dev.epicgames.com/documentation/en-us/unreal-engine/animation-notifies-in-unreal-engine) · [21] [Spring-It-On, 04/03/2021](https://theorangeduck.com/page/spring-roll-call) ·
[22] [R. Juckett, Damped Springs](https://www.ryanjuckett.com/damped-springs/) · [23] [Helsby, GDC Vault](https://gdcvault.com/play/1022297/The-Art-of-First-Person) · [24] [Boehm, compte rendu Inven](https://www.invenglobal.com/articles/1187/how-overwatchs-first-person-animation-breathed-life-into-heroes) ·
[25] [Duffin, GDC Vault](https://www.gdcvault.com/play/1017633/Animation-Bootcamp-Giving-Purpose-to) · [26] [Eiserloh, GDC 2016](https://gdcvault.com/play/1023146/Math-for-Game-Programmers-Juicing), détail tiré d'un [blog](https://blogs.jccc.edu/dpatter/2016/03/15) ·
[27] [MeshStandardMaterial](https://threejs.org/docs/pages/MeshStandardMaterial.html) · [28] [Filament](https://google.github.io/filament/Filament.md.html) · [29] [MeshPhysicalMaterial](https://threejs.org/docs/pages/MeshPhysicalMaterial.html) ·
[30] [80.lv, 2019](https://80.lv/articles/001agt-weapon-production-building-texturing-lighting) · [31] [Activision, WWII](https://research.activision.com/publications/archives/material-advances-in-call-of-dutywwii) · [32] [Activision, multicouches](https://research.activision.com/publications/archives/practical-multilayered-materials-in-call-of-dutyinfinite-warfare)

## Valeurs proposées pour Dernier Souffle (30 pas/s)

Toutes sont des **propositions**. « src » = conversion d'un chiffre ci-dessus; **[E]** = estimation à régler en jouant.
La colonne Précision suit le Mosin (5 balles, comme la section 5), pas le Signal 50.

| En pas sauf mention (actuel → proposé) | Fusil | P.-mitrailleur | Précision | Pistolet | Origine |
|---|---|---|---|---|---|
| Chargeur / réserve de départ | 30 / 120 | 30 / 120 | 5 / 20 | 15 / 60 | fusil et précision src; PM, pistolet gardés; réserve = 4 chargeurs |
| Cadence, dixièmes de pas | 22 (818/min) | 19 (947/min) | 409 (44/min) | 49 (367/min) | src |
| Rechargement tactique | 78 → 78 | 60 → 79 | 90 → 100 | 45 → 75 | src (une seule valeur publiée) |
| Rechargement vide | 96 → 96 | 75 → 96 | 108 → 120 | 57 → 90 | **[E]** environ ×1,2 |
| Visée (entrée = sortie) | 7 → 7 | 6 → 6 | 12 → 10 | 5 → 5 | src, arrondi |
| Sprint→tir | 6 → 6 | 4 → 4 | 9 → 8 | 4 → 3 | src, arrondi au-dessus |
| Ranger / sortir | 10 / 15 | 8 / 12 | 12 / 18 | 6 / 9 | gardés: Warzone est environ 2× plus lent, jugé lent dans la spec |
| Vitesse balle, m/s | 900 | 565 | 675 | 410 | src (la section 12 disait 700 et 350) |
| Dégâts près / moyen / loin | 28 / 26 / 22 | 27 / 23 / 19 | 125 / 125 / 117 | 33 / 25 / 25 | src × 250/300, voir ci-dessous |
| Paliers (m) | 40 / 58 | 12 / 21 | 69 | 17 | src |
| Tête / torse / jambes (×) | 1,2 / 1 / 0,88 | 1,3 / 1 / 0,8 | 2,0 / 1,1 / 0,9 | 1,3 / 1 / 0,8 | src arrondi; précision **[E]** |
| Recul vertical par balle, mrad | 4,8 | 6,8 | 30 | 12 | fusil, PM: motif [7] avec champ vertical en visée de 50° **[E]**; autres **[E]** |
| Dérive horizontale, mrad par balle | 0,2 | 0,4 | 5 | 1,5 | idem |
| Premier coup (×); retour au repos | 1,3; 6 | 1,2; 5 | 1,0; 12 | 1,0; 5 | **[E]** |
| Dispersion hanche (demi-angle); visée | 3°; 0° | 2,2°; 0° | 6°; 0° | 2°; 0° | **[E]** |
| Marche, m/s | 4,7 | 4,8 | 4,55 | 5,0 | src arrondi |

- **Points de vie.** Les temps pour tuer [7] impliquent 9 balles de 34 (M4) et 10 de 32 (VEL), soit une cible d'environ **289 à 306 points** **[E]**, cohérent avec « 150 + 150 » (source [9] de la spec). Le jeu a 100 + 150 = 250: multiplier par 250/300 garde le nombre de balles (fusil 9, PM 10 près, précision 2 au torse, 1 en tête: 125 × 2,0 = 250). Au-delà de 69 m, la tête ne tue plus à blindage plein (117 × 2,0 = 234); passer à ×2,15 si ce n'est pas voulu **[E]**.
- Recul: en visée, facteur 1; à la hanche ×1,5; accroupi ×0,8 **[E]**. Dispersion: mouvement ×1,3, accroupi ×0,8, glissade ×1,5, saut ×2 **[E]**.
- Balistique: garder les projectiles pas à pas et la requête de segment (30 m par pas à 900 m/s), gravité 9,81 m/s² **[E]**: à 100 m, chute d'environ 6 cm à 900 m/s et 11 cm à 675 m/s. Pas de zone instantanée.
- Vitesses: sprint 7,0 → **6,9**; tactique 8,5 → **7,4** (4 s = 120 pas, inchangé); accroupi 2,5 → **2,2**; visée ×0,6 → **×0,65**; couché 1,0 gardé **[E]**.
- Glissade: garder 9 / 24 / 30 pas et 9→3 m/s **[E]** (aucune valeur absolue trouvée). Escalade 12 / 24 pas gardée **[E]**.
- Saut: hauteur 1,0 m, soit 5,3 m/s au départ avec g = 14 m/s² **[E]**. Accélération 4 pas, freinage 3 pas, contrôle en l'air 20 % **[E]**.
- Chute: aucun dégât sous 6,5 m (13,5 m/s à g = 14), puis linéaire, mortel au-delà de 16 m (21,2 m/s); calculer sur la vitesse d'impact; ignore le blindage. 6,5 m = début **avant** la mise à jour de 2024, 16 m = dernière hauteur survivable **après** [12]: leur association, le « mortel au-delà » et la courbe sont **[E]**.
- Réception: vitesse ×0,6 pendant 6 pas au-delà de 2 m de chute, 12 pas au-delà de 6,5 m **[E]**.
- Flinch: décalage vertical de la visée de 8 mrad × « flinch infligé » de l'arme adverse, retour en 6 pas, calculé dans le cœur **[E]**.
- Impacts: événement (point, normale, matière: béton, métal, bois, terre, verre, chair); marque recyclée (64 au plus), particules et son par matière **[E]**.
- Animation (page, `dt` réel): demi-vies recul 0,05 s, inertie 0,08 s, réception 0,12 s; flottement en visée 0,4-0,6° et balancement 0,1° (ordre de grandeur src [7]) **[E]**.
- Matériaux, rugosité de départ **[E]**: acier bronzé 0,35-0,55; polymère 0,55-0,75; bois verni 0,35-0,5; cuir 0,5-0,7; textile 0,8-0,95.

## Non trouvé

- Rechargement tactique distinct du rechargement vide, et instant de validation.
- Dispersion hanche et visée (angles); motif de recul balle par balle; premier coup, tir soutenu et durée de retour; sens exact des « °/s ».
- Courbes de chute des balles; gravité des projectiles.
- Vitesse couchée, hauteur de saut, durée d'escalade, durée et distance de glissade, contrôle en l'air, ralentissement à la réception: aucun chiffre MW4.
- Dégâts de chute et points de vie de Warzone MW4 (les notes disent la santé réglée selon la taille d'équipe [10]).
- Unité et effet du flinch; manière dont Warzone montre les impacts par matière.
- Conférences GDC: seules les descriptions et un compte rendu ont été lus.
- Inaccessibles à la lecture: notes et blogs callofduty.com (connexion coupée, délai dépassé), TrueGameData (page vide), dotesports et destructoid et Valve (403), Sportskeeda (405), Fandom (402), PDF Activision WWII (texte illisible).
