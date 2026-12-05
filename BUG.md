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
- [ouvert, volontairement] `let x = store.methode_mutante();` (E0596). Écrire `let mut __r = store.get()` compilerait mais la mutation serait perdue sur la copie, ce qui est pire que l'erreur. Pas de correction sûre sans connaître `&self`/`&mut self` (le compilateur ne voit pas le type). Contournement inchangé: écrire le résultat dans un champ.
- [non traités] saisie qui perd des caractères en debug, `clock` ambigu, `Ctrl+0`, UTF-8/ANSI.

** trouvés en construisant le jeu `dernier-souffle` (rustx-app 0.5.2, Windows) **
Noté le 2026-11-27, non corrigé.

- [urgent] Les assets de toutes les applications sont décompressés dans le même dossier `%LOCALAPPDATA%\rustx\rustx-app\assets` au lieu de `…\rustx\<titre>\assets` (promis par le commentaire de `crates/rustx/src/lib.rs:361`).
  - Cause (lue dans le code): `lib.rs:950-954` évalue les arguments de `window::declare`, dont `.or_else(default_icon)` (ou `resolved_asset` si `Config::icon` est donné), AVANT que le nom soit déclaré. Ceux-ci appellent `assets_dir()`; `unpacking_directory` (`lib.rs:429`) lit alors un nom vide, retombe sur `rustx-app`, et `ASSETS_DIR` garde ce chemin pour toute la vie du processus.
  - Preuve: `%LOCALAPPDATA%\rustx\` ne contient que `rustx-app`; son sous-dossier `assets` contient les fichiers du jeu (`map\`, `ground\`, `rustx-bundle.js`).
  - Concerne: les applications sans dossier `assets\` à côté de l'exécutable (celui-là passe avant).
  - Effet: chaque application réécrit les fichiers de la précédente; les fichiers périmés ne sont jamais supprimés; une page qui obtient ce dossier par `rustx::files::url` peut lire les assets des autres applications. Déduit du code, non reproduit: deux applications ouvertes ensemble pourraient charger le `rustx-bundle.js` ou l'`index.html` de l'autre.
  - Piste: déclarer `about` d'abord (`declare(None, about.clone())`), puis résoudre l'icône et redéclarer; ou passer le titre à `unpacking_directory`. Test attendu: deux titres donnent deux dossiers.
  - Contournement: livrer `assets\` à côté de l'exécutable.
