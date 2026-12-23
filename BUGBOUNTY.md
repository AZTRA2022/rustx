# Bug bounty du moteur natif — 2026-12-22

Méthode : trois sondes JavaScript exécutées dans `NativeDoc` (QuickJS et `js/dom.js`), avec la configuration réelle (`user_agent_sheets`, viewport 400x300). Le harnais (le modèle de `tests/editing.rs`, avec un script lu depuis `$PROBE`) n'a pas été gardé dans le dépôt. Chaque ligne ci-dessous est un résultat observé, pas une supposition. Les lignes marquées « lu » ont été vérifiées en lisant le code.

Légende :
- **faux** : l'API existe mais donne un mauvais résultat.
- **plante** : `not a function` ou une exception là où le navigateur répond.
- **absent** : le global ou la propriété est `undefined`.
- **lu** : vérifié par lecture du code.

Impact : **A** casse une bibliothèque courante ou fait perdre des données, **B** donne un rendu ou un comportement faux, **C** est mineur.

## 1. Bugs (123)

### Analyse et sérialisation HTML

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 1 | `innerHTML` n'échappe pas `&` dans les attributs | `<a href="x&y">` | faux | B |
| 2 | Les éléments vides sont sérialisés avec une balise fermante | `<br></br><img src="x"></img>` ; une ré-analyse donne deux `<br>` | faux | B |
| 3 | `<p>a<p>b` : le second `<p>` est imbriqué au lieu de fermer le premier | 1 enfant au lieu de 2 | faux | B |
| 4 | `<li>` ne se ferme pas implicitement | 1 enfant au lieu de 2 | faux | B |
| 5 | `<option>` ne se ferme pas implicitement ; `select.value` et `selectedIndex` sont faux | 1 enfant | faux | A |
| 6 | `<table><tr>` : pas de `<tbody>` implicite | `querySelector("tbody")` donne null | faux | B |
| 7 | Le setter `outerHTML` ne fait rien | le DOM reste inchangé | faux | B |
| 8 | `template.content` | undefined | absent | A |
| 9 | `<textarea>hi</textarea>` : `value` vaut "" | `["",null,"hi"]` | faux | A |
| 10 | `input.defaultValue` | null | faux | B |
| 11 | `input.type` d'un type inconnu n'est pas ramené à `text` | `bogus` | faux | C |

### Nœuds et arbre

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 12 | `NodeList.item()` | not a function | plante | B |
| 13 | `HTMLCollection.item()` | not a function | plante | B |
| 14 | `HTMLCollection.namedItem()` | not a function | plante | C |
| 15 | `isEqualNode` | not a function | plante | B |
| 16 | `isSameNode` | not a function | plante | C |
| 17 | `before` / `after` (ChildNode) | not a function | plante | A |
| 18 | `replaceWith` | not a function | plante | A |
| 19 | `insertAdjacentHTML` | not a function | plante | A |
| 20 | `insertAdjacentText` | not a function | plante | B |
| 21 | `normalize` | not a function | plante | B |
| 22 | `DocumentFragment.append` | not a function | plante | A |
| 23 | Les constantes `Node` manquent sur les instances (`text.TEXT_NODE`) | undefined | absent | B |
| 24 | Idem pour `el.ELEMENT_NODE` | undefined | absent | B |
| 25 | `Text.wholeText` ne joint pas les nœuds texte voisins | `a` au lieu de `ab` | faux | C |
| 26 | `getAttributeNode` | not a function | plante | C |
| 27 | `hasAttributes` | not a function | plante | C |
| 28 | `document.createAttribute` | absent | absent | C |
| 29 | `document.getElementsByName` | not a function | plante | B |
| 30 | `innerText` inclut le texte en `display:none` | `abc` au lieu de `ac` | faux | B |
| 31 | `innerText` ignore `<br>` | `ab` au lieu de `a\nb` | faux | B |
| 32 | `Range.createContextualFragment` | absent | absent | B |
| 33 | `Node.lookupNamespaceURI` | absent | absent | C |
| 34 | `Node.baseURI` | absent | absent | C |
| 35 | `Object.prototype.toString` d'un `div` | `[object Object]` (casse les `isElement` qui se fient au tag) | faux | B |
| 36 | `document.implementation` | undefined | absent | B |
| 37 | `DOMParser` | not defined | absent | A |
| 38 | `XMLSerializer` | not defined | absent | B |
| 39 | `HTMLTableElement.rows` | undefined | absent | B |
| 40 | `tr.cells` | undefined | absent | B |

