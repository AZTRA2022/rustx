# rustx : du rendu web au rendu natif, en gardant les bibliothèques JavaScript

Statut : évaluation et plan de migration. Rien n'est migré. Aucun fichier de
production n'a été modifié (règles de `AUDIT.md` §11).

Conventions de ce document :
- **[M]** mesuré sur la machine de référence (méthode au §7) ;
- **[V]** vérifié dans une source primaire (dépôt, crates.io, documentation), lien
  au §17 ou dans `rendering-engine-research-notes.md` ;
- **[H]** hypothèse, à confirmer par l'expérience E0 (§13) ;
- **[R]** recommandation.

Notes de recherche détaillées (une section par technologie, avec les liens) :
`docs/architecture/rendering-engine-research-notes.md`.

---

## 1. Résumé

Le défi n'est pas de dessiner des pixels sans navigateur : Taffy, Parley, Vello
et AccessKit le font déjà, et GPUI le prouve en production. Le défi est de le
faire **sans perdre les bibliothèques npm** : React, et surtout les
bibliothèques d'interface (Radix, shadcn, cmdk, vaul, sonner, motion…), qui
supposent un DOM et du CSS.

Constat central : la compatibilité d'une bibliothèque React ne vient pas du
réconciliateur, elle vient de la **surface DOM** qu'elle touche (`ref.current.focus()`,
`getBoundingClientRect`, `contains`, `addEventListener` sur `document`,
`getComputedStyle`, observateurs). GPUIX le montre [V] : vrai réconciliateur
React, hooks préservés, mais aucune bibliothèque DOM ne fonctionne, faute de DOM
et de CSS.

Recommandation **[R]** : un moteur natif `rustx-native` construit sur
**Blitz** (`blitz-dom` : Stylo pour le CSS, Taffy pour la mise en page, Parley
pour le texte), dessiné par **AnyRender** (Vello sur GPU, `vello_cpu` en repli),
dans lequel :

1. les composants `.rsx` écrivent directement dans l'arbre natif, par les
   **13 commandes qui existent déjà** entre l'hôte et la page ;
2. les bibliothèques JavaScript tournent dans un **moteur JS embarqué**, et le vrai
   `react-dom` tourne sur une **liaison DOM** adossée au même `blitz-dom` ;
3. le moteur webview actuel reste disponible, **fenêtre par fenêtre**, pour ce
   que le moteur natif ne sait pas encore faire.

GPUI n'est pas retenu comme moteur principal : il n'a ni DOM ni CSS, et c'est un
framework complet, pas un moteur de rendu qu'on place sous un autre (§4.A).
La recommandation dépend de l'expérience E0 (§13) ; si E0 échoue, l'alternative
est au §12.

---

## 2. Architecture actuelle de rustx

Lue dans le code (`crates/`, version 0.5.2) :

