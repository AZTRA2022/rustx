# Dernier Souffle — mécaniques du joueur

Date: 2026-11-28. Statut: **à valider**. Complète `2026-11-27-battle-royale-design.md` (« la spec »).
Ce qui est marqué *(proposition)* est mon choix, à régler en jouant.

## 1. Intention, buts, non-buts

Des mécaniques abstraites: le cœur Rust décide, la page montre, toute apparence s'y monte sans changer une règle.

**Buts**
- Manipuler et inspecter l'arme, recharger, viser, se pencher, changer d'arme, sprinter, glisser, s'accroupir,
  escalader, lancer une grenade, se soigner (stim, plaques).
- Hors ligne, 1 joueur et 15 bots. Les bots envoient les mêmes commandes que le joueur: mêmes règles.
- Cœur seule autorité, pas fixe de 30 Hz, déterministe, page non fiable.

**Non-buts:** balistique, recul, dispersion et dégâts des armes (étape 3: ici le tir ne fait que consommer une
balle à sa cadence); intelligence des bots; butin, parachute et gaz en détail; réseau, prédiction, anti-triche,
manette; squelette, points d'attache et formes touchées: voir `ds-assets\rig\CONTRACT.md` (« le contrat »).

## 2. Approches pour structurer les mécaniques dans le cœur

| Choix | Pour | Contre |
|---|---|---|
| A. Une seule machine à plat (`SprintEnRechargeant`, ...) | tout est visible au début | états multipliés (déplacement × mains) |
| **B. Deux machines + des jauges** | petites, testables; les croisements tiennent dans un tableau | l'ordre entre les deux doit être fixé |
| C. Graphe d'actions générique piloté par des données | extensible sans code | un moteur à écrire pour une douzaine d'actions |
| Valeurs écrites au fil du code | immédiat | réglage pénible, une arme = des `if` |
| **Table `const` en Rust, une ligne par arme** | typée, sans E/S ni lecture à valider | recompiler pour régler |
| Fichiers de données | réglage sans recompiler | lecture et validation à écrire, E/S autour du cœur |

**Recommandation: B + table `const`.**
- `Move`: Debout, Accroupi, Couché, Sprint, SprintTactique, Glissade, Air, Escalade (plus tard: Avion, Chute, Parachute).
- `Hands`: Prêt, Rechargement, Ranger, Sortir, Goupille, Cuisson, Lancer, Stim, Plaque, Mort.
- À part: jauges de visée et de penchement; minuteries sprint→tir, cadence, endurance.
- **Durées en pas entiers**, jamais en secondes `f32`: 2,6 s = 78 pas. Rejeu identique avec le même binaire.
- Ordre d'un pas: par joueur, dans l'ordre des numéros: demandes → `Move` → `Hands` → jauges; puis grenades;
  puis tous les dégâts ensemble (morts simultanées: dernier touché gagne, spec).

## 3. Machines d'états

Noms en `MAJUSCULES`: chapitre 5. **VALIDATION** = le pas où l'effet est acquis: annulé avant, rien ne change.