### Styles

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 41 | `style.width = 10` (sans unité) est accepté | `"10"` au lieu de `""` | faux | B |
| 42 | `getPropertyPriority` / priorité de `setProperty` | not a function | plante | B |
| 43 | `getComputedStyle(el).length` vaut 0 : impossible d'itérer | 0 | faux | B |
| 44 | `<style>.sheet` est undefined : `insertRule` plante (emotion et styled-components en mode « speedy », le mode production) | cannot read property 'insertRule' | plante | A |
| 45 | `document.styleSheets` | undefined | absent | B |
| 46 | `CSSStyleSheet` constructible / `adoptedStyleSheets` | not defined | absent | B |

### Attributs reflétés

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 47 | `a.href` n'est pas absolu | `/x` | faux | B |
| 48 | `a.pathname` / `hash` | faux (aucun `URL` derrière) | faux | B |
| 49 | `svg.className` n'est pas un `SVGAnimatedString` | une chaîne | faux | C |
| 50 | `svg.viewBox.baseVal` | undefined | absent | B |
| 51 | `el.lang` n'est pas reflété | attribut absent | faux | C |
| 52 | `el.dir` n'est pas reflété | attribut absent | faux | B |
| 53 | `el.draggable` n'est pas reflété | attribut absent | faux | B |
| 54 | `el.spellcheck` | undefined | absent | C |
| 55 | ARIA : `el.ariaLabel` n'est pas reflété | attribut absent | faux | B |
| 56 | `el.role` n'est pas reflété | attribut absent | faux | B |
| 57 | `img.srcset` n'est pas reflété | attribut absent | faux | B |
| 58 | `details.open = true` ne pose pas l'attribut `open` (le rendu reste fermé) | `[true,null]` | faux | A |
| 59 | `el.inert = true` ne pose pas l'attribut | `[true,null]` | faux | A |

### Sélecteurs

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 60 | `:scope > i` ne trouve rien | 0 au lieu de 1 | faux | A |

### Formulaires

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 61 | `checkbox.click()` ne coche pas | `checked` reste false | faux | A |
| 62 | `checkbox.click()` n'émet pas `change` | 0 évènement | faux | A |
| 63 | Un clic sur `<label>` n'active pas son contrôle | non coché | faux | A |
| 64 | Un clic sur un bouton de formulaire n'émet pas `submit` | 0 évènement | faux | A |
| 65 | `form.requestSubmit` | not a function | plante | A |
| 66 | `form.reset` | not a function | plante | B |
| 67 | `form.elements` | undefined | absent | A |
| 68 | `document.forms` | undefined | absent | B |
| 69 | `FormData` | not defined | absent | A |
| 70 | `input.labels` | undefined | absent | B |
| 71 | `label.control` | undefined | absent | B |
| 72 | `setSelectionRange(1,3)` est ignoré | `[5,5]` | faux | A |
| 73 | `checkValidity` | not a function | plante | A |
| 74 | `validity` | undefined | absent | A |
| 75 | `setCustomValidity` / `validationMessage` | not a function | plante | B |
| 76 | `Option` (constructeur) / `select.add` | not defined | absent | B |
| 77 | `<fieldset disabled>` ne désactive pas ses contrôles | `disabled` vaut false, `:disabled` ne correspond pas | faux | B |
| 78 | `input.stepUp` / `stepDown` | not a function | plante | C |
| 79 | `input.list` (datalist) | undefined | absent | C |
| 80 | `progress.value` / `position` | faux | faux | C |
| 81 | `dialog.showModal` / `close` | not a function | plante | A |
| 82 | Popover : `showPopover` / `:popover-open` | not a function | plante | B |

