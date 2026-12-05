# Recherche: rustx pour le jeu temps réel sur matériel faible

Statut: plan d'expériences. Rien n'est mesuré. Chaque chiffre ci-dessous est une
**cible proposée**, à confirmer ou à corriger par la mesure de l'expérience E0.

## 1. Objectif

Un jeu 3D à la première personne, d'une quarantaine de joueurs, qui tient
**60 FPS** (plancher acceptable: 30 FPS stables) sur la machine de référence.
Le critère est le FPS et la régularité des images. La consommation électrique et
la chaleur ne sont pas des objectifs.

Machine de référence: Intel Core i3-4000M (2 cœurs, 4 threads), Intel HD Graphics
4600 (1 Go partagé), 7,4 Go de RAM, Windows 10, WebView2.

## 2. Thèse

> Sur un GPU intégré limité par le remplissage et la bande passante, on gagne
> plus en **ne recalculant pas** (précalcul, cache, réutilisation temporelle)
> qu'en calculant plus vite. Ce qui a peu de degrés de liberté se précalcule;
> ce qui en a beaucoup se calcule.

| Ce qui varie | Degrés de liberté | Stratégie |
|---|---|---|
| Fond lointain, ciel, écrans, feu, fumée, eau | temps | vidéo ou flipbook décodé |
| Éclairage d'un décor fixe | direction de la lumière (2 D) | quelques bases précalculées, mélangées |
| Personnages éloignés | angle de vue + pose | imposteurs |
| Décor vu de partout | position + direction de la caméra (5 à 6 D) | calculé (pas de précalcul) |
| Ombrage des surfaces | caméra + lumière + temps | cache de shading, rafraîchi moins souvent que l'image |

Limites connues: les codecs vidéo avec pertes dégradent les normales et la
profondeur; le décodeur matériel gère peu de flux simultanés; l'accès aléatoire
dans une vidéo est lent.

## 3. Méthode de mesure (commune à toutes les expériences)

- Scène de référence fixe: carte sombre avec brouillard, caméra sur un parcours
  scripté et identique à chaque essai, personnages animés en nombre croissant.
- Résolution fixe (par exemple 1280x720), même fenêtre, même processus de fond.
- Relevés: FPS moyen, temps d'image au 95e et au 99e centile (les saccades comptent
  plus que la moyenne), mémoire GPU utilisée.
- Source des temps: horodatages de `requestAnimationFrame`; requêtes de temps GPU
  (`EXT_disjoint_timer_query_webgl2`) si le pilote les expose; profil via le port de
  débogage de WebView2 (`--remote-debugging-port`) sinon.
- Chaque expérience est comparée à la référence **E0** et à son équivalent
  « calculé ». Seuil d'abandon écrit à l'avance: si le gain est inférieur à ce
  seuil, on ne garde pas l'idée.

## 4. Expériences

### E0. Référence et goulot
- Faire: scène de référence en Three.js dans le webview de rustx, sans optimisation.
  Faire varier la résolution de rendu (100 %, 75 %, 50 %) et le nombre de triangles.
- Mesurer: si le FPS suit la résolution, le goulot est le remplissage; s'il suit les
  triangles ou les appels de rendu, c'est le CPU ou la géométrie.
- Décide: l'ordre de toutes les autres expériences.
- Abandon: sans objet. Cette expérience est obligatoire.

### E1. Résolution dynamique + brouillard + plan lointain court
- Faire: rendu à 60 à 75 % puis étirement, avec contrôle du facteur selon le temps d'image.
- Cible proposée: au moins +30 % de FPS sans dégradation visible dans l'ambiance sombre.
- Abandon: gain inférieur à 10 %.

### E2. Vidéo en texture
- Faire: décoder un flux H.264 (puis AV1/VP9 si le matériel les gère) et l'utiliser
  comme texture animée (fond, écran, fumée). Comparer avec le même effet en shader.
- Mesurer: coût par image, nombre de flux simultanés tenables, coût de la copie
  vers la texture (WebGL contre WebGPU `importExternalTexture`, si disponible).
- Cible proposée: au moins 2 flux 720p sans perte de FPS mesurable.
- Abandon: la copie annule le gain, ou un seul flux fait chuter le FPS.

### E3. Lumière par bases précalculées
- Faire: lightmap directionnelle à 3 directions (radiosity normal mapping) ou
  harmoniques sphériques d'ordre 1, mélangée avec la direction du soleil. Mesurer le
  coût contre une ombre dynamique (shadow map).