| Domaine | Où | Ce qu'il fait |
|---|---|---|
| Compilateur `.rsx` | `rustx-compiler` (9 733 lignes) | Trouve le JSX nu dans du Rust, émet du Rust qui construit un `rustx_dom::Element`, garde la carte des positions (`emit.rs`, `rewrite.rs`, `promote.rs`). Une balise non déclarée devient un composant npm (`emit.rs:108`, `foreign_node`). |
| Arbre et état | `rustx-dom` (3 828) | `Element` (balise, texte, liste, rien), `diff.rs` (pur, sans DOM), `state.rs` (cellules par emplacement source + instance, non `Send`), routes, store. |
| Hôte webview | `rustx-webview` (8 071) | `wry 0.57` + `tao 0.37`. Le code Rust tourne dans le processus de l'application ; la page est un **interpréteur** (`assets/interpreter.js`, 381 lignes). |
| Protocole hôte → page | `dom.rs`, `protocol.rs` | Une liste de commandes par image : `el tx by st sa ra sp ap ib rm fm fu on` (13 commandes), envoyée en un message JSON. |
| Protocole page → hôte | `protocol.rs` | `ready`, `event` (adressé à l'id du nœud), `call`, `callback`, `error`. |
| Composants npm | `foreign.rs`, `bundle.rs` | `fm`/`fu` montent et démontent un composant React dans un conteneur ; esbuild génère `rustx-bundle.js`. Les fonctions passent en `{"__rustx_cb": id}` ; **aucune valeur de retour** (un appel = un message). |
| Boucle d'images | `frame.rs`, `host.rs` | État sur le fil UI seul ; les fils de travail postent des tâches (`Poster`). La boucle attend un événement ou au plus `FLOOR = 100 ms` (`host.rs:57`). |
| Mise en page, style, GPU | (le moteur web) | Entièrement délégués à WebKitGTK / WebView2 : CSS, Tailwind, polices, composition GPU. |
| Fenêtres | `window.rs`, `tao` | Création, taille, déplacement, décorations. |
| Système | `rustx-os` (21 489) | Presse-papiers, dialogues, plateau, raccourcis, terminal, notifications, mises à jour… par système (`linux/`, `windows/`, `macos/`). |
| Outils | `rustx-cli`, `rustx-lsp`, `rustx-macros` | `rustx new/dev/build/run/package`, LSP, `#[rustx::main]`. |

### 2.1 Graphe de dépendances

```
 .rsx ──► rustx-compiler ──► Rust ──► rustx_dom::Element ──► diff ──► commandes (13)
                    │                                                   │
                    └─► bundle.rs ─► esbuild ─► rustx-bundle.js         ▼
                                                     │          rustx-webview (wry/tao)
 rustx-os (système) ◄── appels natifs ◄──────────────┤          │  JSON par image
                                                     ▼          ▼
                                              WebKitGTK / WebView2 : DOM, CSS, JS, GPU
```

### 2.2 Ce que la migration touche

| Catégorie | Composants |
|---|---|
| Reste tel quel | `rustx-compiler` (le `.rsx` et ses erreurs), `rustx-dom` (Element, diff, état, routes, store), `rustx-os`, `rustx-lsp`, `rustx-macros`, l'API publique `rustx::{App, Config, window, os}`, le modèle de fils (`frame.rs`, `Poster`), `bundle.rs` (esbuild). |
| Adaptateur | `dom.rs` : produire des commandes **typées** (`enum Op`) et ne les sérialiser en JSON que dans le moteur webview. `foreign.rs` : `fm`/`fu` deviennent des appels directs dans le moteur natif. |
| Abstraction | Un contrat de moteur extrait de `rustx-webview/host.rs` : appliquer des `Op`, livrer des événements, gérer la fenêtre, injecter des scripts. |
| Remplacé (dans le moteur natif seulement) | `interpreter.js`, wry, le CSS du navigateur, la composition GPU de WebKit. |
| Difficile à garder | Les bibliothèques qui dessinent en `<canvas>` ou WebGL (`cobe`, `canvas-confetti`, Three.js), les API web larges (`fetch` en streaming, `IndexedDB`, workers), le contenu web distant. Ces cas restent sur le moteur webview (§9). |

---

## 3. Goulots mesurés aujourd'hui

Machine de référence **[M]** : HP ProBook 450 G1, Intel Core i3-4000M (2 cœurs /
4 fils), HD Graphics 4600 (Mesa 25.2.8, OpenGL 4.6, Vulkan 1.2 par le pilote
`hasvk`), 7,4 Go de RAM, X11.

| Fenêtre | Processus | PSS à 3 s | PSS à 15 s | CPU au repos (1 cœur) | Ouverture | Binaire |
|---|---|---|---|---|---|---|
| `apps/counter` (rustx, release) | 3 | 213-214 Mo | 212-214 Mo | 0,1-0,4 % | 498-561 ms | 4,7 Mo |
| Aztra `--calculator` (release) | 3 | 344 Mo | 333-366 Mo | 5,7-7,2 % | 989-1 747 ms | 22,1 Mo |

3 essais chacun. Répartition du CPU de la calculatrice sur 10 s **[M]** :
processus de l'application 25 ticks, `WebKitWebProcess` 35, `WebKitNetworkProcess` 0.

Lecture :
- **Plancher d'une fenêtre webview : environ 213 Mo** (application,
  `WebKitWebProcess`, `WebKitNetworkProcess`). Aztra ouvre une webview par
  surface : panneau, dock, lanceur, réglages rapides, notifications. Le plancher se
  paie à chaque surface.
- Aztra charge dans chaque fenêtre un bundle de **4,8 Mo** (`assets/rustx-bundle.js` :
  React, Radix, shiki…), parce que ses pages utilisent 179 balises distinctes,
  dont des composants shadcn (`Button`, `Card`, `Tabs`, `Menubar`…).
- Le CPU au repos de la calculatrice ne vient pas de rustx (`counter` est à 0,1 %).
  Il vient du contenu : 11 animations CSS `infinite` dans `assets/*.css` **[M, par
  lecture du CSS]**, et l'exécution de React. Le réveil de `FLOOR` (10 fois par
  seconde) ne coûte presque rien.
- Les 15-20 images par seconde observées sous Aztra ne sont **pas** encore
  attribuées : le compositeur d'Aztra n'a pas été mesuré séparément. Un moteur
  natif ne corrigera pas un compositeur lent **[H]**.

---

## 4. Technologies étudiées

Détail, sources et dates : `rendering-engine-research-notes.md`. Synthèse :