```
RECHARGEMENT  (tactique s'il reste des balles; vide à 0, l'animation arme la culasse; pas de balle chambrée en plus)
  Prêt --R, chargeur non plein, réserve > 0 | tir pressé à 0 balle, réserve > 0--> Rechargement
  Rechargement --VALIDATION--> min(capacité - chargeur, réserve) passe au chargeur     --fin--> Prêt
CHANGEMENT D'ARME
  Prêt --1, 2 ou molette--> Ranger(ancienne) --fin: l'arme active change--> Sortir --fin--> Prêt
  Ranger --touche de l'arme actuelle--> Sortir(actuelle), déjà avancé d'autant     Sortir --autre arme--> Ranger
VISÉE  (vitesse réduite dès que la jauge dépasse 0; un clic tenu pendant un rechargement reprend après)
  jauge 0..VISEE: +1 par pas si clic droit tenu et visée permise (chapitre 4), sinon -1 par pas
PENCHEMENT  (tête, œil, origine du tir et zones touchées se décalent ensemble)
  cible = droite - gauche (0 si Sprint, SprintTactique, Glissade, Air, Escalade ou Couché)
  jauge -1..+1 vers la cible en PENCHER pas, arrêtée avant que la tête entre dans une boîte
SPRINT ET SPRINT TACTIQUE  (depuis Accroupi, Maj relève d'abord s'il y a la place; l'endurance remonte après un délai)
  Debout --Maj, avance, au sol, ni tir ni visée--> Sprint --Maj relâché, arrêt, tir, visée--> Debout
  Debout|Sprint --2e appui sous DOUBLE_APPUI, endurance > 0--> SprintTactique
  SprintTactique --endurance vide, ou action des mains autre qu'un changement--> Sprint
  fin d'un sprint --> minuterie sprint→tir de l'arme (plus longue après le tactique)
GLISSADE  (direction figée à l'entrée, vue libre, un délai empêche d'enchaîner)
  Sprint|SprintTactique --C, sprint depuis GLISSADE_ELAN, au sol--> Glissade
  Glissade --fin de durée ou choc--> Accroupi   --C, place libre--> Debout   --Espace--> saut   --vide--> Air
  raccourci assumé: après un saut ou une chute depuis une glissade, la vitesse redevient normale
ACCROUPI ET COUCHÉ  (hauteur et œil progressifs; toute montée est refusée sans hauteur libre)
  Debout <--C--> Accroupi <--X--> Couché     Debout --X--> Couché     Accroupi|Couché --Espace--> Debout (sans saut)
  pendant l'entrée ou la sortie du couché: ni tir ni visée
  raccourci assumé: couché, le corps reste un disque pour les collisions (les jambes passent dans les murs)
ESCALADE  (non annulable; le cœur fige départ et arrivée: monter puis avancer)
  Debout|Sprint|SprintTactique|Air --Espace, avance, rebord valide--> Escalade --fin--> Debout ou Accroupi; mains: Sortir
  rebord valide: dessus d'une boîte, plus haut que le pas franchissable, au plus REBORD_MAX, à portée, place accroupi
  Espace sans rebord valide --> saut normal (au sol seulement)
GRENADE  (départ à l'œil, selon lacet et tangage de ce pas: aucun lancer à travers un mur)
  Prêt --G--> Goupille --fin--> Cuisson (mèche lancée) --G relâché--> Lancer --pas de départ--> projectile --fin--> Sortir
  Goupille --changement d'arme, stim--> annulée, rien de consommé     (appui bref: lance dès la fin de la goupille)
  Cuisson --mèche à 0--> explosion en main     --mort--> grenade au pied, mèche restante     (focus perdu = relâcher)
  projectile: gravité -> rebond (normale et tangente amorties) -> repos; mèche à 0 -> explosion
  explosion: dégâts selon la distance, lanceur compris, si tête, torse ou pieds sont visibles du centre
STIM
  Prêt --V, stock > 0, vie ou endurance incomplète--> Stim --VALIDATION: consommé, endurance pleine, soin lancé
  Stim --fin--> Sortir     un dégât reçu pendant le soin l'arrête
PLAQUE  (étape butin)
  Prêt --T, réserve > 0, blindage < max--> Plaque --VALIDATION: +1 plaque--> --fin--> Plaque si T réappuyé, sinon Sortir
```

## 4. Qui annule ou bloque quoi

✓ les deux continuent · **C** la demande annule l'état en cours · ✗ refusée · — même état.
« Gren. » = goupille, cuisson, lancer (trois valeurs dans cet ordre quand elles diffèrent).

