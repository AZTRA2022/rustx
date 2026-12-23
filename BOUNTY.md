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
