# Battle royale léger sur rustx — document de conception

Date: 2026-11-27. Titre de travail: **Dernier Souffle** *(proposition)*.
Statut: **à valider**. Ce qui est marqué *(proposition)* est un choix de ma part, que tu
peux refuser. Le reste vient de nos échanges.

## 1. Intention

Un battle royale à la première personne, jouable sur un PC faible, qui fait évoluer
rustx vers le jeu: des jeux fluides et légers qui profitent de la sécurité de Rust.

La signature du jeu est sa fin: le dernier survivant ne triomphe pas. Seul au milieu du
gaz, il s'agenouille, contemple l'horizon, attend sa fin et s'évanouit. Il se retrouve au
menu avec ses récompenses.

La référence pour tout ce qui n'est pas décrit ici est Warzone, avec un contenu
entièrement original.

## 2. La partie

```
Lancement -> LOBBY -> AVION (cinématique) -> saut + PARACHUTE -> LOOT -> COMBAT + GAZ
          -> dernier survivant -> FINALE (agenouillement, évanouissement) -> LOBBY + récompenses
Mort     -> écran de résultat -> LOBBY + récompenses            (proposition)
```

| Étape | Contenu |
|---|---|
| Lobby | menu original: jouer, personnage, équipement, réglages |
| Avion | trajectoire au-dessus de l'île, le joueur choisit quand sauter |
| Parachute | chute libre, ouverture, atterrissage dirigé |
| Butin | caisses et objets au sol: armes, munitions, plaques de bouclier, atouts, équipement |
| Combat | corps complet et animé (courir, sauter, s'accroupir, viser, tirer, recharger, mourir) |
| Zone | gaz mortel qui rétrécit par phases, annoncé à l'avance |
| Finale | cinématique en temps réel dans le gaz, puis évanouissement |

Caméra: première personne en jeu; vue extérieure pour l'avion, le parachute et la finale.
Commandes *(proposition)*: clavier AZERTY par défaut et souris, touches modifiables; manette
plus tard. Récompenses *(proposition)*: expérience, niveaux et apparences à débloquer, sans
aucun effet sur le combat. Si les derniers combattants meurent au même instant, le dernier
touché gagne *(proposition)*.

Valeurs de départ *(propositions, à régler en jouant)*: vie 100; jusqu'à 3 plaques de 50;
2 armes et 2 types d'équipement; 4 catégories d'armes (fusil d'assaut, pistolet-mitrailleur,
fusil de précision, pistolet); partie de 10 à 15 minutes; 5 phases de gaz.

## 3. Première version: buts et non-buts

**Buts**
- La boucle complète, hors ligne: 1 joueur contre **15 bots répartis** sur l'île.
- Qualité visuelle et sonore jugée par toi à chaque étape.
- 60 FPS visés, 30 FPS stables au minimum, sur la machine de référence en 1280x720.
- Une conception qui acceptera le multijoueur sans réécrire les règles.

**Plus tard**
- Multijoueur, serveur et anti-triche.
- Les mécaniques de Warzone non citées (seconde chance par duel, stations d'achat et
  argent, contrats, véhicules, largages d'équipement), reprises avec des noms et des
  contenus originaux, après la boucle de base *(ordre proposé)*.

**À ne jamais faire**
- Reprendre un contenu d'Activision: nom, carte, modèles, sons, interface, personnages.
- Un jeu qui tourne mais qui est laid ou ennuyeux: la qualité est une condition de réussite.
- Une page qui décide d'une règle du jeu.

**Décision du 2026-11-28 (remplace le but « 60 FPS visés, 30 minimum » ci-dessus):** après
essai de l'étape 1, le rendu vise **le plus beau possible, au plus près de Warzone**, même si
la machine de référence ne suit pas, en appliquant les optimisations mesurées pour la faire
suivre au mieux. L'aspect polygonal (kits Kenney) est abandonné.

## 4. Contraintes mesurées

Machine de référence: i3-4000M (2 cœurs), Intel HD 4600, 7,4 Go de RAM, Windows 10,
WebView2. Environ 10 Go libres sur C:. Détails dans `RESEARCH.md`.

- L'île actuelle (600x600 m, sans personnages) coûte 9 à 12 ms par image au sol, sur 16,7.
- Les appels de rendu coûtent cher au CPU; le coût des personnages animés est réel.
- Imposteurs, niveaux de détail, lumière précalculée et fusion de géométrie sont rentables.
- Le cache de shading et le canal binaire pour petits états ne le sont pas.

Budget visé par image au sol *(proposition)*: décor 10 ms, personnages 3 ms, arme et effets
2 ms, interface 0,5 ms, marge 1,2 ms.

## 5. Approches pour les règles du jeu

| | Avantage | Inconvénient |
|---|---|---|
| A. tout en JavaScript dans la page | rapide à voir fonctionner | à réécrire pour le multijoueur, rien n'est protégé |
| **B. cœur en Rust natif (choisi)** | le même code deviendra le serveur | passe par le pont; la carte doit être lisible par Rust |
| C. cœur Rust en WASM dans un Worker | pas de pont | chaîne absente de rustx, plus long avant de jouer |

Choix: **B**, validé le 2026-11-27.

## 6. Architecture

```
game-core  (Rust pur: aucune dépendance à rustx, aucune E/S)
  monde, collisions, joueurs, bots, armes, butin, zone, phases de partie
  entrée: commandes      sortie: instantané + événements      pas fixe: 30 Hz
        ^                                   |
        |  commandes validées               v  ce que ce joueur a le droit de savoir
game-app   (application rustx: fil de simulation, profil sauvegardé)
        ^                                   |
        |  pont JSON                        v
page       (Three.js: rendu, animations, son, menus, caméra, saisie)
```

- **Le cœur est la seule autorité.** La page envoie des intentions (se déplacer, regarder,
  tirer, ramasser) et dessine ce qu'elle reçoit.
- **Déterministe**: graine aléatoire unique, pas de temps fixe. Une partie se rejoue à
  partir de la graine et des commandes, ce qui sert aux tests et au futur réseau.
- **La visée reste locale** pour rester réactive: la page applique la souris tout de suite et
  envoie la direction au cœur. La position est interpolée entre deux instantanés. Pas de
  prédiction du déplacement en première version.
- **La carte devient une donnée unique** *(proposition)*: un générateur Rust produit le
  relief, les objets, leurs boîtes de collision et les points de butin. Le cœur s'en sert,
  la page la dessine. Il remplace la génération faite aujourd'hui dans `island.ts`.
- **Collisions et tirs** dans le cœur: relief, boîtes orientées et capsules pour les corps.
  Écrire ou intégrer une bibliothèque (parry) se décide au plan.
- **Bots** dans le cœur: chercher du butin, rejoindre la zone, combattre, se mettre à
  couvert. Ils ne voient que ce qu'un joueur verrait (ligne de vue, bruit) et ont un temps
  de réaction réglable. Navigation sur une grille de 2 m.
- **Réutilisation par rustx** *(proposition)*: la boucle à pas fixe et l'échange
  commandes/instantanés sont écrits dans le jeu, puis déplacés dans rustx une fois prouvés.
- **Le Worker de rendu** (E6) n'entre pas dans la première étape. La logique étant en Rust,
  le fil de la page est surtout occupé par le rendu. À rouvrir si les mesures le demandent.

À vérifier dès la première étape: qu'un fil Rust peut pousser 30 instantanés par seconde
vers la page de rustx sans coût notable. La mesure connue est un aller-retour de 1,3 à
1,9 ms jusqu'à 10 Ko, pas un flux continu.

## 7. Sécurité, dès le premier code

1. La page est considérée comme non fiable.
2. Toute commande est vérifiée par le cœur: nombres finis, bornes, vitesse, cadence, portée,
   munitions, ordre et fréquence des messages.
3. L'instantané ne contient pas les ennemis que le joueur ne peut ni voir ni entendre, ni le
   contenu des caisses non ouvertes.
4. Aucun contenu distant au lancement du jeu: pas de script, d'image ou de police en ligne.
   Les assets sont livrés avec le jeu, et l'accès aux fichiers est limité à leur dossier.
5. Le profil sauvegardé (récompenses) est validé à la lecture.
6. Pas de `unsafe` dans le cœur. Dépendances peu nombreuses et vérifiées (`cargo deny`).
7. Des commandes aléatoires ou absurdes sont envoyées au cœur dans les tests: il ne doit ni
   planter ni accorder quoi que ce soit.

Hors ligne, rien n'empêche un joueur de modifier son propre jeu. Ces règles préparent un
serveur qui ne lui fera pas confiance.

## 8. Qualité

La qualité se juge tôt, sur un seul quartier fini, avant de produire toute l'île.

| Domaine | Attendu dans le quartier témoin |
|---|---|
| Sols | textures avec relief (albédo, normales, rugosité), transitions entre matières |
| Bâtiments | **on peut y entrer** (le butin et le combat à la Warzone l'exigent); les kits actuels sont des volumes pleins et ne suffisent pas |
| Lumière | ombres précalculées sur sols et murs, ambiance propre au jeu |
| Personnages | corps humain complet avec animations; imposteurs ou niveaux de détail au loin |
| Effets | tir, impacts, gaz, parachute, ramassage |
| Son | pas selon le sol, tirs proches et lointains, rechargement, gaz, ambiance, son spatialisé |
| Interface | menus et affichage en jeu originaux, en français *(proposition)* |

Chaque asset a sa licence notée dans le dépôt. Les licences se vérifient avant usage.

**Décidé le 2026-11-27**: style **semi-réaliste sombre** (brouillard, palette désaturée,
textures photographiées), assets **gratuits**.

### Sources d'assets *(sélection proposée, recherche du 2026-11-27)*

| Besoin | Choix | Licence | Vérification |
|---|---|---|---|
| Sols, murs, matières | [Poly Haven](https://polyhaven.com/license), [ambientCG](https://docs.ambientcg.com/license/) | CC0 | ambientCG lu; Poly Haven d'après les extraits de sa page |
| Ciel, lumière (HDRI) | Poly Haven | CC0 | idem |
| Végétation, rochers, objets | Poly Haven, complété par Megascans sur [Fab](https://www.fab.com/eula) | CC0 / Fab Standard | Fab: résumé lu (autres moteurs permis, redistribution isolée interdite), pas le texte complet; gratuité annoncée par la presse en novembre 2026, durée à vérifier |
| Bâtiments avec intérieurs | **kit modulaire fabriqué par nous** (murs, portes, fenêtres, escaliers), textures CC0 | la nôtre | aucun kit gratuit, réaliste et habitable trouvé |
| Soldats, apparences | [Mixamo](https://helpx.adobe.com/creative-cloud/faq/mixamo-faq.html); secours: [MakeHuman](https://static.makehumancommunity.org/makehuman/faq/are_makehuman_files_free.html) | Adobe / CC0 | Mixamo: FAQ officielle lue (datée du 14/09/2021): personnages et animations libres de redevances, jeux vidéo commerciaux compris; la redistribution des fichiers bruts relève des conditions d'Adobe, non lues. MakeHuman: CC0 confirmé pour les éléments de base, sans tenue militaire trouvée |
| Animations | Mixamo; secours: [Quaternius UAL](https://quaternius.com/packs/universalanimationlibrary.html) | Adobe / CC0 | listes d'animations (rechargement, parachute) non vérifiées |
| Armes | Sketchfab: [fusil 1](https://sketchfab.com/3d-models/m4a1-assault-rifle-game-ready-c2a3c7b3ed4844b895a504f1bbe4f931) (28k tri.), [fusil 2](https://sketchfab.com/3d-models/ak-105-realistic-3d-model-98910681204a4ec69b815e09ae22ec5f) (21k tri.) | CC BY 4.0, crédit obligatoire | licences lues; pistolet et précision à trouver |
| Sons | [Sonniss GameAudioGDC](https://sonniss.com/gdc-bundle-license/) | libre de droits, sans crédit, pas de redistribution des fichiers seuls, pas d'entraînement d'IA | lue (lots 2015 à 2024) |

Règles:
- Chaque asset est inscrit dans un registre: source, auteur, licence, date.
- Les fichiers de Fab, Mixamo et Sonniss ne vont **jamais** dans un dépôt public, et seront
  empaquetés avant toute distribution. La conformité de cet empaquetage est à vérifier.
- Texte de l'accord Fab (lu le 2026-11-27): le jeu distribué doit **empêcher les joueurs
  d'extraire** le contenu ou de l'utiliser hors du jeu. Des fichiers glTF posés sur le
  disque ne le font pas. Tant que cette protection n'est pas conçue, aucun asset Fab.
- Armes et marques renommées, aucun nom ni logo réel.
- Budgets de départ pour le HD 4600 *(à mesurer)*: textures 1K; soldat proche 10k triangles,
  lointain 1k ou imposteur; arme en main 25k, arme au loin 2k.
- Les comptes (Adobe, Epic, Sketchfab) et leurs téléchargements sont faits par toi.

### Animations (décidé le 2026-11-27: système sur mouvements capturés)

Les mouvements de base viennent de la capture de mouvement (Quaternius CC0 si son
transfert sur le squelette Mixamo est prouvé, sinon clips Mixamo téléchargés par toi).
Un système les combine:
- locomotion dans 8 directions mélangée selon la vitesse, transitions fondues, rotation sur
  place;
- haut du corps indépendant des jambes (recharger ou tirer en courant);
- visée qui suit le regard, pieds posés sur le relief, mains calées sur l'arme;
- états avion, chute, parachute, atterrissage, mort, finale agenouillée;
- les mouvements introuvables sont créés à la main.

L'état d'animation découle de ce que le cœur envoie (vitesse, posture, arme, action): la
page ne décide d'aucune règle. Les ressources se préparent dès maintenant; le système
s'écrit après la tâche 5 de la fondation.

Personnage principal: Swat (19k triangles, à alléger vers 10k). Warzombie: usage à décider.
Armes reçues utilisables (CC BY): M4 Carbine, Sniper, CZ Scorpion. Le `9_mm` reçu est sous
licence Sketchfab Standard: écarté.

### Mécaniques sur un modèle commun, indépendant des apparences (demandé le 2026-11-27)

Demande: après le rendu (tâche 5 de la fondation), se concentrer sur la mécanique
abstraite: manipuler l'arme, recharger, viser, se pencher aux coins, changer d'arme,
glisser, stimulants, puis le reste des mécaniques empruntées à Warzone. On construit **un
modèle sur lequel n'importe quelle apparence se monte et fonctionne correctement**.

Contrat à détailler avant le prochain lot d'animation *(proposition)*:
- **Un seul squelette de référence.** À l'import, les os de chaque apparence lui sont
  associés et l'association est vérifiée (les noms diffèrent: `Swat`, `mixamorig9:`, autres).
- Chaque mouvement est transféré **une fois** sur ce squelette, jamais par apparence.
- **Points d'attache** définis sur ce squelette (main de l'arme, visée, tête) et sur chaque
  arme (poignée, main d'appui, chargeur, bouche, ligne de visée).
- Collisions et zones touchées viennent de **tailles fixes dans le cœur**, jamais du modèle:
  une apparence ne donne aucun avantage.
- Durées et états de rechargement, changement d'arme, visée, inclinaison, glissade et
  stimulants appartiennent au cœur; la page ne fait que les animer. L'inspection de l'arme,
  purement visuelle, reste dans la page.

**Décidé le 2026-11-28 — vue à la première personne:** des **bras séparés** avec leurs propres
mouvements, et un corps complet vu par les autres. Les bras sont tirés de la même apparence
(manches et gants), et une même chronologie d'action du cœur anime les deux.

## 9. Étapes jouables *(ordre proposé)*

| # | Étape | Terminée quand |
|---|---|---|
| 1 | Fondation | on marche sur l'île à la première personne, collisions calculées par Rust |
| 2 | Quartier témoin | un quartier à la qualité finale, avec intérieurs, une arme et ses sons; **tu juges**, et le coût est mesuré |
| 3 | Combat | 15 bots, tir, dégâts, mort, victoire et défaite |
| 4 | Boucle battle royale | caisses, inventaire, plaques, atouts, gaz et zone |
| 5 | Déploiement | avion, saut, parachute |
| 6 | Enveloppe | lobby, finale, récompenses, profil |
| 7 | Qualité d'ensemble | toute l'île au niveau du quartier témoin, effets et son complets |

Après la première version: mécaniques restantes de Warzone, puis multijoueur et anti-triche.

## 10. Vérification

- Tests du cœur sans fenêtre: règles, collisions, rejeu identique d'une même partie.
- Des parties complètes entre bots, jouées en accéléré, finissent toujours avec un seul
  survivant.
- À chaque étape, la mesure automatique des FPS sur des vues et des trajets fixes.
- Toi: le jugement de la qualité et des sensations.

## 11. Risques

| Risque | Réponse |
|---|---|
| La qualité voulue dépasse le HD 4600 | le quartier témoin le mesure tôt; réduire avant de produire toute l'île |
| Pas de personnage complet libre et assez léger | chercher et vérifier avant l'étape 2 |
| Des bots crédibles coûtent trop au CPU | décisions étalées sur plusieurs pas, 15 bots seulement |
| Le flux d'état par le pont coûte trop | vérifié à l'étape 1 |
| Le disque se remplit | dossier de build commun, nettoyage |
| Projet très grand pour une personne | chaque étape est jouable et peut être la dernière |

## 12. Laissé au constructeur

Choix des bibliothèques (collisions, audio), format de la carte et des instantanés,
découpage du code, réglage des valeurs de départ, détail des écrans.

## 13. Emplacement

Nouveau projet séparé, à côté de `rustx` et de `rustx-bench` *(proposition)*.
`rustx-bench` reste un banc d'essai. Son `island.ts` sert de point de départ au rendu.