### Fenêtre, document, navigation

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 83 | `window.top` / `window.parent` | undefined (`window.top !== window` est vrai ; certains scripts se croient dans une iframe) | absent | A |
| 84 | `history.pushState` ne fait rien ; `history.state` reste null | null | faux | A |
| 85 | `location` ne bouge pas après `pushState` | `/` | faux | A |
| 86 | `document.currentScript` | absent | absent | C |
| 87 | `document.URL` | undefined | absent | B |
| 88 | `document.location` | undefined | absent | B |
| 89 | `document.characterSet` | undefined | absent | C |
| 90 | `document.contentType` | undefined | absent | C |
| 91 | `document.doctype` | absent | absent | C |
| 92 | `document.dir` | undefined | absent | C |
| 93 | `window.name`, `origin`, `isSecureContext`, `length` | undefined | absent | B |
| 94 | `window.print`, `stop`, `find` | undefined | absent | C |
| 95 | `outerWidth`, `screenX` | undefined | absent | C |
| 96 | `window.visualViewport` (utilisé par floating-ui et vaul) | undefined | absent | B |
| 97 | `offsetParent` rend l'ancêtre non positionné au lieu de `body` | `div` | faux | B |
| 98 | `svg.getBBox()` | `{0,0,0,0}` pour un `rect` de 10x5 | faux | B |
| 99 | `canvas.toDataURL()` | `data:,` | faux | B |
| 100 | `performance.mark()` | undefined au lieu d'une entrée | faux | C |
| 101 | `performance.getEntriesByType` | not a function | plante | C |

### Langage et plateforme