- Cible proposée: coût par pixel inférieur à celui d'une shadow map, qualité
  acceptable pour un cycle de lumière simple.
- Abandon: la mémoire des bases dépasse le budget texture (300 à 400 Mo au total),
  ou le rendu est plat.

### E4. Imposteurs octaédriques
- Faire: personnages éloignés remplacés par des imposteurs (vues précalculées avec
  profondeur). Faire varier le nombre de vues et la distance de bascule.
- Mesurer: gain de FPS avec 40 personnages, mémoire, visibilité du changement.
- Abandon: le raccord avec le modèle 3D est visible à distance de jeu normale, ou
  la mémoire dépasse le budget.

### E5. Cache de shading dans l'espace texture
- Faire: calculer l'éclairage des surfaces dans leur espace texture à 15 à 30 Hz,
  et le réutiliser pendant que la caméra se déplace à 60 Hz. Variante: rendre à
  30 Hz et interpoler à 60 Hz par reprojection.
- C'est la piste la plus incertaine et la plus prometteuse.
- Cible proposée: au moins +40 % de FPS à qualité comparable.
- Abandon: traînées ou scintillement visibles, ou le surcoût de gestion du cache
  annule le gain.

### E6. Boucle de jeu et pont (côté rustx)
- Faire: boucle à pas fixe, canal binaire via le protocole custom
  (`fetch` -> `ArrayBuffer`), thread de sim propriétaire du monde.
- Mesurer: octets et millisecondes par image, avec et sans le canal binaire.
- Abandon: le pont actuel n'est pas le goulot (voir E0).

## 4b. Résultats E0 (partiels) — 2026-11-25

Projet: `../rustx-bench`, build release, 1280x720, **une seule exécution**, scène
synthétique (Lambert, sans texture, sans ombre, sans post-traitement). Données brutes:
`../rustx-bench/bench-results.json`.

- Le GPU est bien le HD 4600 (ANGLE / Direct3D 11), WebGL2 disponible, Chromium 158. Pas
  de rendu logiciel.
- Plancher du banc (scène vide, lecture synchrone): environ 2,2 ms par image.
- **Remplissage**: 6 couches translucides plein écran = 8,7 ms à 100 %, 5,6 ms à 75 %,
  3,5 ms à 50 %. Après retrait du plancher, le coût suit à peu près le nombre de pixels.
  La résolution dynamique (E1) agit donc directement.
- **Géométrie** (icosaèdres de 20 triangles, instanciés): 2k = 3,3 ms, 10k = 5,8 ms,
  40k = 12,1 ms, 100k = 28,6 ms (35 FPS). Environ 80 millions de triangles par seconde,
  soit un budget pratique de l'ordre de 200 000 à 300 000 triangles par image à 60 FPS.
- **Appels de rendu**: 200 = 4,1 ms, 1000 = 8,7 ms, soit environ 6,5 µs par appel.
- **Brouillard**: coût négligeable (5,88 ms contre 5,79 ms).
- Hors synchro, tout tient 60 FPS (plafond du vsync) sauf 100k instances (35 FPS).

Ce que ça ne dit pas encore: le coût des fragments réels (textures, éclairage PBR, ombres,
post-traitement), des personnages animés, et la variance d'une exécution à l'autre. Les
p95 en mode synchrone (9 à 19 ms même scène vide) sont du bruit de mesure: ne se fier
qu'aux moyennes. Le pont Rust/page n'est pas sollicité par ce banc, donc E6 reste sans
justification chiffrée.

## 4c. Résultats E0b — 2026-11-25