### A. GPUI (Zed) — `gpui` 0.3.0, Apache-2.0 [V]
Rendu wgpu (Vulkan/GL) sous Linux, Direct3D 11 sous Windows, Metal sous macOS ;
Taffy ; cosmic-text ; AccessKit. Production dans Zed, mais avant 1.0. Modèle Rust
seul, « sans DOM virtuel ni hooks ». C'est un **framework** (App, entités,
exécuteurs, actions), pas une couche « dessine cet arbre » : on ne le glisse pas
sous rustx sans adopter son modèle. Pas de CSS : les styles sont des méthodes
Rust de style Tailwind. Sur Haswell sous Linux il dépend de `hasvk` ou du repli GL ;
pas de rendu logiciel de première classe. Chiffres publiés **[non vérifiés]** :
88 Mo au repos sur une petite application, 24 % d'un cœur en défilement.

### B. GPUIX — `@gpuix/*` 0.11.0, Apache-2.0 [V]
Seul pont React → GPUI réel et maintenu. Vrai `react-reconciler` dans
Bun/Node/Hermes, un lot atomique `applyBatch` par commit vers un arbre retenu en
Rust, hooks et cycle de vie préservés. **Éléments hôtes fixes** (`div`, `text`,
`input`, `img`, `svg`…), style en objet JS, **pas de DOM, pas de CSS, pas de
className**. Dépend d'une branche figée de GPUI. Leçon pour rustx : le principe
du lot de mutations est le bon ; la compatibilité npm ne suit pas sans DOM.

### C. Autres moteurs React natifs [V]
react-native-gpui (deux projets, alpha), gpui-react, solid-gpui, gpuix-svelte,
Lynx (Linux non garanti). Tous à un mainteneur ou en alpha, tous sans DOM.

### D. Blitz — 0.3.0-beta.7, Apache-2.0/MIT [V]
Stylo (le moteur CSS de Servo/Firefox), Taffy (block, flex, grid), Parley (texte),
html5ever, `blitz-paint` vers **AnyRender** (vello, `vello_gpu` sans compute
shaders, `vello_cpu`, Skia, tiny-skia), AccessKit. **Modulaire** : `blitz-dom`
(style, layout, événements, sans rendu) s'utilise comme bibliothèque, et un hôte
peut posséder l'arbre ; Dioxus Native le pilote déjà par un flux de mutations.
Manques [V] : IME, `position: sticky`, `overflow: auto`, sélection de texte (prévue
en 0.3), contrôles de formulaire partiels. JS : expérience Boa non publiée
(`blitz-vibey-script`) qui fait tourner Preact sur `blitz-dom`. Mémoire : ticket
#286 ouvert (50 à 400 Mo selon les machines ; environ 20 Mo en `vello_cpu`).

### E. Taffy + Vello + Parley « fait maison » [V]
Les briques sont mûres (Taffy 0.16, Vello 0.12, Parley 0.14, AccessKit 0.25). Il
resterait à écrire la résolution de style CSS, l'édition de texte, l'IME, le
défilement, le test de clic, les animations, les superpositions.

### F. Autres [V]
Slint (GPL ou licence libre de droits : à vérifier pour Aztra), Iced, Floem,
Xilem/Masonry, Makepad, Freya, egui : bons moteurs natifs, aucun ne garde DOM/CSS
ni npm. Wry/Tauri : moteur actuel.

### G. Servo intégrable — `servo` 0.8.0, MPL-2.0 [V/H]
Vrai moteur web (SpiderMonkey, DOM, CSS) intégrable, sans Chromium. Garde npm à
100 % en principe, mais reste un moteur web : coût mémoire inconnu **[H]**,
écarts de compatibilité, API mensuellement cassante (version LTS semestrielle).

---

## 5. Stratégies comparées

| # | Stratégie | npm UI (Radix…) | npm logique (zod…) | CSS/Tailwind | Pixels natifs |
|---|---|---|---|---|---|
| S1 | Garder la webview, l'optimiser | oui | oui | oui | non |
| S1b | Remplacer wry par Servo | oui [H] | oui | oui [H] | moteur web natif Rust |
| S2 | Réconciliateur React + GPUI (type GPUIX) | non | oui | non | oui |
| S3 | `.rsx` seul vers un moteur natif, sans npm UI | non | non | à réécrire | oui |
| S4 | Rendu natif compatible HTML/CSS (Blitz) + moteur JS + liaison DOM | partiel, croissant [H] | oui | oui (Stylo) | oui |
| S5 | Moteur natif propre à rustx (Taffy/Parley/Vello, sous-ensemble CSS) | non, sauf liaison DOM complète | oui | sous-ensemble | oui |
| **H** | **S4 + S1 par fenêtre (recommandé)** | **oui (repli webview)** | **oui** | **oui** | **oui pour les fenêtres natives** |

---

## 6. Matrice pondérée

Notes de 1 à 5, pondérations de `AUDIT.md` §5. Ce sont des **jugements [R]**,
pas des mesures ; les notes « performance » de S2 à S5 attendent E0.