| # | Bug | Observé | Type | Impact |
|---|-----|---------|------|--------|
| 102 | **Corrigé** (`tests/platform.rs`). `URL`, `URLSearchParams` | not defined (casse les routeurs, `fetch` relatif, `new URL(import.meta.url)`) | absent | A |
| 103 | **Corrigé** (`tests/platform.rs`). `AbortController` / `AbortSignal` | not defined (casse `fetch` annulable, TanStack Query, `addEventListener({signal})`) | absent | A |
| 104 | **Corrigé** (`tests/platform.rs`). `crypto.getRandomValues` / `randomUUID` | not defined (casse nanoid et uuid) | absent | A |
| 105 | `crypto.subtle` | absent | absent | B |
| 106 | `TextEncoder.encodeInto` | absent | absent | B |
| 107 | `TextDecoder` ignore `fatal: true` | `ÿ` au lieu d'une exception | faux | B |
| 108 | `TextDecoder("utf-16le")` décode en Latin-1 | `h\u0000i\u0000` | faux | B |
| 109 | `Intl.NumberFormat("fr-FR")` formate en anglais | `1,234.5` | faux | A |
| 110 | `localeCompare` ignore la langue | `"é".localeCompare("f","fr")` donne 1 | faux | B |
| 111 | `reportError` n'émet pas `error` sur `window` | 0 évènement | faux | B |
| 112 | `FileReader` | absent | absent | B |
| 113 | `execCommand("insertText")` renvoie false (Lexical et les anciens éditeurs s'en servent) | false | faux | A |
| 114 | `queryCommandSupported` | false | faux | B |
| 115 | Constructeurs `CompositionEvent`, `ClipboardEvent`, `ErrorEvent`, `PromiseRejectionEvent`, `TouchEvent` | absent | absent | B |
| 116 | `InputEvent.isComposing` | absent | absent | B |
| 117 | `MessagePort.addEventListener` / `start` | absent | absent | B |
| 118 | `customElements` | not defined (Lit, Shoelace et toute web component plantent) | absent | A |

### Côté Rust

| # | Bug | Preuve | Type | Impact |
|---|-----|--------|------|--------|
| 119 | L'IME n'atteint jamais JS : Blitz reçoit `Ime` (`vendor/blitz-dom/src/events/driver.rs:373`), mais `crates/rustx-native/src/events.rs` ne le transmet pas. Aucun `compositionstart`/`end` ; les touches mortes et la saisie CJK sont perdues dans un `contenteditable`. | lu | lu | A |
| 120 | `routes.rs:203` lit un `.rsx` illisible comme vide (`unwrap_or_default`) : les composants disparaissent sans erreur | lu | lu | B |
| 121 | `routes.rs:274` : même chose | lu | lu | B |
| 122 | Le build échoue sur une erreur esbuild, mais l'erreur est attribuée à `#[rustx::main]` (la macro lance le build) au lieu du fichier fautif | constaté sur ioser | constaté | B |
| 123 | **Corrigé.** Le bundle n'était reconstruit que si `components/`, `lib/` ou `package*.json` changeaient : une modification de `hooks/` ou de `styles/` (dossiers écrits par shadcn et TipTap) laissait un bundle périmé, sans erreur. `bundle_is_current` parcourt désormais toute l'application, sauf `node_modules`, `target`, `.rustx`, `.git` et `assets`, et ne regarde que les fichiers lus par esbuild. Test : `a_hook_saved_after_the_bundle_makes_it_stale_and_a_page_does_not`. | constaté sur ioser (bundle à 21:54 après une modification à 22:44) | constaté | A |

Répartition : **A** 34, **B** 65, **C** 24.

## 2. Insuffisances face à GPUI (50)

GPUI est le framework de Zed : Rust natif, rendu GPU, pas de JS. Chaque ligne dit ce que GPUI fait et ce que rustx fait aujourd'hui. Les chiffres rustx sont mesurés sur cette machine.

### Architecture et coût

1. **Chaîne de rendu.** GPUI : un seul langage, de l'état jusqu'aux pixels. rustx : JSX vers bundle esbuild, puis QuickJS, puis la cale `dom.js` (3 800 lignes), puis Blitz, Stylo, Taffy, Parley et Vello. Chaque évènement traverse Rust, JS, puis Rust.
2. **Taille de la pile.** GPUI : un crate de rendu et quelques dépendances plateforme. rustx-native : 540 crates (445 sans js, webgl et audio).
3. **Build release.** ioser : 11 min 03 s ; debug : 1 min 20 s.
4. **Binaire.** ioser release fait 50,8 Mo.
5. **Mémoire.** rustx : 64 Mo RSS au repos et 94 Mo après 60 images pour un éditeur. GPUI ne porte ni moteur JS ni moteur CSS.
6. **Cache de styles.** GPUI applique les styles Rust à la construction de l'élément. rustx passe la cascade Stylo complète, plus le calcul des sélecteurs, à chaque changement de classe.
7. **Typage.** GPUI : état et vues typés de bout en bout (`Entity<T>`). rustx : l'état des composants npm vit en JS, sans type côté Rust.
8. **Erreurs à la compilation.** GPUI : une faute dans une vue est une erreur `rustc`. rustx : une faute dans un composant JS est une erreur à l'exécution (`TypeError: not a function`).
9. **Débogage.** GPUI : un seul débogueur (lldb ou gdb). rustx : deux mondes (Rust et QuickJS), sans source maps dans les traces QuickJS (`at <anonymous> (<null>:0:1)`).
10. **Ordonnancement.** GPUI a deux exécuteurs intégrés, premier plan et arrière-plan (`cx.spawn`, `background_spawn`). rustx : les minuteurs JS et le thread de 16 ms (`host.rs:469`) ne sont pas unifiés avec async Rust.

### Rendu

11. **GPU par défaut.** GPUI : Metal, Vulkan (Blade) et DirectX. rustx : `vello_cpu` par défaut ; le GPU passe par la feature `gpu`, opt-in.
12. **Lots de primitives.** GPUI regroupe quads, ombres, chemins, sprites et texte par lot dans sa `Scene`. rustx repeint par Vello sans couche de lots propre à l'appli.
13. **Pire image.** rustx : 12,71 ms observées (médiane 0,57 ms). Pas de budget garanti à 120 Hz.
14. **Texte sous-pixel.** GPUI rastérise les glyphes avec un atlas et du sous-pixel par plateforme. rustx dépend du rendu Vello et Parley, sans atlas partagé entre images.
15. **SVG.** GPUI rastérise les icônes SVG en cache (resvg). rustx : les icônes inline passent par le DOM, et `getBBox` est faux (bug 98).
16. **Ombres et flous.** GPUI les fait en shader natif. En `vello_cpu`, `box-shadow` et `filter: blur` coûtent sur le CPU.
17. **Animations.** GPUI : `with_animation`, avec easing en Rust, sans DOM. rustx : `@keyframes`, transitions CSS et rAF JS passent tous par la restylisation.
18. **Images.** GPUI a un cache d'images asynchrone et décode hors du thread UI. rustx : pas de cache décodé partagé exposé à l'appli.

### Entrée et texte

19. **IME.** GPUI a `InputHandler` / `EntityInputHandler` complets (préédition, plages marquées). rustx : l'IME n'atteint pas JS (bug 119).
20. **Champs de texte.** GPUI : éditeur de Zed, multi-curseur et grandes tailles. rustx : `contenteditable` réimplémenté en JS dans `dom.js`, sans bidi ni composition.
21. **Actions et keymap.** GPUI : actions typées, keymap avec contextes et accords (`cmd-k cmd-s`). rustx : seulement `keydown` DOM, aucun système de raccourcis.
22. **Focus.** GPUI : `FocusHandle` et ordre de tabulation explicite. rustx : `tabindex` DOM et `focus()` JS.
23. **Glisser-déposer.** GPUI : `on_drag` avec une charge typée. rustx : DataTransfer DOM à travers la cale.
24. **Curseurs.** GPUI fixe le curseur par hitbox. rustx passe par le CSS `cursor` restylé.
25. **Hit-testing.** GPUI : `Hitbox` dans la phase de prépaint. rustx : passe par la boîte Blitz, puis le dispatch DOM JS.
26. **Défilement.** GPUI : `ScrollHandle` programmatique et ancrages. rustx : `scrollTop` passe par la cale, avec des écarts (bug 97).

### Listes et données

27. **Virtualisation.** GPUI : `uniform_list` et `list` virtualisés intégrés. rustx : aucune ; il faut une bibliothèque JS (react-virtual), qui dépend de `ResizeObserver` émulé.
28. **Grandes listes.** Une liste de 10 000 lignes coûte 10 000 nœuds Blitz avec style Stylo ; GPUI n'en construit que les lignes visibles.
29. **Modèles réactifs.** GPUI : `cx.notify`, `observe` et `subscribe` entre entités. rustx : deux systèmes, les signaux Rust et l'état React, synchronisés par patchs.
30. **État global.** GPUI : `Global` typé. rustx : globaux JS ou Rust, sans pont typé.

### Plateforme

31. **Fenêtres multiples.** GPUI : `cx.open_window` à volonté. rustx : aucun code d'ouverture de seconde fenêtre (`open_window`/`new_window` : 0 occurrence).
32. **Menus natifs.** GPUI : barre de menus macOS et menus d'application. rustx : aucun (`muda` : 0).
33. **Dialogues de fichiers.** GPUI : `prompt_for_paths` et `prompt_for_new_path`. rustx : aucun sélecteur natif exposé ; `<input type=file>.files` absent.
34. **Invites modales natives.** GPUI : `window.prompt(level, msg, answers)`. rustx : `alert`, `confirm` et `prompt` sont des bouchons.
35. **Décorations côté client.** GPUI les gère sous Wayland (CSD) avec redimensionnement. rustx dépend de winit.
36. **Presse-papiers.** GPUI transporte des métadonnées typées (`ClipboardItem` avec entrées). rustx ne passe que du texte, par la cale.
37. **Ouverture d'URL et de fichiers.** GPUI : `cx.open_url` et `reveal_path`. rustx : pas d'API équivalente documentée.
38. **Thème système.** GPUI suit l'apparence de la fenêtre (`observe_window_appearance`). rustx : `prefers-color-scheme` seulement à travers la cale.
39. **Affichages multiples et DPI.** GPUI : `cx.displays()` et changements d'échelle par fenêtre. rustx : `screen` minimal (`outerWidth` et `screenX` absents, bug 95).
40. **Mise en veille du rendu.** GPUI ne dessine que sur `notify`. rustx garde un battement JS (minuteur et `tick`) quand un curseur ou une animation est actif.

### Outils et qualité

41. **Tests déterministes.** GPUI : `TestAppContext`, ordonnanceur simulé, temps contrôlé, graines aléatoires. rustx : headless réel avec délais (`RUSTX_HEADLESS_TIMEOUT`).
42. **Inspecteur.** GPUI a un inspecteur d'éléments en Rust. rustx : raccourcis Alt+D/H/T en debug seulement, sans arbre ni styles.
43. **Profilage.** GPUI a des traces par image dans Zed. rustx : `bench` headless seulement.
44. **Diagnostics de build.** GPUI : erreurs `rustc` directes. rustx : les erreurs esbuild et Tailwind sortent sous `#[rustx::main]` (bug 122).
45. **Temps d'itération.** GPUI : un `cargo build` incrémental. rustx : `cargo` plus esbuild plus Tailwind plus sass plus copie d'assets.
46. **Compatibilité web.** GPUI ne promet rien. rustx promet des composants npm, mais 123 écarts mesurés cassent des bibliothèques courantes (`URL`, `AbortController`, `customElements`, formulaires).
47. **Sécurité.** GPUI n'exécute pas de code tiers dynamique. rustx exécute le JS npm dans QuickJS sans isolation de capacités.
48. **Plateformes.** GPUI : macOS, Linux et Windows soutenus par une équipe produit. rustx : fork local de Blitz et d'anyrender (`vendor/`) à maintenir soi-même.
49. **Écosystème de composants.** GPUI : bibliothèque `gpui-component` (une soixantaine de composants natifs). rustx : composants React à travers la cale, sans équivalent natif Rust.
50. **Démarrage.** rustx : 0,56 s jusqu'à la première image d'ioser, dont le chargement de 3,3 Mo de JS. GPUI ne charge aucun bundle.

## 3. Hors périmètre de cette passe

- Rendu CSS au pixel (grid, sticky, transformations 3D, `backdrop-filter`) : non vérifié, il faut des captures.
- Windows et macOS : non testés.
- WebGL et audio : non sondés.

## 4. Temps de build (4 cœurs, 7 Go, sccache, Rust 1.100, rust-lld)

| Cas | Avant | Après | Comment |
|---|---|---|---|
| Rien n'a changé | 0,4 s | 0,4 s | |
| Page `.rsx` enregistrée | 6 à 8 s | **3,0 s** | profil dev ci-dessous |
| Nouvelle application, `CARGO_TARGET_DIR` partagé | 22 s | **11,4 s** | bundle esbuild, sass et Tailwind compris |
| Premier build de la machine (cache vide) | — | 5 min 04 s | 405 compilations : incompressible sur 4 cœurs sans binaires précompilés |
| Release (ioser) | 11 min 03 s | non traité | |

Avant la correction, l'édition de liens prenait 3,6 s sur 7,5 s : le debuginfo complet des 540 crates, soit un binaire de 817 Mo. Les autres étapes : vérifications cargo 0,6 s, macro 1,2 s, Tailwind et génération de code 1,6 s.

Le correctif est appliqué au gabarit de `rustx new` (`crates/rustx-cli/src/new.rs`) :

```toml
[profile.dev]
debug = "line-tables-only"

[profile.dev.package."*"]
debug = false
```

Le binaire debug passe à 175 Mo, et les traces nomment toujours les lignes de l'application.

Pour qu'une nouvelle application démarre en 11 s au lieu de 5 min, on partage un seul dossier de build entre applications : `export CARGO_TARGET_DIR=~/.cache/rustx/target`. La CLI le respecte déjà (`target_directory_told`).

Piste suivante, non mesurée : un `rustx-native` en `dylib` (modèle `bevy/dynamic_linking`). Elle réduirait encore l'édition de liens, au prix d'une `libstd` dynamique en développement.

### Vitesse de la fenêtre en debug (ioser, TipTap)

Le build debug compilait QuickJS, Stylo et Blitz sans optimisation. Une touche coûtait environ 275 ms, un démarrage 2,6 s, une image 4,9 ms.

Le gabarit ajoute maintenant `opt-level = 2` à `[profile.dev.package."*"]`. Le code de l'application reste en debug. Résultats :
- une touche coûte environ 75 ms, un démarrage 0,66 s, une image 0,67 ms ;
- une page modifiée se recompile en 3 à 4 s ;
- le premier build passe de 5 min à 17 min.

Les 75 ms restants viennent de QuickJS, qui interprète le rendu React de la barre d'outils, sans JIT. La plus longue microtâche prend environ 49 ms, la livraison MutationObserver et la mise à jour ProseMirror 5,5 ms. Ce coût est inhérent au choix « JS interprété ».