| Demande \ En cours | Sprint | Tactique | Glissade | Air | Escalade | Rechar. | Changement | Gren. | Stim/Plaque |
|---|---|---|---|---|---|---|---|---|---|
| Visée | C | C | ✓ | ✓ | ✗ | ✗ | ✗ | ✗ | ✗ |
| Tir | C¹ | C¹ | ✓ | ✓ | ✗ | C² | ✗ | ✗ | ✗ |
| Recharger | ✓ | C | ✓ | ✓ | ✗ | — | ✗ | ✗ | ✗ |
| Changer d'arme | ✓ | ✓ | ✓ | ✓ | ✗ | C | C | C / ✗ / ✗ | C |
| Grenade | ✓ | C | ✓ | ✓ | ✗ | C | C | — | C |
| Stim | ✓ | C | ✓ | ✓ | ✗ | C | C | C / ✗ / ✗ | stim: —; plaque: C |
| Plaque | ✓ | C | ✓ | ✓ | ✗ | C | C | ✗ | stim: ✗; plaque: — |
| Sprint | — | — | ✗ | ✗ | ✗ | ✓ | ✓ | ✓ | ✓ |
| Sprint tactique | C | — | ✗ | ✗ | ✗ | C | ✓ | ✗ | ✗ |
| Accroupi | C³ | C³ | C debout | ✗ | ✗ | ✓ | ✓ | ✓ | ✓ |
| Couché | C | C | ✗ | ✗ | ✗ | ✓ | ✓ | ✓ | ✓ |
| Saut | ✓ | ✓ | C | ✗ | ✗ | ✓ | ✓ | ✓ | ✓ |
| Escalade | C | C | ✗ | C | — | C | C | ✗ | C |
| Pencher | ✗ | ✗ | ✗ | ✗ | ✗ | ✓ | ✓ | ✓ | ✓ |

¹ Le tir part après la minuterie sprint→tir (la visée monte pendant ce temps). ² S'il reste une balle. ³ Glissade, ou accroupi sans élan.
Demandes au même pas *(proposition)*: escalade, grenade, stim, plaque, changement, rechargement, tir, visée.
La mort annule tout. Tir ou visée tenus empêchent de sprinter.

## 5. Valeurs

30 pas = 1 s. « Deviné » = aucune source, mon estimation. [n] = valeur ou référence Warzone, sources sous les tableaux.

| Arme (en pas) | Fusil | P.-mitrailleur | Précision | Pistolet | Origine |
|---|---|---|---|---|---|
| Chargeur (balles) | 30 | 30 | 5 | 15 | *(proposition)* deviné |
| Rechargement tactique | 78 | 60 | 90 | 45 | *(proposition)* fusil: M4 2600 ms [1]; reste deviné |
| Rechargement vide | 96 | 75 | 108 | 57 | *(proposition)* deviné |
| VALIDATION rechargement | 70 % | 70 % | 70 % | 70 % | *(proposition)* deviné, arrondi en dessous |
| `VISEE` (entrée = sortie) | 7 | 6 | 12 | 5 | *(proposition)* fusil: M4 235 / 240 ms [1]; reste deviné |
| Sprint→tir | 6 | 4 | 9 | 4 | *(proposition)* fusil: M4 180 ms [1] porté à 200 ms; reste deviné |
| Ranger | 10 | 8 | 12 | 6 | *(proposition)* deviné; M4 667 ms [1], jugé lent |
| Sortir | 15 | 12 | 18 | 9 | *(proposition)* deviné; M4 933 ms [1], jugé lent |