| Stratégie | Compat. 30 % | Perf. 30 % | Complexité 20 % (5 = simple) | Écosystème 10 % | Indépendance 10 % | Total |
|---|---|---|---|---|---|---|
| S1 webview optimisée | 5 | 2 | 5 | 5 | 3 | **3,9** |
| S1b Servo | 4 | 2 | 4 | 3 | 3 | 3,2 |
| S2 GPUI + React | 2 | 4 | 2 | 2 | 2 | 2,6 |
| S3 `.rsx` natif seul | 2 | 5 | 3 | 3 | 5 | 3,5 |
| S4 Blitz + JS + DOM | 4 | 4 | 2 | 3 | 4 | 3,5 |
| S5 moteur propre | 3 | 5 | 1 | 3 | 5 | 3,4 |
| **H = S4 + S1 par fenêtre** | **5** | **4** | **2** | **3** | **4** | **3,8** |

S1 obtient le meilleur total, mais il ne remplit pas l'objectif fixé : des pixels
dessinés sans navigateur, et la suppression du plancher de 213 Mo par fenêtre.
H est la meilleure option qui le remplit, et elle garde S1 comme repli. Si E0
montre que le moteur natif n'apporte pas de gain mesurable, S1 redevient le bon
choix (§12).

---

## 7. Mesures : méthode et limites

Script : `research/bench/measure.sh <nom> <regex du titre> <commande…>`.
- Ouverture : de `exec` à l'apparition d'une fenêtre au titre attendu (`wmctrl -l`,
  sondage toutes les 50 ms).
- Mémoire : somme des `Pss` (`/proc/<pid>/smaps_rollup`) de l'arbre de processus,
  à 3 s et à 15 s.
- CPU au repos : ticks `utime + stime` de l'arbre sur 10 s, sans interaction,
  ramenés à un cœur.
- 3 essais, session X11 Xfce, aucune autre application lourde.

