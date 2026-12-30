[note]
- utilises obligatoirement tes skills aidd-dev et ou ponytail.
- c'est ton advisor qui doit orienter les corrections et debugger le code puis te passer la redaction.
- n'appliques que les correctifs fournis par ton advisor 
[bugs]

** trouvés pendant UPGRADE (scripts headless des apps, 2026-12-29) **
- [corrigé 93f47a0] nemo-design: après `click [aria-label=Play]`, `count [aria-label=Pause] 1` échoue au hasard (pris d'abord pour un bug de sélecteur Blitz).
  - Cause: `new AudioContext()` construisait la base HRTF de web-audio-api en 15–19 s dans un build debug (hrtf, rubato, rustfft à opt-level 0); la lecture, réglée sur l'horloge, avait fini avant la première image et le bouton redevenait Play. Ces crates sont compilées en opt-level 3 en dev (0,5 s); les apps créées par `rustx new` optimisent déjà toutes leurs dépendances.
- [corrigé] Headless: `click` / `type` sur un élément sous la ligne de flottaison ne fait rien, même après `scroll_into_view`.
  - Repro: `apps/hybrid` à sa taille 900×640, `click #add` laisse le compteur à 0; avec `RUSTX_HEADLESS_SIZE=1400x1400` ça marche. Le script hybrid saute ces deux étapes.
  - Cause: le clic donnait à Blitz `page_x/page_y` = coordonnées fenêtre, sans le défilement du viewport; le hit-test tombait 411 px plus haut. Corrigé (page = client + scroll, comme blitz-shell); hybrid clique `#add` et tape dans `#titre` à 900×640.
- [corrigé 740534d] Headless: un `click` sur une case à cocher n'atteint pas `onChange` (multitask-hub: le compteur « done » reste à 2).
  - Cause: Blitz n'émet que `input` au basculement d'une case/radio, jamais `change` — bug du moteur natif, pas seulement du headless. Le collecteur d'événements émet maintenant aussi `change`.
- [corrigé] Moteur natif: GLTFLoader (three.js) ne charge pas une texture depuis une URL `blob:` — `THREE.GLTFLoader: Couldn't load texture blob:rustx://app/…` (nemo-design; le test de scénario n'atteint jamais `done`).
  - [corrigé] Causes: `fetch(blob:)` partait vers l'hôte, `Response.blob()` n'était pas un `Blob`, `createImageBitmap` ne prenait ni `Blob` ni options, et Blitz ne chargeait pas un `<img>` hors du document (`new Image()`). Le `monkey` de nemo-design dépasse maintenant cette étape; il bute ensuite sur une tâche JS interrompue par le chien de garde de 10 s (en debug, machine chargée) — en cours d'analyse.
- [corrigé] Headless: `rustx::secret::store` n'est pas refusé en headless (appelle `secret-tool` sous Linux; vault-storage pendant `monkey`).
  - En headless, `rustx::secret` garde les secrets en mémoire pour la durée du run (store/fetch/forget marchent, le trousseau de l'utilisateur n'est jamais lu ni écrit; vérifié: aucun `exec` de `secret-tool`).
- [corrigé 28cd908] Headless: un sélecteur avec des guillemets (`input[placeholder='…']`) est refusé: « `input[placeholder=` is not a selector ».
  - Cause: l'étape coupait au premier `'`, même entre `[...]`.
- [corrigé] Headless: `click` sur un `<tr>` échoue avec « is not visible (0 x 0) »; cliquer son `<td>` marche.
  - Blitz ne donne pas de boîte à la ligne; `click` prend la boîte autour de ses enfants. agent-manager clique la ligne elle-même.


** trouvés en construisant l'app `silo` (rustx-app 0.5, Windows) **
Reproductions et preuves: projet `C:\Users\aztra\projects\silo`, pages générées dans `target\rustx-pages\`.

- [urgent] Un rappel (callback) à plusieurs arguments ne reçoit que le premier.
  - Repro: `<LevelInterior3D onAction={move |kind: rustx::Value, id: rustx::Value| …} />`; le code généré n'appelle la closure qu'avec `Callback::nth(__arguments, 0)`.
  - Effet: le deuxième argument n'est jamais passé. Contournement dans silo: un seul argument texte (`onCommand("DOOR 1900")`).
  - Vu aussi: la doc (`javascript-libraries/your-own-components`) dit que « a callback with several arguments receives all of them ».
- [urgent] `onInput` / `onClick` sur une balise capitalisée (composant shadcn, ex. `<Input>`) reçoit une `Value`, pas un `Event`.
  - Repro: `<Input onInput={move |event| store.query = event.value} />` donne `type annotations needed`; avec `|event: rustx::rustx_dom::Event|` donne `expected Event, found Value` (code généré: `__called(rustx_dom::Callback::nth(__arguments, 0usize))`).
  - Effet: impossible de lire la valeur d'un `<Input>` shadcn; contournement: balise `<input>` minuscule avec les mêmes classes. Même symptôme que la première ligne des urgents (TextArea).
  - Vu aussi: `rustx::Event` n'existe pas (`cannot find type Event in crate rustx`), le type est `rustx::rustx_dom::Event`; il n'est pas ré-exporté à la racine alors que la doc le décrit.
- [urgent] `cargo build` ne reconstruit pas toujours les fichiers `components/*.tsx` modifiés.
  - Repro: modifier `components/Silo3D.tsx` seul, `cargo build`, relancer: l'ancien comportement reste. Il faut modifier la date (`touch`) du TSX et d'une page `.rsx` pour forcer le bundle.
  - Effet: un binaire release peut embarquer d'anciens composants sans erreur ni avertissement.
- [moyen] `let x = store.methode();` échoue quand la méthode prend `&mut self`.
  - Repro: état global `let mut store: Store = Store::new();`; `let outcome = store.exec();` est réécrit en `let __r = store.get(); let outcome = __r.exec();` puis `error[E0596]: cannot borrow __r as mutable`.
  - manque bon nombre des features NextJs like.
  - Effet: une méthode mutante qui retourne une valeur ne peut pas être utilisée dans un `let`; contournement: écrire le résultat dans un champ puis le relire.
  - Lié: chaque lecture `store.champ` appelle `store.get()` qui CLONE tout le `Store` (`State<T>::get(&self) -> T`). Une page qui lit 150 fois un champ clone 150 fois l'état entier: perte de caractères dans un `<input>` contrôlé quand l'état est gros (version debug). Piste: lecture par référence ou projection de champ.
- [moyen] Un `<input value={…}>` contrôlé perd des caractères pendant un rendu long.
  - Repro: page lourde (144 lignes + tick d'état à 2 Hz), saisie à ~70 ms par caractère en build debug: « fail power GEN-A » devient « raA ». En release à 150 ms par caractère: correct.
  - Cause probable: le rendu réécrit la propriété `value` avec une valeur d'état en retard sur le DOM. Piste: ne pas écraser `value` si le DOM a avancé (ou mode non contrôlé).
- [moyen] Un nom de variable locale `clock` est ambigu dans une page (`error[E0659]: clock is ambiguous`, « multiple glob imports »).
  - Effet: les pages ouvrent sur la portée de l'application et `use rustx::*`; un nom commun entre en collision sans message utile.
- [mineur] `Ctrl+0` n'atteint pas le gestionnaire `onKeyDown` de la page (probablement consommé par WebView2 comme remise à zéro du zoom). À documenter ou à désactiver côté fenêtre.
- [mineur] Un `rustx dev`/`cargo build` ne prévient pas quand un `.rsx` écrit en UTF-8 est relu en ANSI par un outil externe; non lié au framework, mais les caractères non ASCII (`·`, `▸`) sont corrompus silencieusement si le fichier passe par `Get-Content`/`Set-Content` Windows PowerShell 5.1.

** Statut des bugs `silo` (branche `fix/state-and-callbacks`, rien de commité) **
Chaque ligne a un test qui échouait avant ou une mesure; `silo` se compile contre le workspace par `[patch.crates-io]`.

- [corrigé] Callback à plusieurs arguments: la cause n'était pas le nombre de paramètres mais la FORME. Un gestionnaire qui écrit un état arrive à l'émetteur enveloppé (`{ let store = store.clone(); move |a, b| … }`); lu depuis le début ce n'était pas une closure, donc compté comme un argument et jamais annoté. `emit.rs`: `closure_head`. Test: `a_handler_that_writes_state_still_gets_all_its_arguments_and_its_event`. Une closure qui n'écrit aucun état marchait déjà (tests existants).
- [corrigé] `<Input onInput={move |event| …}>` (balise capitalisée): un nom d'évènement du DOM (`onInput`, `onClick`, `onKeyDown`…) donne un `Event` même sur un composant, sauf si le premier paramètre porte un type écrit (`|v: rustx::Value|` l'emporte); `onValueChange` reste une `Value`. `Event::from_value` accepte une chaîne, un nombre ou un booléen (ils deviennent `value`), donc rien n'est refusé. `rustx::Event` est ré-exporté à la racine. Tests dans `foreign.rs`. À noter: ce changement a renversé un test qui disait le contraire (`an_unannotated_component_prop_stays_a_value`), décision délibérée.
- [corrigé] Lire un champ copiait tout l'état. `store.champ` devient `store.with(|__s| __s.champ.clone())`; `store.methode()` garde `store.get().methode()`. Un état struct est `Clone` (il fallait pour `get`), donc ses champs aussi. `rewrite.rs`: `field_path_end`, `final_read`; le `let x = store.champ.méthode()` lie le CHAMP cloné et non plus l'état entier. Tests: `reading_a_field_of_a_page_value_copies_the_field_and_not_the_whole_value`, `a_method_called_on_a_page_value_still_reads_the_whole_value`. Non mesuré: le gain en temps (le test vérifie le texte généré, pas le nombre de clones).
- [corrigé] Un `components/*.tsx` modifié seul ne relançait pas le bundle: la macro ne nommait (par `include_bytes!`) que les `.rsx`. Elle nomme maintenant les `ts/tsx/js/jsx/mjs/css` de `components/` et `lib/`. Vérifié: après édition d'un seul `.tsx`, `cargo build` recompile `silo` (avant: rien). Pas de test automatisé.
- [ouvert, volontairement, confirmé le 2026-12-22] `let x = store.methode_mutante();` (E0596). Écrire `let mut __r = store.get()` compilerait mais la mutation serait perdue sur la copie, ce qui est pire que l'erreur. Pas de correction sûre sans connaître `&self`/`&mut self` (le compilateur ne voit pas le type). Contournement inchangé: écrire le résultat dans un champ.
- [corrigé] Saisie qui perd des caractères: déjà couvert par le numéro d'entrée renvoyé avec chaque `value` (`sp` + `ack`, `crates/rustx-webview/assets/interpreter.js:234`, `crates/rustx-native/src/apply.rs:518`); test webview `a_burst_of_typing_faster_than_the_round_trip_loses_no_keystroke`. Vérifié en natif le 2026-12-22: page de 400 lignes qui affiche l'état, build debug, `type #q 'fail power GEN-A'` donne le texte entier.
- [corrigé] `clock` ambigu: reproduit en Rust pur (deux modules ouverts par glob qui exportent `fn clock`, puis `let clock = …` donne E0659). La macro lit les `pub fn` de chaque module ouvert (`build::functions_in_several`) et, pour un nom exporté par plusieurs, met dans le module des pages une `fn` du même nom qui masque les deux globs: `let clock = …` redevient une liaison; un appel `clock()` échoue sur `argument #1 of type clock_is_in_sim_and_ui_write_its_module_path is missing`. Test `a_public_function_in_two_modules_is_found_and_a_private_one_is_not`; vérifié sur une copie de `apps/counter`.
- [vérifié par lecture] `Ctrl+0` (WebView2): wry 0.57 désactive le zoom clavier par défaut (`zoom_hotkeys_enabled: false`, `webview2/mod.rs:684`); non testé sous Windows. En natif, l'évènement atteint la page.
- [corrigé] Message pour un fichier `.rsx` qui n'est pas en UTF-8: `page.rsx:79:7: byte 0xE9 is not UTF-8: this file was saved in another encoding (Windows-1252, say). Save it as UTF-8.` (avant: `page.rsx:1:1: stream did not contain valid UTF-8`). `build.rs`: `read`. Un fichier relu en ANSI puis réécrit en UTF-8 (« Â· ») reste valide et n'est pas détectable sans faux positifs.

** trouvés en construisant le jeu `dernier-souffle` (rustx-app 0.5.2, Windows) **
Noté le 2026-11-27, non corrigé.

- [corrigé] Les assets de toutes les applications sont décompressés dans le même dossier `%LOCALAPPDATA%\rustx\rustx-app\assets` au lieu de `…\rustx\<titre>\assets` (promis par le commentaire de `crates/rustx/src/lib.rs:361`).
  - Cause (lue dans le code): `lib.rs:950-954` évalue les arguments de `window::declare`, dont `.or_else(default_icon)` (ou `resolved_asset` si `Config::icon` est donné), AVANT que le nom soit déclaré. Ceux-ci appellent `assets_dir()`; `unpacking_directory` (`lib.rs:429`) lit alors un nom vide, retombe sur `rustx-app`, et `ASSETS_DIR` garde ce chemin pour toute la vie du processus.
  - Preuve: `%LOCALAPPDATA%\rustx\` ne contient que `rustx-app`; son sous-dossier `assets` contient les fichiers du jeu (`map\`, `ground\`, `rustx-bundle.js`).
  - Concerne: les applications sans dossier `assets\` à côté de l'exécutable (celui-là passe avant).
  - Effet: chaque application réécrit les fichiers de la précédente; les fichiers périmés ne sont jamais supprimés; une page qui obtient ce dossier par `rustx::files::url` peut lire les assets des autres applications. Déduit du code, non reproduit: deux applications ouvertes ensemble pourraient charger le `rustx-bundle.js` ou l'`index.html` de l'autre.
  - Piste: déclarer `about` d'abord (`declare(None, about.clone())`), puis résoudre l'icône et redéclarer; ou passer le titre à `unpacking_directory`. Test attendu: deux titres donnent deux dossiers.
  - Contournement: livrer `assets\` à côté de l'exécutable.
  - Correctif: `App::new` déclare `about` (donc le nom) avant de résoudre l'icône (`crates/rustx/src/lib.rs`). Test `two_titles_unpack_into_two_folders`.

** trouvés en installant TipTap Simple Editor dans `ioser` (rustx-app 0.6.1, feature `native`, Linux) **
Repro: `/home/aztra/Codes/ioser`, `npx @tiptap/cli@latest add simple-editor`, `<SimpleEditor />` dans `app/page.rsx`, puis `rustx build`. Aucun contournement appliqué : la fenêtre ne s'ouvre pas, le build échoue avant.

- [corrigé] Les imports `.scss` d'un composant font échouer le build.
  - Repro: les fichiers TipTap importent leurs styles (`import "./link-popover.scss"`, 28 imports au total); `rustx build` répond `error: esbuild refused this application's libraries:` puis `No loader is configured for ".scss" files: components/tiptap-ui/link-popover/link-popover.scss`.
  - Cause: `run_esbuild` (`crates/rustx-compiler/src/bundle.rs:806`) ne déclare de loader que pour les polices et les images; aucune étape ne compile le SCSS (le paquet `sass` est pourtant installé par la CLI TipTap dans `node_modules`).
  - Effet: aucune bibliothèque qui livre du SCSS (TipTap UI, une partie de l'écosystème shadcn) ne peut être utilisée.
  - Correctif: quand `node_modules/sass` est installé, `run_esbuild` passe par l'API JavaScript d'esbuild avec un plugin Sass (`ESBUILD_WITH_SASS`, écrit dans `.rustx/esbuild-sass.cjs`); sinon l'erreur d'esbuild se termine par « run `npm install -D sass` ». Test: `a_stylesheet_in_sass_goes_through_the_applications_sass`.
- [documenté] Les styles globaux d'un template ne trouvent pas la feuille principale de rustx.
  - Repro: la CLI TipTap avertit `Main CSS file not found at /home/aztra/Codes/ioser/index.css` et demande d'ajouter `@import './styles/_variables.scss';` et `@import './styles/_keyframe-animations.scss';` à la feuille principale.
  - Effet: la feuille de rustx est `assets/tailwind.css`, que les CLI d'écosystème ne détectent pas.
  - Constat: les deux fichiers de TipTap sont du CSS pur malgré l'extension; `@import "../styles/_variables.scss";` et `@import "../styles/_keyframe-animations.scss";` ajoutés à `assets/tailwind.css` passent par Tailwind sans changement de rustx. La détection d'`index.css` est du côté de la CLI TipTap.
- [corrigé en partie] L'échec d'esbuild est rapporté sur `#[rustx::main]` (`src/main.rs:11`) avec seulement 6 erreurs sur 28 (`6 of 28 errors shown`).
  - Effet: l'erreur pointe la macro et non le composant fautif; les 22 autres imports refusés ne sont pas listés. Piste: passer `--log-limit=0` à esbuild.
  - Correctif: `--log-limit=0` (et `logLimit: 0` sur le chemin Sass): toutes les erreurs sont listées. L'erreur reste attribuée à `#[rustx::main]`, qui est la macro qui lance le build.
- [mesuré] Performances (build release, Linux, headless, 900x640): premier frame et sortie en 0,56 s, RSS 64 Mo; avec 60 frames de bench, 1,40 s et 94 Mo; frame médiane 0,57 ms (script, style et layout 0,07 ms; peinture 0,50 ms), pire 12,71 ms. Le rendu de la page correspond au template. Bundle: 3,3 Mo de JS, 93 Ko de CSS de bibliothèques.
- [corrigé] On ne peut pas écrire dans l'éditeur: le moteur natif n'implémente pas l'édition `contenteditable`.
  - Repro: `RUSTX_HEADLESS="type .ProseMirror 'Bonjour'; expect .ProseMirror 'Bonjour'" ./target/release/ioser` donne `console.error: TypeError: not a function` dans `updateState` puis `dispatchTransaction`, au premier caractère.
  - Cause immédiate: `getSelection` est un objet fixe (`crates/rustx-native/js/dom.js:3164`) sans `collapse`, `extend`, `modify`, `setBaseAndExtent`, ni ancre et foyer; ProseMirror appelle `domSelection().collapse(...)` puis `modify(...)`.
  - Causes de fond: `MutationObserver` ne rapporte rien (`observe() {}`); aucune insertion de texte par le moteur dans un élément `contenteditable` (aucune occurrence dans `rustx-native` ni dans `vendor/blitz-*`); pas de `caretPositionFromPoint`, ni de caret peint hors `<input>`/`<textarea>`. ProseMirror laisse le navigateur insérer le texte puis lit les mutations et la sélection: sans ces quatre pièces, aucune frappe n'arrive au document.
  - Effet: TipTap, ProseMirror, Lexical, Slate et tout éditeur riche s'affichent, mais restent en lecture seule. Un clic sur les boutons de la barre (ex. `button[aria-label='Bold']`) passe.
  - Correctif (`crates/rustx-native/js/dom.js`, `src/js.rs`, `vendor/blitz-dom/src/document.rs`): `Selection` et `Range` complets (points, comparaison, `collapse`/`extend`/`modify`/`setBaseAndExtent`, rectangles lus dans la mise en page Parley); `MutationObserver` réel (childList, attributes, characterData, subtree, oldValue, livré en microtâche); `compareDocumentPosition` exact; `caretPositionFromPoint`/`caretRangeFromPoint`; `isContentEditable`; `CharacterData.insertData/deleteData/replaceData`, `Text.splitText`. Actions par défaut dans un hôte d'édition quand la page ne les empêche pas: frappe, Retour arrière, Suppr, Entrée, flèches (caractère, mot, ligne), Début/Fin, Ctrl+A/C/X/V, clic qui place le curseur, glisser qui sélectionne (sélection native de Blitz relue au relâchement), avec `beforeinput` puis `input`. Le curseur est dessiné par-dessus la page; la sélection étendue par le surlignage natif de Blitz. Nouvelles fonctions hôte: `caretAt`, `caretRect`, `textSelection`, `select`.
  - Vérifié dans `ioser` (headless, debug): frappe, Entrée (nouveau paragraphe), Retour arrière, flèche gauche, bouton Gras puis frappe (un `<strong>` de plus). Tests `tests/editing.rs`. Non vérifié: IME/composition, sélection au clavier sur plusieurs lignes dans une vraie fenêtre, texte bidirectionnel.

** trouvés en construisant l'app `mnemo` (rustx-app 0.7.2, Linux) **
Projet `~/Codes/rustx-apps/mnemo`, branche `feat/mnemo-300-features`.

- [moyen] Deux fonctions ou types publics de même nom dans deux modules racine ne compilent pas.
  - Repro: `pub fn seconds_now()` dans `src/a.rs` et dans `src/b.rs`, puis `#[rustx::main]`.
  - Cause: la macro importe par nom tous les items publics des modules racine dans les pages.
  - Effet: erreur d'import ambigu sans dire que la macro en est la source. Contournement dans mnemo: renommer (`links_seen`, `stats_board`, `PrivacyMask`, ...).
  - [examiné, 2026-12-29] Les fonctions sont déjà couvertes (`functions_in_several`: un appel nomme les modules). Pour les types, un alias masquant a été essayé puis retiré: `fn F(m: Mask)` compilait alors en silence, et l'erreur n'arrivait qu'à l'appel, moins claire. Sans alias, rustc dit `E0659: Mask is ambiguous … multiple glob imports` et montre les deux candidats. Reste à faire: un message de la macro qui dise que ces imports viennent de `#[rustx::main]` (pas fait).
- [moyen] Un `let mut` de page est partagé par nom dans toute l'application.
  - Repro: `let mut query` dans `app/search/page.rsx` et dans `app/notes/page.rsx`: les deux pages lisent et écrivent la même valeur.
  - Effet: deux pages sans rapport se marchent dessus en silence. Contournement: préfixer (`sr_*`, `flag_*`).
- [corrigé, 2026-12-29] `.get(` est lu comme une écriture dès qu'une méthode `get(&mut self)` existe sur un type.
  - Effet: erreur d'écriture pendant le rendu pour une simple lecture. Contournement: renommer `Cache::get` en `lookup`, `Maps::get` en `mapping`.
  - Correctif (`build.rs`, `STANDARD_READS`): les méthodes de lecture des collections std (`get`, `contains_key`, `len`, `iter`…) comptent comme `&self`. Un appel à son propre `get(&mut self)` sur une valeur de page donne alors E0596 de rustc (pas d'erreur silencieuse). Test `a_get_that_takes_mut_self_does_not_make_every_get_a_write`. Commit 2a29cda.
- [corrigé, 2026-12-29] `match … { Ok(p) if cond || dash_present => … }` est lu comme une écriture de `dash_present` pendant le rendu. Même erreur avec `match if dash_present {…} else {…} {`.
  - Contournement: un `let` avant le `return`.
  - Cause: le `=` de `=>` était lu comme une affectation (`promote.rs`, `mutations_in` et `assigns_through_path`). La seconde forme passait déjà sur `main`. Test `a_page_value_at_the_end_of_a_match_guard_is_read_not_written`. Commit 2a29cda.
- [corrigé, 2026-12-29] Une liste dynamique suivie d'un frère statique dans le même parent s'affiche après ce frère.
  - Contournement: mettre la liste dans son propre `div`.
  - Cause: `place` (`crates/rustx-runtime/src/render.rs`) cherchait le nœud suivant seulement dans le fragment de la liste; un nouveau dernier élément était ajouté à la fin de l'élément. Il remonte maintenant hors des fragments (`following`). Vérifié en headless: page `<ul>{liste}<li>static</li></ul>`, clic qui ajoute un élément: ordre correct après correctif, faux avant. Test unitaire `a_new_last_item_of_a_list_goes_before_the_sibling_that_follows_the_list`. Commit b55d314.


** trouvés en augmentant le code de glass-notes **
[corrigé, 2026-12-29] Cause réelle: `skip_braces` (`crates/rustx-compiler/src/scan.rs`) ne sautait pas les commentaires: `// }` dans un gestionnaire fermait l'attribut, puis « unclosed tag ». Les commentaires de bloc s'imbriquent maintenant comme en Rust. Les formes du rapport (blocs, closures imbriquées, `match`, plusieurs gestionnaires, chaînes, chaînes brutes, commentaires, accolades fermantes en marge) ont un test qui relit le Rust émis avec `syn` (`handlers_with_blocks_closures_matches_strings_and_comments_stay_one_expression`). Vérifié en compilant une page avec toutes ces formes (`cargo check -p counter`). Commit aff1eb0. Le passage complet à `syn` n'a pas été fait: le scanner lexical suffit une fois les commentaires gérés.
[ajouté, 2026-12-29] Fenêtre translucide sans CSS: `Config::tint(r, g, b, alpha)` et `Config::corner_radius(px)` sont peints par le moteur; une fenêtre `transparent()` force `html`/`body` transparents. Commit 60f937b.
Projet sur mon autre PC. Voici un rapport.
# RustX Compiler: Fix RSX Event Handler Parsing and Code Generation

You are working directly inside the RustX repository.

Repository: https://github.com/AZTRA2022/rustx

## Problem

RustX currently generates invalid Rust code when RSX elements contain certain event-handler props, particularly:

- `onClick`
- `onInput`
- `onChange`
- `onMouseDown`
- Other event handlers accepting Rust closures.

Example:

```rust
let mut note = String::new();

fn Page() -> Element {
    return <div>
        <input
            value={note.clone()}
            onInput={move |event| {
                note = event.value;
            }}
        />

        <button onClick={move |_| {
            note = "Updated".to_string();

            if note.is_empty() {
                note = "Empty".to_string();
            }
        }}>
            "Update"
        </button>
    </div>;
}
```

The compiler generates Rust code containing event handlers, but some combinations of closures and nested blocks result in malformed generated Rust.

One observed generated fragment is:

```rust
.handler("onInput", rustx_dom::Handler::new(move |event| {
    note = event.value;
})).build())
```

The Rust compiler subsequently reports:

```text
error: unexpected closing delimiter: `}`
```

The issue appears to involve interactions between RSX expression parsing, event-handler closures and delimiter tracking.

## Objective

Identify and fix the actual root cause inside `rustx-compiler`.

Do not modify the application code to work around the compiler defect.

Preserve the existing RustX syntax and public API.

## Phase 1: Investigate the compiler

1. Inspect the complete architecture of `rustx-compiler`.
2. Identify:
   - The RSX lexer.
   - The parser responsible for tags and attributes.
   - The parser responsible for `{...}` expressions.
   - The internal AST representation of attributes.
   - The Rust code-generation pipeline.
   - The specific implementation responsible for event-handler generation.
3. Trace how this expression:

```rust
onClick={move |_| {
    if condition {
        action();
    }
}}
```

travels from source text to generated Rust.

4. Determine whether the defect originates in:
   - Lexical analysis.
   - Brace/delimiter tracking.
   - Expression extraction.
   - Attribute classification.
   - AST construction.
   - Code generation.
   - Source-position preservation.

Do not assume that the generator is responsible before tracing the complete pipeline.

## Phase 2: Implement a robust solution

Prefer a token-aware parsing strategy.

Consider using the existing dependencies before introducing new ones.

If compatible with the current architecture, use `syn` to parse Rust expressions:

- `syn::Expr`
- `syn::ExprClosure`
- `syn::Block`

Use `proc_macro2::TokenStream` and `quote` for safe Rust code generation where appropriate.

Important architectural requirements:

1. RSX delimiters must be distinguished from delimiters belonging to embedded Rust expressions.
2. Nested closures must work.
3. Nested `if`, `match`, loops and blocks must work.
4. Strings containing `{` or `}` must not affect delimiter tracking.
5. Rust comments and raw strings must be handled correctly.
6. Event handlers must remain distinct from ordinary HTML attributes.
7. The generated Rust must preserve the original closure semantics.
8. Source-position mapping must remain accurate.
9. Existing RSX syntax and generated DOM behavior must remain compatible.

Do not implement a simplistic brace counter that ignores Rust lexical rules.

Do not rewrite the entire compiler unless the investigation demonstrates that its architecture requires it.

## Phase 3: Regression tests

Add tests covering at least:

### Basic handlers

```rust
<button onClick={move |_| count += 1} />
```

```rust
<input onInput={move |event| note = event.value} />
```

### Nested blocks

```rust
<button onClick={move |_| {
    if condition {
        action();
    }
}} />
```

### Nested closures

```rust
<button onClick={move |_| {
    items.iter().for_each(|item| {
        process(item);
    });
}} />
```

### Match expressions

```rust
<button onClick={move |_| {
    match state {
        0 => first(),
        1 => second(),
        _ => fallback(),
    }
}} />
```

### Multiple event handlers

```rust
<input
    onInput={move |event| value = event.value}
    onChange={move |_| validate()}
    onKeyDown={move |event| handle_key(event)}
/>
```

### Strings and comments

Include strings containing braces, raw strings, nested comments and closures containing comments.

### Mixed RSX and Rust

Test event handlers alongside:
- Conditional attributes.
- Dynamic style expressions.
- Component props.
- Nested RSX components.
- SVG elements.
- Ordinary Rust expressions.

## Phase 4: Validation

For every regression test:

1. Compile the `.rsx` input.
2. Inspect the generated Rust.
3. Parse the generated Rust with `syn::parse_file`.
4. Verify delimiter balance.
5. Compile representative generated applications.
6. Verify that existing compiler tests still pass.

Do not rely exclusively on string comparisons. A syntactically valid generated Rust file is essential.

Also verify that event handlers execute correctly at runtime, rather than merely producing valid Rust syntax.

## Phase 5: Deliverables

At completion, provide:

1. Root cause, with exact file names and function names.
2. Explanation of why the previous parser failed.
3. Files modified and architectural changes.
4. Regression tests added.
5. Commands executed and their results.
6. Any remaining limitations.

## Constraints

- Do not break the existing `.rsx` syntax.
- Do not rename public APIs.
- Do not introduce a workaround requiring users to rewrite closures.
- Avoid unnecessary dependencies.
- Preserve source mapping for RustX LSP.
- Keep the compiler lightweight.
- Avoid unrelated refactoring.

The goal is to make RustX correctly support ordinary Rust closures inside RSX props, not merely to fix the specific Notes application.