| Nom | Valeur | Origine |
|---|---|---|
| Marche / sprint | 4,5 / 7,0 m/s | *(proposition)* déjà dans `player.rs` |
| Accroupi; couché; facteur en visée | 2,5 m/s; 1,0 m/s; ×0,6 | *(proposition)* deviné |
| Sprint tactique: vitesse; endurance | 8,5 m/s; 120 pas (4 s) | *(proposition)* vitesse devinée; durée [2] |
| Endurance: délai; remplissage complet | 30 pas; 150 pas | *(proposition)* deviné |
| `DOUBLE_APPUI`; sprint→tir en plus après le tactique | 9 pas; +4 pas | *(proposition)* deviné |
| `GLISSADE_ELAN`; durée; délai | 9; 24; 30 pas | *(proposition)* deviné; Warzone: maximum 1,3 s sous stim en 2022 [3] |
| Vitesse de glissade | de 9,0 à 3,0 m/s, linéaire | *(proposition)* deviné |
| Hauteur / œil debout | 1,8 / 1,65 m | *(proposition)* valeurs actuelles du code |
| Hauteur / œil: accroupi; glissade; couché | 1,2 / 1,05; 1,1 / 0,9; 0,6 / 0,4 m | *(proposition)* deviné |
| Transition accroupi; couché | 6 pas; 15 pas | *(proposition)* deviné |
| `PENCHER`; décalage; roulis de caméra | 6 pas; 0,4 m; 12° | *(proposition)* deviné |
| `REBORD_MAX`; portée; durée basse (≤ 1,1 m) / haute | 2,0 m; 0,7 m; 12 / 24 pas | *(proposition)* deviné |
| Goupille; mèche | 9 pas; 105 pas (3,5 s) | *(proposition)* deviné; Warzone « environ 3 s » [4] |
| Lancer; pas de départ | 9 pas; 4 | *(proposition)* deviné |
| Vitesse; relèvement; gravité | 20 m/s; +0,1 rad; 14 m/s² | *(proposition)* deviné; gravité du joueur |
| Rayon; rebond normal; tangent; repos | 0,1 m; ×0,4; ×0,7; sous 1 m/s | *(proposition)* deviné |
| Dégâts d'explosion | 150 jusqu'à 2 m, puis jusqu'à 0 à 7 m | *(proposition)* deviné |
| Grenades portées; stims portés | 2; 2 | *(proposition)* deviné |
| Stim: geste; VALIDATION; soin jusqu'au maximum | 21 pas; pas 15; 60 pas (2 s) | *(proposition)* geste deviné; soin [5], endurance [6], interruption [7] |
| Plaque: geste; VALIDATION | 36 pas; pas 30 | *(proposition)* deviné; Warzone 2021: environ 7 s pour 3 [8] |
| Vie; plaques; réserve portée | 100; 3 × 50; 5 | *(proposition)* spec pour vie et plaques [9]; réserve devinée |
| Régénération de la vie | après 150 pas sans dégât, 1 par pas | *(proposition)* deviné, absente de la spec |