Non mesuré : CPU en interaction, GPU, fluidité (temps d'image), cas 2 à 6 de
`AUDIT.md` §6 (tableau de bord, longue liste, formulaire, composants imbriqués,
animation). Aucun prototype natif n'a encore été compilé : **aucun chiffre natif
de ce document n'est mesuré**. E0 (§13) produit ces chiffres, sur les six cas,
avec ce même script.

Temps de compilation **[M]** : `apps/counter` en release, 3 min 37 s (dépendances
partiellement en cache).

---

## 8. Matériel cible

| Point | Constat |
|---|---|
| Haswell / HD 4600 sous Linux | Vulkan par `hasvk` (présent ici : `libvulkan_intel_hasvk.so`), marqué incomplet par Mesa [V]. Repli GL possible avec wgpu [V]. |
| Haswell sous Windows | Pas de Vulkan officiel ; Direct3D 11 [V]. wgpu a un repli DX12/GL, à tester **[H]**. |
| Repli logiciel | `vello_cpu` + `softbuffer` dans AnyRender [V] ; c'est le filet de sécurité de H. GPUI n'en a pas de première classe. |
| 4 Go de RAM | Le natif ne gagne pas d'office : Blitz sur GPU a été vu de 100 à 400 Mo (#286). Le gain attendu vient surtout de **plusieurs surfaces dans un seul processus** et d'un seul moteur JS partagé **[H]**. |
| Wayland / X11, HiDPI, multi-écran | winit les gère [V] ; IME sous Wayland (`text-input-v3`) à écrire dans Blitz. |

Ordre de repli du moteur natif **[R]** : `vello_gpu` sur Vulkan, puis `vello_gpu`
sur GL, puis `vello_cpu`. Choix automatique au démarrage, et forçable par
variable d'environnement.

---

## 9. Architecture recommandée

```
 .rsx ─► rustx-compiler ─► rustx_dom::Element ─► diff ─► Op typées (13)
                                                         │
                     ┌───────────────────────────────────┼──────────────────────────┐
                     ▼                                   ▼                          │
          moteur webview (actuel)                 moteur natif (nouveau)            │
          JSON ► interpreter.js ► WebKit          blitz-dom (Stylo, Taffy, Parley)  │
                                                  │      ▲                          │
                                                  │      │ liaison DOM (document,   │
                                                  │      │ Element, events, style,  │
                                                  │      │ layout synchrone)        │
                                                  │   moteur JS embarqué            │
                                                  │   (react, react-dom, npm)       │
                                                  ▼                                 │
                                       blitz-paint ► AnyRender                      │
                                       (vello_gpu | vello_cpu) ► winit ► écran ◄────┘
```

### 9.1 La représentation intermédiaire existe déjà

Les 13 commandes forment une représentation **retenue** : créer un élément ou un
texte, poser ou retirer un attribut ou une propriété, insérer, retirer, monter ou
démonter un composant étranger, écouter un événement. Ce qu'il faut faire **[R]** :
- les typer dans un `enum Op` (crate `rustx-ir`, ou un module de `rustx-dom`) ;
- ne les sérialiser en JSON que dans le moteur webview ;
- ne pas ajouter de second langage d'interface. Les styles restent du CSS, pour
  que Tailwind, `className` et les styles en ligne marchent dans les deux moteurs.

Mode retenu, et non immédiat **[R]** : un arbre retenu, redessiné seulement sur ses
zones modifiées, est ce qui tient le CPU au repos près de zéro sur un i3. Un mode
immédiat comme egui redessine tout à chaque image.

### 9.2 Les bibliothèques JS, en trois classes

| Classe | Exemples (package.json d'Aztra) | Besoin | Solution native |
|---|---|---|---|
| Logique pure | `zod`, `date-fns`, `clsx`, `tailwind-merge`, `class-variance-authority`, `shiki` | un moteur JS, aucune API DOM | moteur JS embarqué + modules hôtes (`console`, minuteries, `TextEncoder`, `URL`, `fetch`) |
| Interface React | `radix-ui`, `@base-ui/react`, `cmdk`, `vaul`, `sonner`, `react-day-picker`, `embla-carousel-react`, `react-resizable-panels`, `motion`, `react-hook-form` | `react-dom` + API DOM + CSS calculé + mise en page lisible | le **vrai `react-dom`** sur une liaison DOM adossée à `blitz-dom` |
| Canvas / WebGL | `cobe`, `canvas-confetti` | un contexte de dessin | Canvas 2D sur AnyRender plus tard ; d'ici là, repli webview pour la fenêtre |

Pourquoi le vrai `react-dom` et non un réconciliateur propre : Radix et les
autres tiennent des références vers des nœuds DOM et les interrogent. Un
réconciliateur propre (comme GPUIX) garde les hooks mais casse ces bibliothèques.
`react-dom` sur un DOM émulé les garde, tant que la liaison couvre l'API qu'elles
appellent.

Avantage décisif du natif, qui rend cela réaliste : le moteur JS, l'arbre et la
mise en page sont **dans le même processus et sur le même fil**. Un
`getBoundingClientRect` lit Taffy directement. Un rappel React rend une valeur à
Rust, ce que `foreign.rs` ne peut pas faire aujourd'hui.

### 9.3 Choix du moteur JS **[H, tranché par E1]**

| Moteur | Pour | Contre |
|---|---|---|
| QuickJS-NG (`rquickjs`) | petit, peu de RAM, démarrage rapide | pas de JIT : React plus lent |
| V8 (`rusty_v8` / `deno_core`) | rapide, compatible | binaire et RAM plus lourds |
| Boa | Rust pur, déjà essayé par Blitz | maturité et vitesse |

Un seul moteur par processus, partagé par toutes les surfaces du processus.

### 9.4 Fils et boucle

Tout ce qui touche l'arbre (Rust `.rsx`, JS, `blitz-dom`) tourne sur le fil UI,
comme aujourd'hui (`state.rs` n'est pas `Send`). Les fils de travail gardent le
`Poster`. Le rendu se fait sur demande : on redessine quand une zone est sale ou
quand une animation tourne, jamais sur un minuteur fixe ; la synchronisation
verticale se fait par `PresentMode::Fifo`.

### 9.5 Choix par fenêtre

`Config::engine(Engine::Native | Engine::Webview | Engine::Auto)`. En `Auto`, le
compilateur connaît les paquets npm importés (`bundle.rs`) : une liste de paquets
non pris en charge fait choisir la webview pour cette fenêtre. Pas de changement
d'API pour une application existante : l'absence de réglage vaut `Webview`
jusqu'à la phase 6.

---

## 10. Licences et dépendances

| Brique | Licence | Remarque |
|---|---|---|
| Blitz, Taffy, Parley, AnyRender, Vello, AccessKit, winit | Apache-2.0 / MIT | compatibles avec rustx (MIT/Apache) |
| Stylo (`stylo_taffy`) | MPL-2.0 | copyleft au niveau du fichier, sans effet sur le code de rustx |
| GPUI | Apache-2.0 (dépendre des crates `gpui`, pas du dépôt Zed, qui mélange GPL et AGPL) | non retenu |
| Slint | GPL-3 ou licence libre de droits | non retenu |
| QuickJS-NG / V8 / Boa | MIT / BSD / MIT-Apache | à confirmer en E1 |

Nouvelle dépendance **optionnelle** seulement : le moteur natif est une
fonctionnalité Cargo (`engine-native`), désactivée par défaut jusqu'à la phase 6.
`deny.toml` doit accepter MPL-2.0 pour Stylo.

---

## 11. Risques principaux

| Risque | Effet | Parade |
|---|---|---|
| Blitz en bêta, API changeante | casse à chaque montée de version | version figée ; mise à jour planifiée ; contributions amont (IME, sticky) plutôt que fourche |
| IME absent dans Blitz | saisie impossible en CJK et peu pratique ailleurs | l'implémenter (winit `Ime` vers Parley) et le proposer en amont ; bloquant pour le défaut natif |
| Couverture DOM : longue traîne | une bibliothèque casse en silence | spécifier la liaison par **traçage** (§13, E2) ; tests de conformité par paquet ; repli webview |
| Moteur JS sans JIT trop lent | React lent sur un i3 | E1 mesure avant de choisir |
| Mémoire de Blitz (#286) | pas de gain réel | E0 mesure ; `vello_cpu` ; plusieurs surfaces par processus |
| `hasvk` incomplet | artefacts ou plantage GPU | ordre de repli GL puis CPU (§8) |
| Écarts de rendu CSS avec WebKit | Aztra ne ressemble plus à ses références | comparaison d'images par page, WebKit contre natif, en CI |
| Taille de compilation de Stylo | builds plus longs | fonctionnalité optionnelle ; cache |

---

## 12. Alternative si H échoue

Seuils d'échec de E0 : PSS d'une surface native au-dessus de 120 Mo, CPU au repos
au-dessus de 1 %, ou moins de 60 images par seconde en défilement sur la HD 4600.

- **Le moteur natif tient, mais la liaison DOM est irréaliste** (E2 trop large) :
  S3 + S1. Les composants d'interface d'Aztra (shadcn) sont réécrits en `.rsx`
  (ce sont surtout des `div` stylés par Tailwind) ; npm ne garde que la logique
  pure ; les fenêtres qui ont besoin de Radix restent sur webview.
- **Le moteur natif ne tient pas** : S1 optimisée. Un seul `WebContext` et un seul
  processus web pour toutes les surfaces d'Aztra, un bundle découpé par fenêtre,
  plus d'animations `infinite` au repos. Ensuite, évaluer S1b (Servo) comme
  remplaçant de wry.

---

## 13. Feuille de route

Durées en semaines-personne, **estimations [H]** à réviser après E0.

| Phase | Contenu | Sortie / critère | Durée |
|---|---|---|---|
| **E0** | Prototype isolé dans `research/native-poc/` (hors workspace) : `blitz-dom` + AnyRender + winit, et un applicateur des 13 commandes. Faire tourner `apps/counter` et la calculatrice d'Aztra (CSS Tailwind réel). Six cas de `AUDIT.md` §6, mesurés par `measure.sh`, WebKit contre natif. | Chiffres [M] ; décision go / no-go selon les seuils du §12 | 2-3 |
| **E1** | Moteur JS : React 19 + un rendu de liste sous QuickJS-NG, V8, Boa ; temps de rendu, RAM, taille. | Choix du moteur | 1 |
| **E2** | Traçage de la surface DOM : un `Proxy` sur `document`, `Element.prototype`, `window` dans le moteur webview actuel, en parcourant chaque page d'Aztra. | Liste exacte des API DOM appelées = spécification de la liaison | 1 |
| 1 | Couture de moteur dans rustx : `enum Op`, contrat de moteur extrait de `host.rs`, le moteur webview passe par ce contrat. Aucun changement visible. | Tous les tests et `apps/` inchangés | 2-3 |
| 2 | `rustx-native` pour le `.rsx` pur : événements, focus, champs de texte, IME, défilement, polices, AccessKit, presse-papiers, fenêtre via `rustx-os`. | `apps/` sans npm identiques aux deux moteurs (comparaison d'images) | 6-10 |
| 3 | Moteur JS + modules hôtes ; `fm`/`fu` natifs ; rappels avec valeur de retour. | Bibliothèques de logique pure OK | 3-4 |
| 4 | Liaison DOM pour `react-dom` (selon E2) : nœuds, attributs, classes, styles, événements, focus, géométrie, `getComputedStyle`, observateurs, `requestAnimationFrame`, portails. | Radix, cmdk, sonner, vaul : tests de conformité verts | 8-12 |
| 5 | `Engine::Auto`, Canvas 2D, outils (inspecteur, overlay d'images). | Choix automatique par fenêtre | 3-4 |
| 6 | Aztra : surfaces du shell d'abord (panneau, dock, lanceur, réglages rapides) **dans un seul processus**, puis les applications. Natif par défaut. | Objectifs RAM / CPU / FPS d'Aztra atteints | 4-6 |

Total indicatif : 33 à 50 semaines-personne. Le risque se concentre dans les
phases 2 (IME, champs de texte) et 4 (couverture DOM).


### 13.1 Avancement (2026-12-09)

- **E0 : go.** La calculatrice d'Aztra (Tailwind réel) rendue par Blitz hors
  écran : analyse 113 ms, style et mise en page 41 ms, peinture 14 ms,
  image suivante 10 ms, pic 38 Mo (webview : environ 340 Mo).
- **Phase 1 faite.** `rustx_webview::engine` : `set_runner`, `set_waker`,
  `take_ops`, `ready`, `frame_begun`, `event`, `close_requested`,
  `shut_down`, `set_window_handler`. Les commandes de fenêtre passent par
  `window::WindowOp`, quel que soit le moteur. wry et tao sont derrière la
  feature `webview` (par défaut) : sans elle, le crate est le runtime seul.
- **Phase 2 commencée.** Crate `rustx-native` : applicateur des 13 commandes
  sur `blitz-dom`, événements avec le même enregistrement que
  l'interpréteur (bouillonnement, `seq` des champs, `sp` ignoré s'il est
  périmé), fichiers de l'application par `rustx://app/`, titre suivi,
  contrôles de fenêtre sur winit, rendu Vello CPU écrit directement dans le
  tampon softbuffer (un seul tampon plein écran).
- **Mesure `apps/counter`** (`--no-default-features --features native`,
  release, X11, 975×693) : 13 bibliothèques au lieu de 129, RSS 32 Mo
  (webview : 154 + 189 Mo), mémoire anonyme 5,2 Mo, 0 % de CPU au repos.
  Ce qui reste du RSS : pages du binaire (18 Mo, surtout Stylo), tampon de
  fenêtre partagé avec X (2,6 Mo), libc (1,6 Mo).
- Objectif fixé : 5 Mo pour une application comme `counter`. Atteint pour la
  mémoire propre du processus : profil `lean` (LTO, `opt-level = "s"`),
  `Private_Dirty` = 4,9 Mo (tas 3,3 Mo, relocations du binaire 0,65 Mo). Le
  RSS (26,7 Mo) compte surtout des pages de code propres, partagées entre
  processus et récupérables par le noyau.
- **Phase 3 commencée.** QuickJS-NG (`rquickjs`, feature `js`), démarré au
  premier `fm` seulement. `js/dom.js` : un DOM léger côté JS (nœuds,
  attributs, `style`, `classList`, événements avec capture et
  bouillonnement, sélecteurs courants, minuteries, `requestAnimationFrame`,
  `Intl` minimal). Il écrit dans la fenêtre avec les mêmes commandes, plus
  `td` (texte) et `dt` (détacher sans libérer). `getBoundingClientRect` et
  le focus sont lus dans Blitz, sur le même fil. Les rappels React, les
  fonctions Rust synchrones (`window[name]`) et asynchrones passent sans
  message.
- **Mesure, vrai React** (React 19, `runtime.js`, bundle d'Aztra de 4,8 Mo) :
  le `Button` shadcn et le `Checkbox` Radix sont rendus dans Blitz, et le
  clic bascule le Checkbox. Le bytecode est chargé sans source ni infos de
  débogage (tas JS de 28 à 22,8 Mo), et mis en cache dans
  `~/.cache/rustx/js` : démarrage plus montage de 933 ms à 275 ms à chaud.
  Prochaine coupe mémoire : un bundle par fenêtre (le bundle d'Aztra
  embarque xterm, shiki et recharts pour toutes les fenêtres).
- **API web ajoutées (2026-12-15).** `getComputedStyle` et `CSS.supports`
  lus dans Stylo ; `innerHTML` (analyseur léger, entités, SVG) ;
  `ResizeObserver` et `IntersectionObserver` calculés avant chaque rendu ;
  `innerWidth`/`innerHeight` suivent la fenêtre ; `fetch` (GET/HEAD) pour
  les fichiers de l'application et les URL `data:`. Le réseau reste aux
  commandes Rust : `fetch` d'une URL http(s) est rejeté.
- **Natif par défaut.** `rustx` active la feature `native` par défaut ;
  la webview devient optionnelle
  (`default-features = false, features = ["webview"]`). Les deux ensemble :
  le moteur natif dessine. Les projets créés par `rustx new` en héritent.
- **Vérification intégrale (2026-12-15).** `RUSTX_HEADLESS` fait tourner
  toute application sans fenêtre, pilotée par un script (`docs/testing-headless.md`).
  Le monkey, 200 clics à graine fixe par application, a trouvé et fait
  corriger :
  - un `st` sur un nœud texte, qui faisait paniquer Blitz (le clic de `ui-rsx`) ;
  - des insertions que le DOM refuse (ancre étrangère, cycle) ;
  - `select.options`, absent ;
  - `IntersectionObserver` avec `root: document` ;
  - `dt` sur un nœud déjà libéré ;
  - une fenêtre secondaire relancée à l'infini en headless.

  Un test applique aussi 300 séquences aléatoires de commandes et
  d'entrées, qui ne doivent jamais paniquer. Le job CI `native` exécute le tout.
- **Canvas 2D natif.** Chemins, arcs, transformations, dégradés, clips et
  `clearRect`, peints par Vello CPU dans l'image de l'élément. WebGL n'est
  pas disponible : `getContext("webgl")` renvoie `null`, comme un navigateur
  sans WebGL. `nemo-design` (Three.js) reste donc à la webview.
- **Mesure de frame** (`bench`, release, 900×640, peinture CPU complète) :
  un clic avec restyle, layout et peinture prend 3,9 ms en médiane
  (6 ms au pire). La page d'accueil de `counter` prend 7,2 ms. La feature
  `parallel-paint` peint sur tous les cœurs sauf un, pour les grandes fenêtres.

---

## 14. Ce qui reste inchangé

- La syntaxe `.rsx`, le compilateur, la carte des erreurs, le LSP.
- `rustx_dom` : `Element`, `diff`, l'état par emplacement source, routes, store.
- L'API publique : `rustx::App`, `Config`, `#[rustx::main]`, `rustx::window`,
  `rustx::os`.
- Le modèle de fils et le `Poster`.
- `npm install` et le bundle esbuild ; les styles CSS et Tailwind.
- `rustx-os`, `rustx package`, le système de mise à jour.
- Le moteur webview, qui reste disponible.

## 15. Ce qui s'adapte ou se remplace

- `dom.rs` : commandes typées, JSON seulement pour la webview (adaptation).
- `host.rs` : contrat de moteur extrait (abstraction).
- `foreign.rs` : appels directs et valeurs de retour dans le moteur natif (adaptation).
- `interpreter.js`, wry/tao, CSS et composition du navigateur : remplacés **dans le
  moteur natif** par `blitz-dom`, AnyRender et winit.
- Canvas, WebGL, API web larges, contenu distant : repli webview (pas de
  remplacement prévu avant la phase 5).

---

## 16. Réponses aux questions de `AUDIT.md` §10

1. **Garder l'expérience de développement sans Chromium ?** Oui pour le `.rsx` :
   le compilateur et l'arbre ne dépendent pas du navigateur. Sous Linux, rustx
   n'utilise d'ailleurs déjà plus Chromium mais WebKitGTK.
2. **React sans DOM de navigateur ?** Oui, à condition de fournir un DOM : le vrai
   `react-dom` sur une liaison adossée à `blitz-dom`. Sans DOM (type GPUIX), les
   hooks marchent mais pas les bibliothèques d'interface.
3. **Les composants `.rsx` existants ?** Oui, sans modification : ils produisent
   les mêmes 13 commandes.
4. **Meilleur équilibre ?** H : Blitz + moteur JS + liaison DOM, et webview par
   fenêtre en repli (sous réserve de E0).
5. **GPUI est-il le meilleur moteur ?** Non pour rustx. Il est excellent pour une
   interface écrite en Rust, mais n'a ni CSS ni DOM, et impose son framework.
   Blitz partage ses briques (Taffy, AccessKit) et garde le CSS.
6. **Une représentation intermédiaire propre à rustx ?** Elle existe (les 13
   commandes). La typer et la garder retenue ; ne pas inventer un second langage
   d'interface.
7. **Ce qui doit rester indépendant du moteur :** compilateur, `rustx-dom` (arbre,
   diff, état, routes), `rustx-os`, API publique, bundle npm, outils.
8. **Plus petite expérience utile :** E0, un applicateur des 13 commandes sur
   `blitz-dom` qui affiche `apps/counter` et la calculatrice d'Aztra, mesuré contre
   WebKit sur cette machine.
9. **Coût et risque :** 33 à 50 semaines-personne [H] ; risque élevé sur l'IME et
   la couverture DOM, moyen sur la mémoire de Blitz et `hasvk`.
10. **Pour dix ans de maintenance :** la couture de moteur et les commandes typées
    d'abord (phase 1), car elles gardent tous les choix ouverts ; puis Blitz, qui
    suit les standards CSS par Stylo au lieu d'un dialecte maison ; et la webview
    gardée en repli, jamais supprimée.

---

## 17. Références

Primaires (vérifiées le 2026-12-09, détail dans les notes) :
- GPUI : https://github.com/zed-industries/gpui · https://crates.io/crates/gpui ·
  https://raw.githubusercontent.com/zed-industries/zed/main/docs/src/linux.md
- GPUIX : https://github.com/remorses/gpuix
- Blitz : https://github.com/DioxusLabs/blitz · https://blitz.is/status/css ·
  https://github.com/DioxusLabs/blitz/issues/119 · https://github.com/DioxusLabs/blitz/issues/286 ·
  https://github.com/DioxusLabs/blitz/tree/main/packages/blitz-vibey-script
- AnyRender : https://github.com/DioxusLabs/anyrender · Taffy : https://github.com/DioxusLabs/taffy ·
  Vello : https://github.com/linebender/vello · Parley : https://github.com/linebender/parley ·
  AccessKit : https://github.com/AccessKit/accesskit
- Servo : https://servo.org/blog/2026/04/13/servo-0.1.0-release/ · https://crates.io/crates/servo
- Wry : https://github.com/tauri-apps/wry
- Mesa hasvk : https://docs.mesa3d.org/relnotes/22.3.0.html