Même projet, deux passes, 1280x720, sol + 300 boîtes texturées (1024 px), brouillard.
Valeurs: moyenne synchrone en ms par image (deux passes), puis temps CPU de soumission.
Données: `../rustx-bench/bench2-results.json`. Écart entre les deux passes: jusqu'à 1,5 ms
(un point à 3 ms d'écart sur J @75 %): lire ±1 ms.

| Cas | Total (ms) | CPU (ms) |
|---|---|---|
| A sans éclairage, texturé (cuit) | 3,3 à 3,7 | 1,2 |
| B Lambert, 1 soleil | 3,1 à 4,3 | 1,0 à 1,9 |
| C PBR, 1 soleil | 3,6 | 1,0 à 1,3 |
| D PBR + 4 lumières ponctuelles | 5,4 à 5,6 | 1,0 |
| E PBR + ombre 1024 | 6,8 | 2,5 à 3,1 |
| F PBR + ombre 2048 | 9,4 à 9,9 | 2,5 à 3,0 |
| G sans éclairage + 1 passe de post | 4,1 à 4,4 | 1,2 à 1,4 |
| H PBR + 40 personnages animés (2k tri., 24 os) | 7,1 à 7,5 | 2,8 |
| I COMPLET (PBR + ombre 1024 + post + 40 pers.) @100 % | 11,7 à 12,9 | 5,2 à 5,8 |
| J COMPLET @75 % | 10,2 à 13,1 | 4,9 à 7,2 |
| K COMPLET @50 % | 9,6 à 11,2 | 5,0 à 6,1 |

Lecture:
- Tout tient 60 FPS, y compris COMPLET (marge d'environ 4 à 5 ms sur 16,7).
- Les coûts s'additionnent à peu près: 3,6 (base) + 3,2 (ombre) + 3,6 (personnages) + 0,7
  (post) ≈ 11 ms, ce qui est le COMPLET mesuré.
- **Le coût par pixel n'est pas le goulot de cette scène**: passer COMPLET de 100 % à 50 %
  de résolution ne gagne que 1 à 3 ms. Ce que E0 suggérait (la résolution comme levier
  principal) ne vaut que pour un fort recouvrement de pixels (les 6 couches plein écran).
- Les coûts qui comptent sont **indépendants de la résolution**: la passe d'ombre
  (3 ms à 1024, 6 ms à 2048), les personnages animés (3,6 ms GPU + 1,5 ms CPU pour 40),
  chaque lumière ponctuelle (environ 0,5 ms), et **la soumission CPU (5 à 7 ms sur le fil
  principal du webview, soit un tiers à la moitié du budget)**.
- Les compteurs `calls`/`triangles` des cas avec post sont ceux de la dernière passe
  (le quad plein écran): ne pas les utiliser.

Limites: scène simple (une texture, pas de normal map, pas de transparence ni de
particules, une seule ombre, une seule passe de post). Un vrai jeu coûtera plus: la marge
de 4 à 5 ms est optimiste. Pas de logique de jeu ni de réseau sur le fil principal pendant
la mesure.

## 4d. Résultats E2 à E6 — 2026-11-25

Même projet (`../rustx-bench`), 1280x720, deux passes sauf mention, moyenne synchrone en
ms par image. Bruit à lire comme ±1 ms. Données: `bench3-results.json` (E3+E4),
`bench4-results.json` (E2), `bench5-results.json` (E5), `bench6-results.json` (E6, parties
1 et JSON), `bench6b-results.json` (E6, voie binaire).

### E3. Lumière précalculée relightable — GAIN CONFIRMÉ
| Cas | Total (ms) | CPU (ms) |
|---|---|---|
| PBR + ombre 1024, soleil dynamique | 6,5 à 7,4 | 2,2 à 3,2 |
| PBR sans ombre, soleil dynamique | 3,8 à 4,1 | 1,3 |
| sans éclairage, statique (cuit) | 3,4 à 3,9 | 1,1 à 1,3 |
| 3 lightmaps directionnelles mélangées par la direction du soleil | 3,8 à 4,3 | 1,1 à 1,4 |
| idem, 2 jeux de lightmaps (heure du jour) | 4,2 à 4,3 | 1,3 à 1,4 |

Le mélange de 3 lightmaps coûte environ 0,4 ms de plus qu'une surface cuite fixe, et
**2,7 à 3 ms de moins** (et 1,1 à 1,8 ms de CPU de moins) que PBR avec ombre dynamique.
Limites: lightmaps procédurales (bruit), donc la qualité visuelle n'est pas jugée; 3
directions de base ne reproduisent qu'approximativement un soleil qui tourne; les ombres
des objets mobiles ne sont pas couvertes; mémoire: 6 lightmaps 512x512 RGBA8 = 6 Mo
(plus mipmaps) par jeu de surfaces, non compressées.

### E4. LOD, animation réduite, imposteurs — GAIN CONFIRMÉ
| Cas | Total (ms) | CPU (ms) |
|---|---|---|
| aucun personnage | 3,5 | 1,3 |
| 40 complets (2k triangles, 24 os) | 8,2 à 8,9 | 3,2 à 3,8 |
| 40 complets, os éloignés animés 1 image sur 4 | 7,1 à 7,6 | 2,5 à 2,9 |
| 8 complets + 32 low-poly (192 tri., 6 os) | 6,2 à 6,7 | 2,3 à 2,7 |
| 8 complets + 32 imposteurs (16 vues) | 4,7 à 4,8 | 1,7 à 1,8 |

Les personnages passent de 4,7 à 5,4 ms à environ 1,2 ms avec des imposteurs (**environ
75 % de moins**). Limites: imposteurs en pose figée, couleur unie, sans éclairage; 16 vues
seulement; le raccord avec le modèle complet (apparition brusque) n'est pas évalué. Des
imposteurs animés demanderaient un atlas par image, ce qui rejoint E2.

### E5. Cache de shading dans l'espace texture — ABANDONNÉ (seuil atteint)
| Cas | Total (ms) |
|---|---|
| shading direct, 100 % | 4,3 à 4,4 |
| shading direct, 50 % | 2,6 à 3,1 |
| cache 1024, rafraîchi en entier à chaque image | 12,8 à 12,9 |
| cache 1024, 1/4 par image | 6,2 à 6,6 |
| cache 2048, rafraîchi en entier | 44 (25 FPS) |
| cache 2048, 1/4 par image | 13,0 à 13,3 |
| cache 2048, 1/8 par image | 7,9 à 8,5 |
| référence sans shading du sol | 3,0 à 3,9 |

Le cache coûte environ 9 ns par texel rafraîchi, donc proportionnellement à la surface de
l'atlas et **sans tenir compte de la visibilité**, alors que le shading direct profite du
rejet précoce en profondeur (les boîtes cachent une partie du sol). Le cache perd dans
toutes les configurations. Par extrapolation, il n'égalerait le direct qu'avec un
rafraîchissement d'environ 1/32 par image (une demi-seconde de retard), inutilisable avec
des lumières mobiles. Les deux coûts évoluent avec la lourdeur de la fonction d'éclairage,
donc rendre le shader plus lourd ne change pas le verdict. Non testé: ne rafraîchir que les
texels visibles (comme du virtual texturing), et la variante rendu à 30 Hz + interpolation.
Le shader « lourd » ne coûtait en fait que 0,9 ms à l'écran.

### E2. Vidéo en texture — UTILISABLE, GAIN NON DÉMONTRÉ
- H.264: décodage matériel (`powerEfficient` vrai, WebCodecs matériel vrai). VP9 et AV1:
  logiciel.
- Coût: environ +0,3 ms pour 1 flux 720p, +0,5 pour 2, +0,8 à 1,1 pour 4 (environ
  0,25 ms par flux). Images abandonnées: 4 à 10 %.
- Le **même effet en shader** (bruit à 4 octaves sur 4 plans) coûte environ +0,3 ms:
  aussi peu que la vidéo. La vidéo ne gagne donc que pour un contenu trop coûteux à
  calculer (fumée ou écrans pré-rendus, horizon lointain).
- Limites: un seul clip de 720p (1,4 Mo, 4 s, enregistré dans la page); la charge du bloc
  vidéo et de la bande passante mémoire n'est pas visible depuis la page.

### E6. Rendu dans un Worker et pont — WORKER CONFIRMÉ, PONT BINAIRE NON
Partie 1: scène COMPLÈTE avec une logique de jeu simulée par une boucle active de L ms sur
le fil principal.

| L (ms) | rendu sur le fil principal | rendu dans le Worker |
|---|---|---|
| 0 | 60 FPS | 59,8 à 60 FPS |
| 6 | 60 FPS | 59,8 à 60 FPS |
| 10 | 58 à 59 FPS, p99 33 ms | 59,3 à 60 FPS |
| 14 | **48,5 FPS**, p99 34 ms | **60 FPS**, p99 16,8 ms |

`OffscreenCanvas` et Three.js fonctionnent dans un Worker du webview. Le fil principal
peut passer d'environ 10 à plus de 14 ms de logique sans perdre d'images.

Partie 2, pont JSON (aller-retour page → Rust → page, avec re-rendu de la page, charge de
même taille dans les deux sens):
| Charge | 0 | 1 Ko | 10 Ko | 100 Ko | 1 Mo |
|---|---|---|---|---|---|
| ms | 1,3 | 1,3 | 1,9 | 8,0 | 91 |

Voie binaire (`fetch` d'un fichier accordé via `rustx::files::url`):
| Taille | 10 Ko | 100 Ko | 1 Mo | 8 Mo |
|---|---|---|---|---|
| ms | 3,9 | 7,6 | 33 | 190 |

Latence fixe d'environ 3,5 ms et 30 à 45 Mo/s. **Pour un petit état, la voie JSON est plus
rapide que la voie binaire.** Mon hypothèse de départ (un canal binaire en `fetch` à chaque
image) n'est pas soutenue par la mesure. Un canal binaire ne se justifie qu'au-delà de
100 Ko par image, ce qui est improbable pour l'état d'un jeu.
Non mesuré: le coût du `postMessage` entre la logique et le Worker, `SharedArrayBuffer`
(aucun en-tête d'isolation n'est servi, non vérifié), une vraie logique de jeu, des requêtes
simultanées. La première tentative de mesure binaire (`/assets/*.bin?i`) a renvoyé « not
found » et a été écartée.

## 4e. Résultats E7 — les gains se cumulent-ils ? — 2026-11-25

FULL = scène complète (PBR + ombre 1024 + 40 personnages complets, sans post-traitement).
OPT = lumière précalculée (3 lightmaps) + 8 personnages complets + 32 imposteurs.
Deux passes, 1280x720. Données: `../rustx-bench/bench7-results.json`.

| Où, cas | Coût réel par image (ms) | CPU (ms) |
|---|---|---|
| fil principal, FULL | 11,2 à 11,5 | 4,4 à 4,7 |
| fil principal, OPT | 4,6 à 4,9 | 1,4 |
| Worker, FULL | 10,7 à 11,2 | 4,5 à 4,9 |
| Worker, OPT | 4,3 à 4,6 | 1,05 à 1,2 |

OPT coûte **environ 6,5 ms de moins** que FULL (−58 %), dont environ 3 ms de CPU. La somme
prédite par E3 et E4 (−2,7 à −3 ms et −3,5 à −4 ms) était de 6,2 à 7 ms: **les gains
s'additionnent** ici.

FPS observés avec L ms de logique simulée sur le fil principal:
| | L = 14 | L = 20 |
|---|---|---|
| FULL sur le fil principal | 52 à 52,5 FPS (p99 33 ms) | — |
| OPT sur le fil principal | **60 FPS** (p99 16,8 ms) | 45,8 à 46 FPS (p99 33 ms) |
| FULL dans le Worker | 60 FPS | 60 FPS |
| OPT dans le Worker | 60 FPS | 60 FPS |

Lecture: OPT seule (sans Worker) tient 60 FPS jusqu'à environ 14 ms de logique; avec le
Worker, le rendu ne dépend plus de la logique du fil principal jusqu'à 20 ms. OPT dans le
Worker laisse environ 12 ms sur 16,7 pour du contenu supplémentaire (environ 2,6 fois plus de
marge que FULL, qui en laisse environ 5,5).

Limites importantes:
- OPT n'est pas équivalente à FULL visuellement: pas de vraies ombres dynamiques, imposteurs
  plats en pose figée, personnages proches non éclairés, pas de reflets PBR. La comparaison
  est celle d'un budget, pas d'une qualité.
- Même scène synthétique qu'avant (une texture, pas de transparence ni de particules).
- La logique est simulée par une boucle active; le coût réel du `postMessage` de l'état vers
  le Worker n'est pas mesuré.
- Aucun jugement visuel n'a été fait: personne n'a regardé le rendu.

## 4f. Contenu réel: fusion du robot et île de 600 m — 2026-11-27

**Robot (galerie, scène FULL, foule figée).** Fusion des 19 primitives en 3 appels:
appels 1267 -> 291, JS 33,8 -> 12,3 ms, mais attente GPU 37,2 -> 48,8 ms et FPS seulement
29 -> 30. Une seule mesure de chaque. Cause non isolée (hypothèse: les 12 pièces rigides
sont désormais « skinnées », donc plus coûteuses par sommet sur ce GPU).

**Île** (`../rustx-bench/lib/island.ts`, kits Kenney CC0): 600 x 600 m, 7 lieux, 88
modèles, 2633 objets, géométrie fusionnée par cellule de 50 m et par matériau, trois
distances de disparition (280, 180, 100 m), ombres du soleil cuites dans les couleurs du
sol, chargement 2,7 s. Vues fixes, 1280x720, MSAA actif:

| Vue | FPS | JS (ms) | Image (ms) | Appels | Triangles |
|---|---|---|---|---|---|
| 7 lieux au sol | 60 | 1,3 à 2,1 | 8,9 à 12,2 | 39 à 96 | 70k à 203k |
| aérienne | 60 | 3,1 | 15,0 | 254 | 593k |

Sans personnages, sans collisions, sans ombres sur les bâtiments. Déplacement non mesuré.

## 5. Ordre de travail (version après E0b, remplacée par la section 6)

1. **E3, lumière précalculée à la place de l'ombre dynamique et des lumières**: c'est le
   plus gros gain mesuré (environ 3 ms d'ombre + 0,5 ms par lumière, et la scène n'est
   plus rendue deux fois, donc moins de CPU). Garder des ombres factices pour les
   personnages.
2. **E4, LOD et imposteurs, et animation à fréquence réduite** pour les personnages
   éloignés (3,6 ms GPU + 1,5 ms CPU pour 40).
3. **E6, sortir le rendu du fil principal** (`OffscreenCanvas` dans un Worker, voire
   WASM): la soumission CPU de 5 à 7 ms est le coût le plus lourd après le GPU, et la
   logique du jeu devra y tenir aussi. Désormais justifié par les chiffres.
4. E1 (résolution dynamique) comme soupape de sécurité, pas comme gain principal.
5. E2 (vidéo en texture): pas encore mesuré.
6. E5 (cache de shading): **priorité abaissée**. Le coût par pixel n'est pas ce qui domine
   ici. À rouvrir seulement si un cas riche en fragments (normal maps, transparence,
   particules) le montre.

## 6. Risques

- Le HD 4600 peut ne pas exposer WebGPU ou les requêtes de temps GPU: prévoir WebGL2.
- Le webview ajoute une couche de composition dont le coût est inconnu: si E0 le
  désigne, évaluer un rendu natif à côté du webview (wgpu ou D3D11).
- Le WASM multithread exige des en-têtes d'isolation (`SharedArrayBuffer`): à
  vérifier avant de bâtir dessus.
- Plusieurs optimisations rendent le décor statique (pas de destruction ni de cycle
  jour/nuit complet).

## 6. Conclusions après E0 à E6

Classement par gain mesuré (tous sur une scène synthétique, ±1 ms):

| Rang | Piste | Gain mesuré | Verdict |
|---|---|---|---|
| 1 | E4 imposteurs + LOD | environ 3,5 à 4 ms sur 40 personnages (75 % de leur coût) | à garder |
| 2 | E3 lumière précalculée par bases | 2,7 à 3 ms GPU, 1,1 à 1,8 ms CPU | à garder (décor statique) |
| 3 | E6 rendu dans un Worker | tient 60 FPS avec 14 ms de logique (48,5 FPS sinon) | à garder |
| 4 | E1 résolution dynamique | 1 à 3 ms | soupape de sécurité |
| 5 | E2 vidéo en texture | +0,25 ms par flux, pas moins qu'un shader simple | niche |
| 6 | E5 cache de shading | perte dans toutes les configurations | abandonné |
| — | canal binaire (E6) | plus lent que le JSON pour un petit état | non justifié |

Lecture de la thèse (« ne pas recalculer »): confirmée pour l'éclairage (précalcul) et
pour les personnages lointains (imposteurs); **réfutée** pour le cache de shading, dont le
coût ne dépend pas de ce qui est visible. Deux hypothèses de départ sont corrigées par les
mesures: le coût par pixel n'est pas le goulot (E0b), et le pont binaire n'est pas le
remède à un pont lent (E6).

Pas encore vérifié:
- ~~L'additivité~~: vérifiée par E7 (section 4e), la scène complète passe de 11,2 à 4,6 ms.
- La qualité visuelle de tout ce qui précède (lightmaps, imposteurs, raccords).
- Les assets réels: texturés, de vraie taille, avec normal maps, transparence, particules.
- Le réseau et le multijoueur (hors périmètre pour l'instant).

E7 (section 4e) a combiné E3 + E4 + E6 contre la scène COMPLÈTE: de 11,2 ms à 4,6 ms par
image, 60 FPS tenus dans le Worker avec 20 ms de logique sur le fil principal.

Étape suivante proposée: juger la **qualité visuelle** (regarder le rendu OPT à côté de FULL
avec de vrais assets, un vrai atlas de lightmaps, de vrais imposteurs rendus depuis un
modèle), puis seulement décider ce qui entre dans rustx.

## 7. Hors périmètre

Consommation électrique et chaleur, multijoueur P2P (reporté), anti-triche,
contenu artistique final.
