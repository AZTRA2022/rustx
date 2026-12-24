[note]
- utilises obligatoirement tes skills aidd-dev et ou ponytail.
- c'est ton advisor qui doit orienter les corrections et debugger le code puis te passer la redaction.
- n'appliques que les correctifs fournis par ton advisor 
[bugs]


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
- [moyen] Un `let mut` de page est partagé par nom dans toute l'application.
  - Repro: `let mut query` dans `app/search/page.rsx` et dans `app/notes/page.rsx`: les deux pages lisent et écrivent la même valeur.
  - Effet: deux pages sans rapport se marchent dessus en silence. Contournement: préfixer (`sr_*`, `flag_*`).
- [moyen] `.get(` est lu comme une écriture dès qu'une méthode `get(&mut self)` existe sur un type.
  - Effet: erreur d'écriture pendant le rendu pour une simple lecture. Contournement: renommer `Cache::get` en `lookup`, `Maps::get` en `mapping`.
- [moyen] `match … { Ok(p) if cond || dash_present => … }` est lu comme une écriture de `dash_present` pendant le rendu. Même erreur avec `match if dash_present {…} else {…} {`.
  - Contournement: un `let` avant le `return`.
- [moyen] Une liste dynamique suivie d'un frère statique dans le même parent s'affiche après ce frère.
  - Contournement: mettre la liste dans son propre `div`.
