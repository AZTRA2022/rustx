# Bounty rustx-view : bugs et mises à jour

Date de début : 2026-12-23. Branche : `rust-pur`.

Ce document suit la chasse aux défauts du moteur `rustx-view`, le moteur
100 % Rust de rustx (Taffy, parley, vello_cpu, winit, sans Blitz, sans Stylo,
sans JavaScript). Les deux objectifs sont :

- au moins **150 bugs** trouvés, rapportés et corrigés ;
- au moins **150 mises à jour** (fonctions manquantes) ajoutées.

Le travail sert trois buts : une performance sans égale, une
interopérabilité qui ne handicape pas (les pages écrites pour le web
s'affichent comme sur le web) et un build presque instantané.

L'ancien bounty `BUGBOUNTY.md` porte sur `dom.js` et le moteur Blitz. Il
reste valable pour ce moteur-là.

## Méthode

Chaque entrée dit comment le défaut a été trouvé :

- **lecture** : relecture du code contre la spécification CSS ou HTML ;
- **Tailwind** : la sortie de Tailwind 4 (couleurs `oklch`, `@property`,
  requêtes `width >= 40rem`) passée dans le moteur ;
- **test** : un test unitaire écrit pour la fonction a échoué ;
- **app** : trouvé en construisant l'explorateur distant ou l'agenda ;
- **mesure** : trouvé par une mesure de temps ou de mémoire.

Chaque correction a un test dans `crates/rustx-view` quand la logique
n'est pas triviale. Statut : **corrigé** ou **ouvert** (avec la raison).

## Bugs

| # | Composant | Bug | Trouvé par | Correction | Statut |
|---|-----------|-----|------------|------------|--------|
| B-001 | css | Une règle avec un combinateur `+` ou `~` était jetée entière, avec ses autres sélecteurs de liste. | lecture | Combinateurs `Adjacent` et `Sibling`, appariés en remontant les frères éléments. | corrigé |
| B-002 | css | `!important` était retiré du texte mais la déclaration gardait sa place : le style en ligne et les règles suivantes la battaient. | lecture | Les déclarations importantes vont dans une liste à part, appliquée après le style en ligne. | corrigé |
| B-003 | css | Un `@media` imbriqué remplaçait la condition du `@media` parent au lieu de s'y ajouter. | lecture | `Media::and` combine les bornes des deux requêtes. | corrigé |
| B-004 | css | `@media print, (max-width: 300px)` était lu comme une seule requête. | lecture | Une liste de requêtes, dont une seule doit s'appliquer. | corrigé |
| B-005 | css | `@media not print` ignorait le `not` : la règle valait pour l'impression seulement. | lecture | Requête niée. | corrigé |
| B-006 | css | La syntaxe d'intervalle de Tailwind 4, `(width >= 40rem)`, n'avait pas de `:`, donc la requête s'appliquait toujours : toutes les variantes `sm:`, `md:` et `lg:` étaient actives dans une fenêtre étroite. | Tailwind | Lecture de `>=`, `<=`, `>`, `<`, dans les deux sens. | corrigé |
| B-007 | css | Les règles `@container` s'appliquaient sans condition. | lecture | Requête mesurée contre la fenêtre (approximation documentée). | corrigé |
| B-008 | css | Les valeurs initiales de `@property` étaient ignorées : `--tw-shadow` et ses voisines restaient indéfinies, et toute ombre ou anneau de Tailwind 4 donnait une valeur invalide. | Tailwind | `Sheet::initial`, posé sur la racine avant les autres règles. | corrigé |
| B-009 | css | `:not(.a.b)` ne gardait que le premier sélecteur simple, et `:not(.a, .b)` seulement `.a`. | lecture | `:not()` prend une liste de sélecteurs complets. | corrigé |
| B-010 | css | `[href^="/docs"]` et les autres opérateurs d'attribut coupaient au `=` : le nom devenait `href^` et la règle ne s'appliquait jamais. | lecture | Opérateurs `^=`, `$=`, `*=`, `~=`, `\|=` et drapeau `i`. | corrigé |
| B-011 | css | Une virgule entre guillemets (`[data-x="a,b"]`) coupait le sélecteur en deux. | lecture | `split_top` saute les chaînes. | corrigé |
| B-012 | css | Une accolade dans une chaîne (`content: "{"`) faussait la fin du bloc et décalait toute la feuille. | lecture | `block` saute les chaînes. | corrigé |
| B-013 | css | `:link` et `:any-link` ne s'appliquaient jamais. | lecture | Équivalent à `[href]`. | corrigé |
| B-014 | style | Les couleurs `oklch()` et `oklab()` n'étaient pas lues. Toute la palette de Tailwind 4 est en `oklch` : aucune couleur Tailwind ne s'affichait. | Tailwind | Conversion Oklab vers sRGB de CSS Color 4. | corrigé |
| B-015 | style | `color-mix()` n'était pas lu : les opacités de Tailwind 4 (`bg-black/50`) n'avaient pas de couleur. | Tailwind | Mélange en sRGB prémultiplié. | corrigé |
| B-016 | style | Seules 22 couleurs nommées étaient connues (`slategray`, `rebeccapurple` et 120 autres étaient invalides). | lecture | Les 148 couleurs nommées de CSS. | corrigé |
| B-017 | style | `inherit`, `initial`, `unset` et `revert` étaient lus comme des valeurs : `font: inherit` sur un bouton (présent dans toutes les remises à zéro) laissait la police du bouton. | lecture | Mots-clés traités avant la valeur, pour les propriétés de texte. | corrigé |
| B-018 | style | Un `padding: 1em` placé avant `font-size` dans la même règle se calculait sur la taille du parent. | lecture | `font-size` et `font` sont lus en premier. | corrigé |
| B-019 | style | Un `line-height` sans unité était converti en pixels puis hérité en pixels : un enfant à police plus grande gardait la hauteur de ligne du parent. | lecture | `LineHeight::Factor` hérite comme facteur ; `Px` comme longueur. | corrigé |
| B-020 | style | `rem` valait toujours 16 px, même quand la racine changeait sa taille de police. | lecture | `ROOT_FONT`, posé par la racine pendant le calcul des styles. | corrigé |
| B-021 | style | `pointer-events: none` n'était pas hérité : les enfants d'une couche décorative prenaient les clics. | lecture | La propriété passe dans les valeurs héritées. | corrigé |
| B-022 | style | Une liste d'ombres ne gardait que la première. Avec Tailwind 4, la première est `0 0 #0000` (transparente) : la vraie ombre n'était jamais dessinée. | Tailwind | Toutes les ombres de la liste, les transparentes retirées. | corrigé |
| B-023 | style | Les ombres `inset` n'étaient pas dessinées. | lecture | Dessinées après le fond, en `BoxShadowKind::Inset`. | corrigé |
| B-024 | style | `border-radius` ne lisait que sa première valeur : `rounded-t-lg` arrondissait les quatre coins. | lecture | Quatre rayons, plus les propriétés par coin. | corrigé |
| B-025 | style | Des rayons plus grands que la boîte n'étaient pas réduits ensemble, comme CSS le demande. | lecture | Facteur de réduction commun. | corrigé |
| B-026 | style | `border-style: dashed` et `dotted` étaient dessinés pleins. | lecture | Traits avec tirets ; points ronds. | corrigé |
| B-027 | style | `bolder` et `lighter` donnaient 700 et 300, sans regarder le parent. | lecture | Table relative de CSS Fonts. | corrigé |
| B-028 | style | `calc((100px - 20px) / 2)` : les parenthèses faisaient échouer le calcul. | test | Groupes calculés récursivement. | corrigé |
| B-029 | style | `white-space: pre` et `<pre>` fusionnaient les espaces et les retours à la ligne. | lecture | Les passages `pre` gardent leur texte. | corrigé |
| B-030 | view | `text-overflow: ellipsis` était lu mais jamais dessiné : le texte était coupé net. | lecture | Ligne recoupée avec « … » au placement. | corrigé |
| B-031 | view | `transform` était ignoré : un dialogue centré par `translate(-50%, -50%)` s'affichait décalé. | lecture | Transformation affine au placement, au dessin et au test de clic. | corrigé |
| B-032 | view | Un clic sur un élément transformé visait sa boîte non transformée. | test | `hit` passe le point par l'inverse de la transformation. | corrigé |
| B-033 | view | `display: contents` créait une boîte. | lecture | Ses enfants sont mis à la place de l'élément. | corrigé |
| B-034 | view | La propriété `order` des éléments flex et grid était ignorée. | lecture | Les enfants sont triés par `order`, de façon stable. | corrigé |
| B-035 | view | Les côtés de bordure de couleurs différentes sortaient des coins arrondis. | lecture | Les bandes sont coupées par la forme arrondie. | corrigé |
| B-036 | view | La couleur du texte était figée dans les mises en page parley : un survol qui ne changeait qu'une couleur refaisait toute la mise en page (Taffy et parley, 80 ms en debug). | mesure | La couleur est lue sur le style au dessin ; `restyle_light` replace seulement les boîtes quand aucune ne change de taille. | corrigé |
| B-037 | tree | Les slots d'éléments retirés sont réutilisés : le focus, le défilement et le survol d'un élément supprimé passaient au nouvel élément du même slot. | lecture | `Tree::freed`, vidé par le moteur à chaque frame. | corrigé |
| B-038 | lib | `<select>` n'avait pas de liste : impossible de choisir une option à la souris. | lecture | Liste dessinée par-dessus la page, souris, molette et clavier. | corrigé |
| B-039 | lib | Un lien `a[href]` ne faisait rien au clic ni sur Entrée. | lecture | Page de l'app par le routeur, navigateur du système pour `http`, `mailto` et `tel`, défilement pour `#id`. | corrigé |
| B-040 | view | `<img>` n'était pas dessiné et prenait 16 × 16 px. | lecture | Décodage PNG et JPEG, taille propre de l'image, `object-fit`, coins arrondis. | corrigé |
| B-041 | view | Les tableaux étaient des blocs : chaque cellule sur sa propre ligne. | lecture | Règles de l'agent utilisateur : `tr` en ligne flex, cellules de même largeur. | corrigé |
| B-042 | view | Un élément `tabindex="-1"` (menu, dialogue) ne prenait pas le focus au clic. | lecture | Focusable au clic, exclu de Tab. | corrigé |
| B-043 | lib | L'ordre des `tabindex` positifs était ignoré. | lecture | Les positifs d'abord, dans leur ordre. | corrigé |
| B-044 | lib | Dans un `textarea`, Haut et Bas faisaient défiler la page au lieu de déplacer le curseur. | lecture | `View::caret_line` avec la géométrie de parley. | corrigé |
| B-045 | lib | L'événement `scroll` allait à l'élément sous le pointeur, pas à la boîte qui défile. | lecture | `scroll_by` rend la boîte qui a bougé. | corrigé |
| B-046 | css | `:focus-visible` valait `:focus` : les anneaux `focus-visible:` de Tailwind s'affichaient au clic, et la navigation au clavier n'avait aucun repère par défaut. | lecture | Focus donné par le clavier suivi dans `State` ; anneau par défaut de l'agent utilisateur. | corrigé |
| B-047 | lib | `prefers-color-scheme` ne suivait pas le thème du système. | lecture | Thème lu à l'ouverture et suivi par `ThemeChanged`. | corrigé |
| B-048 | lib | 20 dessins complets à l'ouverture de la fenêtre (2,3 s de CPU en debug). | mesure | 6 dessins suffisent sous X11 sans compositeur. | corrigé |
| B-049 | lib | `autofocus` était ignoré. | lecture | Le premier élément `autofocus` qui apparaît prend le focus, une fois. | corrigé |
| B-050 | lib | Dans `input type=number`, Haut et Bas ne changeaient pas la valeur. | lecture | Pas de `step`, bornes `min` et `max`. | corrigé |
| B-051 | lib | Une liste `select` restait ouverte quand la fenêtre perdait le focus. | lecture | Fermée au changement de focus de la fenêtre. | corrigé |
| B-052 | style | Un `button` en `display: flex` gardait le centrage de l'agent utilisateur : ses enfants étaient centrés au lieu d'être étirés. | app | Le centrage de l'agent utilisateur suit `text-align` et cède à un `display` de l'auteur. | corrigé |
| B-053 | style | `button` forçait `white-space: nowrap` à tout son contenu : un titre de carte ne passait jamais à la ligne. | app | Retiré, comme dans les navigateurs. | corrigé |
| B-054 | view | Le texte d'une feuille en `overflow: hidden` débordait de sa boîte (événements courts superposés). | app | Le clip de la feuille couvre son propre texte. | corrigé |
| B-055 | view | Le texte d'un `select` était collé en haut de sa boîte. | app | Une boîte flex centrée centre aussi son propre texte. | corrigé |
| B-056 | lib | `autofocus` ne prenait pas le focus si un autre élément l'avait (un dialogue ouvert par un bouton). | app | Focus au montage comme `autoFocus` de React, et retour au précédent quand l'élément disparaît. | corrigé |
| B-057 | lib | Échap retirait le focus : les touches suivantes n'atteignaient plus la page. | app | Échap garde le focus ; la page décide quoi fermer. | corrigé |
| B-058 | compiler | Un JSX placé après une instruction `let` dans un bloc (`if … { let x = …; <div/> }`) n'est pas reconnu comme JSX. | app | `scan.rs` : `;` et `}` terminent une instruction, un `<` qui suit ouvre une balise. Test `tests/scan.rs`. | corrigé |
| B-059 | compiler | Un gestionnaire `onClick` dans un JSX produit par une closure à corps en bloc (`.map(\|h\| { let …; <div onClick/> })`) est pris pour une écriture pendant le rendu. | app | Même cause que B-058 : le JSX en fin de bloc est reconnu, son `onClick` redevient un gestionnaire. Test `tests/scan.rs`. | corrigé |
| B-060 | dom.js | `Node.prototype` n'avait pas d'accesseurs `nodeType`, `parentNode`, ni `Element.prototype.localName` : `aria-hidden` (Radix ≥ 1.2) lève une exception, et aucun Dialog ni Popover ne s'ouvre. | agenda | Accesseurs sur les prototypes, qui lisent la donnée propre du nœud. | corrigé |
| B-061 | blitz-dom | Une valeur écrite par script (`input.value = …`) renvoyait le curseur au début : dans un champ contrôlé par React, « Test User » devenait « est UserT ». | agenda | Curseur en fin de texte après `set_text`, comme dans un navigateur. | corrigé |
| B-062 | dom.js | Les événements de l'hôte portaient `button`, `ctrlKey`… `undefined` quand l'enregistrement les omettait : Radix Select teste `ctrlKey === false` et n'ouvrait jamais. | agenda | Valeurs par défaut booléennes et `button: 0`. | corrigé |
| B-063 | native | La liste d'un Radix Select 2.x est montée mais reste invisible (probablement placée hors écran, voir B-064). | agenda | Cause réelle : trois copies de `@radix-ui/react-focus-scope` 1.3.5 dans `node_modules`, chacune avec sa pile de portées ; le focus rebondissait sans fin entre elles (IME activé/désactivé en boucle) et l'animation d'ouverture restait à `opacity: 0`. Le bundler aliase chaque paquet présent plusieurs fois à la même version vers une seule copie. Puis B-080 et B-081 : la liste s'aligne sur le déclencheur et ne choisit plus l'option sous le pointeur. Tests `bundle.rs`, `tests/layout.rs`, `tests/outside_press.rs` ; vérifié dans l'agenda, qui utilise le Select. | corrigé |
| B-064 | native | `getBoundingClientRect` ignore les `transform` des ancêtres : un popper dans un Dialog centré par `translate(-50%,-50%)` est décalé de la moitié du dialogue. | agenda | `get_client_bounding_rect` compose les `transform` de la chaîne de blocs conteneurs. Test `tests/layout.rs`. | corrigé |
| B-065 | native | Un `onClick` rsx sur un élément dans un Popover lui-même dans un Dialog ne se déclenche pas : le Popover se ferme d'abord. | agenda | Même cause que B-063 (piles de focus en double) ; vérifié dans l'agenda : le bouton du Popover dans le Dialog écrit son état. | corrigé |
| B-066 | blitz | Un conteneur `overflow: auto` ne rogne pas ses descendants en position absolue : les événements de la vue semaine débordaient sous la fenêtre. | agenda | Les enfants hissés d'un contexte d'empilement sont rognés par les ancêtres `overflow` entre eux et la racine. Test `tests/paint.rs`. | corrigé |
| B-067 | compiler | Le bundle n'est pas reconstruit quand un fichier de `node_modules` change (correctif local, mise à jour d'une dépendance sans changer `package.json`). | agenda | esbuild écrit `meta.json` ; le bundle est périmé quand un fichier `node_modules` qu'il a lu est plus récent. Test `bundle.rs`. | corrigé |
| B-068 | compiler | Une entité HTML dans le texte rsx (`&amp;`) est affichée telle quelle. | agenda | Entités nommées et numériques décodées dans le texte et les attributs littéraux. Test `tests/parse.rs`. | corrigé |
| B-069 | native | Un `Button` shadcn `type="submit"` dans un `<form>` rsx ne soumet pas le formulaire. | agenda | `dom.js` : un clic non annulé sur un bouton submit envoie `submit` (avec `submitter`) à son formulaire. Test `tests/outside_press.rs` ; l'agenda enregistre par le vrai submit. | corrigé |
| B-070 | blitz | Un `<span>` de libellé long dans un `<label>` en `flex-col` passe à la ligne en recouvrant le champ suivant. | agenda | Ouvert ; non reproduit dans un cas isolé (largeurs et empilement justes) ; libellé raccourci. | ouvert |
| B-071 | compiler | Un état de page nommé comme une balise (`section`) ou un attribut (`title`) était réécrit en lecture dans le JSX imbriqué d'un `{…}` : `<section.get()>`, puis « expected an attribute name » à une ligne fausse. | remote-files | Le JSX imbriqué est exclu du code analysé, à chaque niveau. Test `tests/names.rs`. | corrigé |
| B-072 | compiler | Un nom de champ égal à un état (`Entry { path: p }`, `Done::Listed { path: at, .. }`) était réécrit en `path.get(): p`. | remote-files | Un nom suivi d'un seul `:` après `{`, `,`, `(` ou `\|` n'est pas une lecture. Test `tests/names.rs`. | corrigé |
| B-073 | compiler | La page importe tous les modules de la crate en glob : une fonction de `main.rs` nommée comme une fonction d'un module (`take_done`, `discovered`) devient ambiguë (E0659). | remote-files | La macro de page importe nommément (`use super::f`) chaque fonction de la racine qui a un homonyme dans un module : le nom explicite l'emporte sur les globs. Test `build.rs` ; noms d'origine rétablis dans remote-files. | corrigé |
| B-074 | compiler | Les numéros de ligne des erreurs de transpilation sont ceux du texte réécrit, pas du fichier `.rsx` : l'erreur de B-071 pointait la colonne 1 d'une autre ligne. | remote-files | Non reproductible depuis B-071 : une erreur volontaire est rapportée à `page.rsx:211:15`, la bonne place. | corrigé |
| B-075 | blitz | Les `<text>` d'un SVG n'héritent pas de la `font-family` CSS : les axes recharts s'affichaient en serif. | remote-files | Le `<svg>` racine reçoit la `font-family` calculée à la sérialisation. Vérifié sur les axes recharts ; prop retirée. | corrigé |
| B-076 | native | Le texte indicatif (`placeholder`) d'un champ hors du dialogue disparaît tant qu'un Dialog Radix est ouvert. | remote-files | Le placeholder est une mise en page parley peinte par Blitz, dans l'ordre de peinture, avec la vraie police ; l'ancienne couche par-dessus (`placeholder.rs`) est supprimée. Tests `tests/paint.rs`. | corrigé |
| B-077 | blitz | Un `<span>` `truncate` à `max-w` dans une colonne flex `items-center` est coupé bien avant sa largeur maximale (« Phot… » pour « Photos »). | remote-files | Ouvert ; non reproduit dans un cas isolé (largeurs et empilement justes) ; le libellé prend toute la largeur (`block w-full`). | ouvert |
| B-078 | compiler | Un `let` local dans un gestionnaire, nommé comme un état de page (`let picked = …`), était réécrit en `let picked.set(…)`, et ses lectures en `picked.get()`. | agenda | Un nom lié par un `let` dans le bloc ou un bloc englobant est un local ; un `let mut` au corps d'un composant reste son état. Test `tests/names.rs`. | corrigé |
| B-079 | compiler | `bound_by_a_let` découpait le texte source au milieu d'un caractère UTF-8 (panique sur une page avec accents). | agenda | Comparaison en octets. Tests `pages`. | corrigé |
| B-080 | native | `offsetTop`, `offsetLeft` et `offsetParent` renvoyaient le rect fenêtre et le parent DOM. | agenda | Lus de `offset_rect` de Blitz (CSSOM). Test `tests/layout.rs`. | corrigé |
| B-081 | blitz | Le `click` allait à l'élément du relâchement, pas à l'ancêtre commun de l'appui et du relâchement (UI Events). | agenda | `click_target`. Test `tests/outside_press.rs`. | corrigé |
| B-082 | os | Les dates de remote-files et l'heure de l'agenda étaient en UTC. | remote-files, agenda | `rustx_os::system::utc_offset_at` (`localtime_r` ; Windows : décalage courant). Test sous `TZ=Europe/Paris`. | corrigé |
| B-083 | native | Le dégât d'une image était un seul rectangle : un changement au centre et un autre dans la barre latérale donnaient leur union, au-delà de 60 % de la fenêtre, donc un repeint complet. | agenda | Jusqu'à 6 parties peintes à part (`changed_parts`), regroupées si l'union gaspille peu. Tests `damage.rs`. | corrigé |
| B-084 | native | Au-delà de 400 commandes changées (une bascule de vue), le dégât était l'union de toutes leurs bornes, y compris des clips quasi infinis : repeint complet. | agenda | Appariement ancré sur les commandes uniques des deux côtés (patience diff), Myers entre les ancres. Test `anchored_pairs_are_equal_and_in_order`. | corrigé |
| B-085 | native | Une couche non appariée comptait les clips de ses couches internes (une couche `isolation` couvre tout le viewport), et une couche refermée ailleurs (un portail après la couche de l'app) rendait toute la fenêtre. | agenda | Une commande est inchangée si elle et toutes les couches autour d'elle sont appariées ; seule une liste déséquilibrée donne la fenêtre. Test aléatoire passé sur 20 000 tours. | corrigé |
| B-086 | remote-files | Chaque visite de Stockage ou d'Activité remontait recharts : 100 ms de JavaScript. | remote-files | Les deux écrans restent montés, invisibles hors de vue ; la dernière lecture reste affichée pendant la nouvelle. 120 ms → 18 à 29 ms. | corrigé |

## Mises à jour

| # | Composant | Mise à jour | Statut |
|---|-----------|-------------|--------|
| U-001 | css | `:nth-child()`, `:nth-last-child()`, `:nth-of-type()`, `:nth-last-of-type()`, avec `odd`, `even` et `An+B`. | fait |
| U-002 | css | `:first-of-type`, `:last-of-type`, `:only-child`. | fait |
| U-003 | css | `:is()`, `:matches()`, `:where()` (poids nul), avec leur spécificité. | fait |
| U-004 | css | `:enabled`, `:required`, `:placeholder-shown`, `:empty`. | fait |
| U-005 | css | Drapeau `i` sur les sélecteurs d'attribut. | fait |
| U-006 | css | Requêtes `hover`, `pointer`, `any-hover`, `prefers-reduced-motion`, `orientation`. | fait |
| U-007 | css | `@scope` lu comme un bloc simple. | fait |
| U-008 | css | Instructions `@import` et `@charset` sautées sans casser la feuille. | fait |
| U-009 | style | `min()`, `max()` et `clamp()`. | fait |
| U-010 | style | `text-shadow`. | fait |
| U-011 | style | `font-variant-numeric: tabular-nums` (fonction OpenType `tnum`). | fait |
| U-012 | style | `accent-color` pour les cases à cocher et les boutons radio. | fait |
| U-013 | style | `outline-offset`. | fait |
| U-014 | style | Propriétés `translate`, `scale` et `rotate` (Tailwind 4). | fait |
| U-015 | style | `transform` : `translate`, `translateX`, `translateY`, `scale`, `scaleX`, `scaleY`, `rotate` (en `deg`, `turn` ou `rad`). | fait |
| U-016 | style | `border-style: double`. | fait |
| U-017 | style | Marges de l'agent utilisateur pour `<pre>`. | fait |
| U-018 | style | `border-top-left-radius` et les trois autres coins. | fait |
| U-019 | view | Coupure des clips et des transformations : un clip garde la transformation de la boîte qui le pose. | fait |
| U-020 | style | `white-space: pre-wrap`, `pre-line` et `break-spaces` gardent les espaces. | fait |
| U-021 | lib | Annuler et rétablir dans les champs (Ctrl+Z, Ctrl+Y, Ctrl+Maj+Z), la frappe continue groupée en une étape. | fait |
| U-022 | lib | Triple clic : toute la valeur du champ. | fait |
| U-023 | lib | Zones de déplacement de fenêtre : `data-drag-region` et `data-tauri-drag-region`. | fait |
| U-024 | lib | Clignotement du curseur à 530 ms, arrêté quand la fenêtre n'a pas le focus. | fait |
| U-025 | view | Images JPEG (zune-jpeg) et PNG (png, déjà dans l'arbre de dépendances par vello_cpu). | fait |
| U-026 | style | `object-fit: fill`, `contain`, `cover`, `scale-down`. | fait |
| U-027 | lib | Clavier du `select` : les flèches changent la valeur, Alt+Bas, Entrée ou Espace ouvrent la liste, Début et Fin dans la liste. | fait |
| U-028 | lib | Molette dans la liste d'un `select` longue. | fait |
| U-029 | view | Une image dont un seul côté est donné garde ses proportions. | fait |
| U-030 | view | `contenteditable` prend le focus. | fait |
| U-031 | lib | Thème du système suivi en direct. | fait |
| U-032 | view | Options désactivées sautées et grisées dans la liste du `select`. | fait |
| U-033 | outillage | `shadcn add` (registre actuel) écrit `import { cn } from "cn"` et installe le paquet npm `cn`, sans rapport avec shadcn : `rustx` devrait réécrire l'import vers l'alias `utils` de `components.json`. | agenda |
| U-034 | moteur | Le moteur hybride (Blitz + QuickJS) reste nécessaire pour les composants React ; `rustx-view` devrait pouvoir héberger un sous-arbre React. | agenda |
| U-035 | outillage | Aucun moyen de piloter une app (clic, frappe, capture) depuis un test : l'agenda a été vérifié avec un script XTest ; un mode « scénario » public avec capture d'image le remplacerait. | agenda |
| U-036 | outillage | Une app ne peut pas nommer sa fenêtre après son chargement : le titre fixe le dossier de données, donc deux copies de l'explorateur sur une même machine ont deux fenêtres « Fichiers » indiscernables. | remote-files |
| U-037 | compiler | Paquets npm présents plusieurs fois à la même version regroupés en une copie dans le bundle (moins de code, un seul état de module). | fait |
| U-038 | compiler | `examples/rsx_check.rs` affiche le Rust produit. | fait |
| U-039 | agenda | Type et Durée sont des Select shadcn, à la place de la liste maison ; Save est un vrai bouton submit. | fait |
| U-040 | remote-files | Icônes lucide dessinées en SVG natif (`icon`) au lieu de composants React : 2 à 3 ms de JavaScript chacune, l'écran Fichiers passe de 133 à 63-75 ms. | fait |
| U-041 | apps | `parallel-paint` activé dans l'agenda et l'explorateur : repeint complet de 21 à 17 ms. | fait |
| U-042 | compiler | Un composant React coûte 2 à 3 ms par instance dans QuickJS : le compilateur devrait dessiner en SVG natif les icônes d'une bibliothèque d'icônes (lucide) au lieu de les monter dans React. | remote-files |