Sources (2026-11-28): [1] [ggranked, M4](https://ggranked.com/games/call-of-duty-warzone/meta/weapons/m4) ·
[2] [Dexerto 2024, tactique de 2 à 4 s](https://dexerto.com/call-of-duty/black-ops-6-warzone-makes-crucial-tactical-sprint-armor-plate-live-ping-changes-2979385) ·
[3] [dbltap 2022](https://dbltap.com/posts/stims-nerfed-h4-blixen-name-bug-fixed-in-may-26-warzone-update-01g439rnshxe) ·
[4] [GameWith](https://gamewith.net/cod-modernwarfare/article/show/12072) (extrait de recherche seulement, page en erreur 404) ·
[5] [Games Atlas](https://www.gamesatlas.com/cod-modern-warfare-2/tacticals/stim-medical-syringe) ·
[6] [Dexerto, fiche stim](https://www.dexerto.com/wikis/warzone/equipment/tactical/stim/) ·
[7] [Dexerto, interruption](https://dexerto.com/call-of-duty/long-awaited-warzone-stim-shot-nerf-coming-later-in-season-3-reloaded-1831707) ·
[8] [Mein-MMO, mesure d'un testeur](https://mein-mmo.de/en/cod-warzone-how-to-equip-your-armor-faster-and-save-important-time,661141) ·
[9] Warzone récent serait à 150 de vie et 150 de blindage
([notes officielles](https://www.callofduty.com/patchnotes/2026/03/call-of-duty-bo7-warzone-season-02-reloaded-patch-notes): extrait de recherche, page non lue).
Aucune source pour le penchement, l'escalade et les transitions de posture.

## 6. Cœur et page

| Cœur (décide) | Page (montre) |
|---|---|
| états, minuteries, munitions, stocks, vie | clips joués à l'avancement reçu (chapitre 8) |
| hauteur de l'œil, décalage penché, vitesses | caméra interpolée, roulis, champ de vision en visée, balancement |
| projectiles, explosions, ligne de vue | modèles, effets, sons, interface |
| rien | **inspection** (I): lancée si mains prêtes, coupée par toute action |
| aucune prédiction en V1 | la souris reste appliquée tout de suite (spec) |

### Commandes

`Command` = `seq, f, s, yaw, pitch, b, p`. `b` = touches tenues, `p` = appuis depuis le dernier envoi (champs de bits `u16`,
à la place de `sprint` et `jump`). Le pont réunit (OU) `b` et `p` entre deux pas: aucun appui bref n'est perdu. Le cœur
**consomme `p` une seule fois**, même s'il rattrape plusieurs pas. Touches par position physique (`e.code`), modifiables plus tard.

| Action | `e.code` (AZERTY) *(proposition)* | Champ | Acceptée par le cœur si (sinon ignorée) |
|---|---|---|---|
| Se déplacer | `KeyW/A/S/D` (ZQSD) | `f`, `s` | valeurs bornées à [-1, 1] |
| Sprint (×2 tactique) | `ShiftLeft/Right` | `b`, `p` | conditions du chapitre 3, endurance comptée par le cœur |
| Saut, escalade | `Space` | `p` | au sol, ou rebord valide |
| Accroupi, glissade | `KeyC` (C) | `p` | place libre; élan et délai pour glisser |
| Couché | `KeyX` (X) | `p` | au sol, place libre pour se relever |
| Pencher | `KeyQ` / `KeyE` (A / E) | `b` | posture permise, tête libre |
| Tir / visée | clic gauche / droit | `b`, `p` / `b` | tableau du chapitre 4, cadence, balles |
| Recharger | `KeyR` (R) | `p` | chargeur non plein, réserve > 0 |
| Arme 1, 2, autre | `Digit1` (&), `Digit2` (é), molette | `p` | emplacement occupé et différent |
| Grenade | `KeyG` (G) | `p`, `b` | stock > 0; cuisson comptée par le cœur |
| Stim | `KeyV` (V) | `p` | stock > 0, vie ou endurance incomplète |
| Plaque | `KeyT` (T) | `p` | réserve > 0, blindage incomplet |
| Interagir | `KeyF` (F) | `p` | à portée (étape butin) |
| Inspecter | `KeyI` (I) | aucun | page seule |

`Ctrl` est évité (avec ZQSD il déclenche des raccourcis du navigateur); menu du clic droit désactivé. Pour toute commande:
objet JSON ≤ 256 octets, aucun champ inconnu, nombres finis et bornés, **bit inconnu = commande refusée**, `seq` croissant;
joueur mort = tout ignoré.

### Instantané

`tick, seq, pos, ground` restent. Ajouts en entiers (cm, milliradians) pour rester courts:

| Clé | Contenu | Octets estimés |
|---|---|---|
| `me` | œil, penchement, état et pas de `Move` et `Hands`, visée, arme, balles et réserves, grenades, stims, plaques, vie, blindage, endurance | 250 |
| `o` | par ennemi **perçu**: numéro, position, vue, états, pas, penchement, arme, apparence | 15 × 60 = 900 |
| `g` | grenades perçues: numéro, position | 32 × 30 = 960 |
| `ev` | événements des 10 derniers pas (numéro, type, position): tir, pas, rebond, explosion | 20 × 35 = 700 |

Environ 2,8 Ko, plafond testé à 4 Ko *(proposition)*, soit 120 Ko/s au pire. La mesure connue (1,3 à 1,9 ms l'aller-retour
jusqu'à 10 Ko) ne prouve pas un flux continu: à mesurer dès la première tranche. Les événements sont répétés (la page
dédoublonne), car un rattrapage ou la page peut sauter un instantané.

**Perception** *(proposition)*: un ennemi est envoyé si un segment libre relie mon œil à sa tête, son torse ou ses pieds
(toutes directions, la vue tourne vite), puis encore 15 pas. Entendu sans être vu: un son à 1 m près, jamais son état.
Une grenade: visible, ou à moins de 15 m.

### Ce qu'une page tricheuse ne doit pas pouvoir faire

- Choisir position, vitesse, posture, hauteur d'œil, arrivée d'une escalade ou départ d'une grenade.
- Raccourcir une durée, tirer plus vite, recharger sans réserve, cuire au-delà de la mèche, lancer plus qu'elle ne porte.
- Regagner de l'endurance ou glisser sans délai; se pencher ou escalader à travers un mur.
- Connaître un ennemi non perçu ou une caisse fermée; faire planter ou saturer le cœur (une commande en attente, bornée).

Elle **peut** encore viser parfaitement et appuyer au rythme idéal (anti-triche plus tard). Recul et dispersion devront donc
être calculés dans le cœur. Les zones touchées sont des tailles fixes du cœur (contrat, §6): aucun avantage d'apparence.

## 7. Ce qui change dans le code existant (`dernier-souffle`)

| Fichier | Changement |
|---|---|
| `protocol.rs` | `b`, `p` à la place de `sprint`, `jump`; refus des bits inconnus |
| `bridge.rs` | réunion de `b` et `p` (aujourd'hui `jump` seul); export de la table des durées au lancement |
| `player.rs` | `HEIGHT` constante → hauteur selon la posture (murs, sol, plafond); `jump_held` disparaît; vitesse selon `Move`; la glissade mémorise direction et élan (aujourd'hui aucune vitesse horizontale gardée); escalade; la fonction `slide` est renommée et dit si elle a été bloquée |
| `map.rs`, `terrain.rs` | **requête de segment**: parcours des cases (`near` ne couvre que 2 m), segment contre boîte orientée, marche sur le relief, point et normale. Une seule fonction pour grenades, ligne de vue, penchement, puis balles |
| nouveaux `hands.rs`, `weapons.rs`, `projectile.rs` | mains, table des armes, grenades (par segments: aucun mur mince traversé) |
| `world.rs` | 1 joueur → 16, grenades, événements, perception; instantané étendu |
| `lib/input.ts` | `CommandJson`, `KEYS`, appuis brefs pour toutes les actions, boutons de souris, molette |
| `lib/render.ts`, `components/Game.tsx` | `EYE` fixe → valeur reçue; `readSnapshot` étendu; bras, corps et clips |
| tests | `snapshot_reports_the_state` (4 clés aujourd'hui), saut, `random_command`, `w.player`, textes JSON des commandes |

## 8. Première personne — **décidé le 2026-11-28**

**Bras de première personne séparés, avec leurs animations; corps entier vu par les autres.** (Écarté: un seul corps avec la caméra dans la tête.)

Squelette, découpe, points d'attache et noms des clips: contrat, §3 à §9. Ce que cette décision implique:
- **Cœur: une seule chronologie d'action pour les deux.** Il ignore bras, corps et clips. Il publie, pour moi comme pour les
  autres, l'état, sa variante (tactique/vide, basse/haute), le pas et l'arme; durées et VALIDATION viennent de sa table,
  exportée une fois au lancement. Les deux clips se lisent au même avancement, sans horloge propre; une annulation les coupe
  ensemble. L'œil, le tir et le départ de la grenade viennent du cœur, jamais d'un os.
- **Clips de bras** (`fp_`): un par action et par catégorie d'arme, plus les communs (grenade, stim, plaque, escalade, glissade),
  avec les mêmes images et repères que le clip du corps. Le repère `commit` tombe sur VALIDATION (et `release` sur le pas de
  départ *(proposition)*). Seule l'inspection n'existe qu'en bras. Coût: deux clips par action; la spec ne cite aucune
  source de clips de bras, à chercher ou à créer.
- **Apparences (manches et gants):** les bras sont découpés de la même apparence à l'import, donc identiques à ce que les
  autres voient. Une apparence n'apporte aucune animation et passe la même vérification. Gants épais et manches larges
  sont à contrôler sur l'arme et en visée.
- **Rendu:** bras placés sur la caméra et dessinés par-dessus le décor (ils n'entrent pas dans les murs), coût pris sur la part
  « arme et effets » de la spec. Accepté en V1: je ne vois ni mes jambes ni mon ombre.

## 9. Les autres mécaniques (spec, chapitres 3 et 9)

| Mécanique | Version | Étape de la spec |
|---|---|---|
| Tir, dégâts, mort, bots | première | 3 |
| Butin et caisses, inventaire (2 armes, 2 équipements), atouts, plaques, gaz (5 phases) | première | 4 |
| Avion, saut, chute libre, parachute (états de `Move`, mains bloquées) | première | 5 |
| Finale et récompenses | première | 6 |
| Seconde chance par duel, stations d'achat et argent, contrats, véhicules, largages d'équipement | plus tard | après V1 |
| À terre et réanimation (utile avec des équipiers), marquage, redéploiement, soutiens aériens | plus tard *(proposition)* | après V1 |
| Mêlée, dégâts de chute (non cités par la spec) | plus tard *(proposition)* | après V1 |

Noms et contenus originaux, rien d'Activision.

## 10. Ordre de réalisation

Chaque tranche: tests du cœur sans fenêtre, rejeu identique, commandes absurdes, puis **tu essaies**. La page anime d'abord
avec des formes simples; bras et corps définitifs arrivent quand le contrat de squelette est prêt.

| # | Tranche | Terminée quand |
|---|---|---|
| 1 | Commandes `b`/`p`, accroupi, œil dans l'instantané | aucun appui perdu; pas de relevé sous un plafond; flux mesuré |
| 2 | Sprint tactique, glissade | endurance et délais tenus; jamais dans un mur |
| 3 | Table des armes, changement, rechargement, visée, sprint→tir, premiers bras | cases du tableau testées; munitions conservées; clip calé sur VALIDATION |
| 4 | Requête de segment, penchement | comparée à la force brute; tête jamais dans un mur |
| 5 | Escalade | arrive toujours sur une place libre, partout sur la carte |
| 6 | 16 joueurs (cibles immobiles), vie, corps animé | mêmes règles pour tous; bras et corps au même instant |
| 7 | Grenade | rebonds sans traverser; un abri protège |
| 8 | Stim, plaques, régénération | VALIDATION et interruption testées |
| 9 | Perception et événements | un ennemi jamais perçu n'apparaît pas; instantané sous le plafond |
| 10 | Couché (si gardé) | entrées, sorties, plafonds |

## 11. Questions pour toi (la plus importante d'abord)

1. Se pencher: touches A / E tenues *(proposition)*, ou aussi automatiquement en visant à un coin ?
2. Santé: 100 + 3 plaques de 50 avec régénération après 5 s *(proposition)*, sans régénération, ou 150 + 150 ?
3. Le couché dans la première version (tranche 10) ou plus tard ? Il ajoute beaucoup d'animations, en bras et en corps.
4. Visée et penchement tenus, accroupi en bascule *(proposition)*: d'accord ?

## 12. Addendum — physique secondaire (**approuvé le 2026-11-28**: « ok physique »)

Demande après essai du jeu: « la gravité, le recul, le moment, l'impact ». Remplace pour ces points le non-but du chapitre 1.
Toutes les valeurs sont des propositions, à régler en jouant. La colonne « valeurs proposées » de
`../research/2026-11-28-reference-warzone.md` remplace les exemples chiffrés ci-dessous.

| Point | Cœur (décide) | Page (montre) |
|---|---|---|
| Recul | motif fixe par arme (montée puis dérive latérale, en mrad par balle), retour au repos après la rafale; réduit en visant et accroupi. Le décalage s'ajoute à la vue **dans le cœur** et revient dans l'instantané: la page ne peut pas le supprimer, le joueur le compense à la souris | caméra qui suit ce décalage, secousse, recul visible de l'arme et des bras |
| Dispersion | cône selon visée, mouvement, saut, glissade; tirage déterministe (même graine, même résultat) | réticule qui s'ouvre |
| Balles et gravité | projectiles avec vitesse et chute, avancés pas par pas avec la requête de segment (aucun mur mince traversé). Ex.: fusil 700 m/s, pistolet 350 m/s, gravité 9,81 m/s² | traçantes, éclair, douille |
| Moment (inertie du corps) | accélération et freinage sur quelques pas au lieu d'une vitesse instantanée; faible contrôle en l'air; ralentissement après une chute | inertie de l'arme aux virages, arrêts et réceptions |
| Impacts | point, normale et matière envoyés comme événements | marque sur la surface, poussière, étincelles, éclats de bois, son |
| Mort | durée et position | animation de mort du squelette, posée au sol |

Pas de moteur physique ajouté (nouvelle dépendance non nécessaire pour ces points). Non prévu ici: pénétration des
balles, objets du décor qui bougent, poupée de chiffon.

## 13. Fiches d'armes (demande du 2026-11-28: chaque arme chargée avec ses caractéristiques, sur le modèle de Warzone)

Un fichier par arme (`crates/game-core/weapons/<id>.json`), **compilé dans l'exécutable** (`include_str!`) et vérifié au
démarrage et par les tests (bornes, champs inconnus refusés). Ni la page ni un fichier modifié à côté du jeu ne change une
statistique. Ajouter une arme = ajouter une fiche et un modèle, sans toucher aux règles.

| Bloc | Champs |
|---|---|
| Identité | identifiant, nom affiché (noms originaux), catégorie |
| Munitions | chargeur, réserve de départ et maximale |
| Tir | automatique ou coup par coup, cadence |
| Maniement | rechargement tactique et vide (et instant de validation), mise en visée, sortie, rangement, délai sprint vers tir, vitesse de marche et en visée |
| Recul (cœur) | vertical et horizontal par balle (motif), premier coup, tir soutenu, retour au repos, réduction en visant et accroupi |
| Dispersion (cœur) | hanche, visée, mouvement, saut, glissade |
| Balistique (cœur) | vitesse, chute |
| Dégâts (cœur) | paliers par distance, multiplicateurs tête, torse, jambes |
| Apparence (page) | modèle, matériaux, points d'attache (mains, viseur, bouche, chargeur), animations, position hanche et visée, recul visuel, sons |

- **Cadence** *(proposition)*: comptée en dixièmes de pas pour reproduire des cadences moyennes comme 750 coups/min, au lieu
  des seuls multiples de pas.
- **Plus tard:** accessoires = modificateurs en pourcentage d'une fiche; un « plan » = une arme avec ses accessoires.
- **Skins** *(proposition)*: apparence seule. Les personnages gardent les mêmes zones touchées et vitesses.
- Ordre: les blocs identité, munitions, tir, maniement et apparence d'abord (tâche 9s); recul, dispersion, balistique et
  dégâts avec les tâches 11 et 6.
