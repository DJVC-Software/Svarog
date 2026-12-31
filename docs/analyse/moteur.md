# Le moteur de l'analyse (SV-436, SV-457, SV-458, SV-459, SV-460, SV-461, SV-462, SV-463, SV-464, SV-480)

Ce que dit l'écran Analyse de Diffusion vient d'un module pur et
déterministe, `crates/review/src/insight/engine/` : il ne lit ni disque ni
réseau, et deux analyses des mêmes posts disent exactement la même chose.
Les posts lui arrivent réduits à leurs **facteurs**
(`crates/review/src/insight/traits.rs`) ; il ne connaît rien d'une niche,
qui n'est pour lui qu'un découpage de plus.

## 1. La performance relative, à âge égal

Chaque post est comparé **à son propre compte et au même âge** : ses
vues à J+7 divisées par la médiane des vues à J+7 des 20 posts précédents
du même compte (au moins 3, sinon pas de comparaison). ×1 est l'ordinaire
du compte ; au-delà de ×1,5 le post **surperforme**, sous ×0,67 il
**sous-performe**. Un compte de 100 000 abonnés n'écrase plus un compte de
2 000, et un post de deux jours ne se mesure plus à un post de deux mois
qui a fini sa carrière (`engine/age.rs`, SV-457). Le taux d'engagement
(réactions, commentaires, partages et enregistrements rapportés aux vues)
est gardé à côté, pour le tableau.

Les vues à J+7 se lisent dans l'histoire des relevés du post
(`fiche-et-histoire.md`), à laquelle s'ajoutent les vues du moment, à
l'instant de l'analyse. Entre deux relevés, `ln V` est une droite en
`ln t` (une loi de puissance, Szabo et Huberman 2010) :

| Âge du post, relevés | Vues à J+7 | À l'écran |
|---|---|---|
| moins de 72 h | aucune : le post n'entre ni dans les constats ni dans les références | « trop récent » |
| relevé avant et après J+7 | interpolées entre les deux relevés qui encadrent J+7 | ×1,4 |
| de 72 h à 7 jours, ou plus relevé depuis | **prévues** (§8, SV-459) ; sans 5 posts terminés sur son réseau, prolongées depuis le dernier relevé par la pente depuis le relevé le plus proche de la moitié de son âge (Pinto et al. 2013), une pente négative comptant pour nulle | ≈×1,4, et le survol dit pourquoi |
| vu pour la première fois après J+7 | ramenées par la pente des deux premiers relevés, ou prises telles quelles s'il n'y en a qu'un | ×1,4, et le survol le dit |

## 2. Les facteurs

| Facteur | Niveaux |
|---|---|
| Jour, heure, créneau | heure de Paris ; tranches de 3 h (« 18–21 h ») ; jour et tranche ensemble |
| Média | vidéo, image, texte (lu dans les médias du post) |
| Longueur du texte | moins de 80, 80 à 300, plus de 300 caractères |
| Hashtags | leur nombre (aucun, 1 à 3, 4 à 7, 8 et plus), et chacun |
| Mots du texte | mots d'au moins 5 lettres, hors mots communs, 30 au plus par post |
| Vidéo publiée depuis Svarog | durée, cadence des coupes, sous-titres, musique, série (SV-435) |
| Étiquettes (SV-438) | accroche, format, ton, appel à l'action, structure, sujet |
| Ouverture du montage (SV-460) | texte, parole (une piste de voix), coupe avant 3 s ; avec ou sans |
| Exports des réseaux (SV-440) | durée moyenne vue, pourcentage moyen vu, a choisi de regarder, vue en entier, revisionnages, nouveaux abonnés, source principale (`exports-reseaux.md`) |
| Rétention relative (SV-460) | pourcentage vu à durée égale, part restée après l'accroche : moins, comme ou plus que d'ordinaire (§12) |

Un post porte un seul niveau de la plupart des facteurs ; les hashtags et
les mots en portent plusieurs, et se comparent alors « avec » contre
« sans ».

## 3. Un écart, et sa preuve

Pour chaque niveau d'un facteur, les posts qui l'ont contre ceux qui ont
un autre niveau du même facteur (ou ne l'ont pas, pour les hashtags et les
mots), d'abord sur tous les réseaux, puis **par réseau** et **par
niche**, enfin **par réseau dans une niche**. Un écart est **testé** dès
qu'il a au moins **5 posts de chaque côté**. Un découpage qui garde
exactement les mêmes posts qu'un découpage déjà testé (un compte seul sur
son réseau, une niche sur un seul réseau) ne refait pas le test : il est
le même écart, compté une fois.

Chaque écart testé porte :

- **l'effet** : le rapport des médianes de performance relative ;
- **ses intervalles à 80 et 95 %** et **P(effet > 1)**, tirés d'un même
  **bootstrap** de 500 rééchantillonnages (`engine/evidence.rs`) : l'écart
  type `σ` de `ln(rapport)` sur les tirages, puis une loi normale centrée
  sur `ln(effet)`. Les intervalles et la probabilité se répondent :
  « solide » veut dire que l'intervalle à 95 % n'englobe pas ×1,
  « probable » que celui à 80 % ne l'englobe pas ;
- **sa p-valeur**, celle du test de permutation des rangs (Mann-Whitney,
  correction de continuité et des ex æquo ; `engine/ranks.rs`) ;
- **l'intervalle de prédiction** : les déciles de performance relative
  des posts qui ont le niveau, ce qu'un post seul fait 8 fois sur 10.

**Pourquoi la p-valeur ne vient pas du bootstrap.** Comptée dans ses
tirages (la part du mauvais côté de ×1, fois deux), elle ne descend pas
sous 2/501 : avec 300 écarts testés, Benjamini-Hochberg demande au plus
petit p ≤ 0,10 / 300, et rien ne passerait jamais. Lue dans la loi normale
du bootstrap, elle est continue mais trop petite dans les queues : sur des
posts tirés sans effet, une fois et demie trop de p < 0,01. Le test des
rangs est un test de permutation dont la loi sous « pas d'effet » est
connue en forme fermée : rien à tirer, juste dans les queues, et
indifférent à la loi des vues. Il teste la même question que la médiane : les posts d'un
niveau font-ils plus, ou moins, que les autres ?

Le bootstrap est **déterministe** : son générateur (`SplitMix64`) est semé
par ce qu'on compare (FNV-1a du découpage, du facteur et du niveau) ; le
test des rangs ne tire rien.

### 3.1 Les fausses découvertes

Tous les écarts effectivement testés, facteurs, niveaux, découpages et
tendances de « Maintenant » (§5) ensemble, s'inscrivent à **un seul
registre** (`engine/fdr.rs`), jugé par **Benjamini-Hochberg à q = 0,10** :
parmi les écarts retenus, on s'attend à au plus un sur dix sorti par
hasard. Le découpage par réseau dans une niche est **hiérarchique** (à la
manière de Yekutieli 2008) : il n'est testé que si le même niveau est
retenu sur le réseau seul ou dans la niche seule, au vu des tests déjà
posés, et ne reste retenu que si l'un de ses parents l'est encore une fois
tous les tests posés.

Un **constat** est un écart que le registre retient, qui s'écarte d'au
moins **15 %** de ×1 (moins ne vaut pas qu'on change sa façon de publier)
et dont le mot est au moins « probable ». Les écarts de 15 % et plus que
le registre ne retient pas, mais dont P dépasse 0,80, sont des **pistes** :
dans le rapport, jamais en suggestion. L'écran dit « N écarts testés, k
retenus ».

Mesuré (`insight/tests/fdr.rs`) : 100 tirages semés de 200 posts sans
aucun effet (quatre comptes, deux réseaux, deux niches, trois facteurs à
trois niveaux, vues log-normales d'écart type 0,8), 6 913 écarts testés en
tout, effets du modèle (§4) compris : **7 tirages sur 100** gardent un
constat ou une tendance, 93 n'en gardent aucun ; aucun ne garde un effet
démêlé. Le seuil du ticket est 90 sur 100.

### 3.2 Les mots

Le mot est fixé par la probabilité que l'effet soit du côté de ×1 où on
l'a vu (`P(effet > 1)` au-dessus de ×1, `P(effet < 1)` en dessous),
jamais improvisé (`engine/verdict.rs`) :

| Mot | P | Où |
|---|---|---|
| piste | ≥ 0,80 | le rapport ; un écart que le registre ne retient pas n'est jamais plus qu'une piste |
| probable | ≥ 0,90 | constats, suggestions |
| solide | ≥ 0,975 | effets démêlés (§4) seulement : un écart décrit facteur par facteur ne dépasse jamais « probable », d'autres facteurs l'expliquent peut-être |

Les phrases disent « va avec », jamais « fait » ou « cause » : « Accroche :
Question — va avec ×1,8 tes vues habituelles · 14 posts contre 11 ».
Chaque constat montre son mot et une barre centrée sur ×1 en échelle log :
un trait épais pour l'intervalle à 80 %, un trait fin pour celui à 95 %,
un point pour l'effet ; jamais une barre pleine partie de zéro. Les
constats sont rangés du plus fort au plus faible.

## 4. Démêler les facteurs (SV-458)

Les écarts du §3 comparent un facteur à la fois. Ils confondent ce qui va
ensemble : si les vidéos courtes sortent presque toujours le soir, l'écart
du soir appartient peut-être à la durée. Et ceux qui passent le filtre
sont, par construction, gonflés (Gelman et Carlin 2014). Un modèle
(`engine/model/`) pèse donc tous les facteurs **ensemble** et rend l'effet
propre de chacun, toutes choses égales par ailleurs, **rétréci** vers ×1
d'autant plus qu'il repose sur peu de posts (ridge, Hoerl et Kennard
1970 ; rétrécissement de Stein, Efron et Morris 1975). C'est lui qui
donne les suggestions et les constats « solides » ; les écarts du §3
restent la description.

### 4.1 Le modèle

Ce qu'il explique : `y = ln(performance relative à J+7)` (§1), bornée à
±ln 20 pour qu'un post ×40 ne fabrique pas à lui seul un effet. Il lui
faut au moins **20 posts** comparables à leur compte. Chaque post est une
ligne de 0 et de 1, une colonne par :

| Colonnes | Pénalité |
|---|---|
| l'ordonnée à l'origine | aucune |
| chaque niveau d'un facteur que portent au moins 5 posts, et 5 qui ne l'ont pas ; **pas de niveau de référence** : les posts à un niveau trop rare, et ceux qui ne connaissent pas le facteur (une vidéo sans durée connue), ont leur colonne, cachée | une par famille de facteurs, réglée (§4.2) |
| la durée et la cadence des coupes **en tranches** (§2), pour qu'un optimum au milieu se voie | celle de leur famille |
| les 20 mots et les 20 hashtags les plus portés | une par famille, plus forte d'ordinaire : ils sont rares |
| le **mois** calendaire, dès deux mois : il absorbe la dérive des algorithmes et la saison, sans l'attribuer au facteur à la mode ce mois-là | une, réglée comme une famille |
| l'écart de chaque niche, réseau et compte sur l'ensemble, puis de chaque niche et de chaque compte sur chaque niveau : la **mise en commun partielle** | `σ² / τ²` (§4.2), plus celle du facteur pour un écart sur un niveau |
| les **interactions déclarées**, réseau × durée et réseau × créneau, et aucune autre ; seulement dès 60 posts dont 20 sur chacun d'au moins deux réseaux, et pour une case de 5 posts de chaque côté | quatre fois celle du facteur |

Ce que les spectateurs ont fait du post (rétention, revisionnages,
source, SV-440) n'y entre pas : c'est une conséquence des vues, pas une
cause possible, et il absorberait l'effet de ce qui l'a produit. Une
colonne qui garde exactement les mêmes posts qu'une autre (un compte seul
sur son réseau) ne s'ajoute pas. La matrice s'arrête à **200 colonnes** :
les écarts de groupe par niveau, ajoutés en dernier, cèdent les premiers.

Les coefficients sont `β = (XᵀX + Λ)⁻¹ Xᵀy`, `Λ` la diagonale des
pénalités. `XᵀX` se compte (les colonnes sont des indicatrices) ; la
matrice se factorise par **Cholesky**, écrit à la main
(`model/algebra.rs`, testé contre des systèmes connus, une inverse et un
déterminant) : une matrice pleine de 200 lignes au plus n'a pas besoin
d'une crate d'algèbre de dizaines de milliers de lignes, et `XᵀX + Λ`, à
`Λ` strictement positive, est définie positive sans pivot.

### 4.2 Les pénalités, sans rien tirer

**Une par famille**, prise sur une grille fixe de douze valeurs, ×0,5 à
×1 024, par la **validation croisée « un post à la fois » en forme
fermée** : le résidu qu'aurait eu le post `i` hors de l'ajustement est
`eᵢ / (1 − hᵢᵢ)`, `hᵢᵢ` son levier, exact pour un ridge (statistique
PRESS, Allen 1974) ; aucun ajustement n'est refait. Essayer les douze
valeurs d'une famille ne refactorise pas non plus douze fois : partant de
la plus petite, chaque essai ajoute `Δ ≥ 0` sur les `k` colonnes de la
famille par la formule de Woodbury, une matrice `k × k` au lieu de
`p × p` (`model/state.rs`, testé contre des factorisations refaites et
contre des ajustements refaits sans chaque post). Les familles se
règlent l'une après l'autre, deux passes, toutes parties de ×8 : partir
plus haut laisserait la première réglée prendre l'effet de celles qui
attendent leur tour.

Deux garde-fous :

- **le plafond** : jamais une pénalité si faible que les degrés de liberté
  effectifs du modèle, `tr(H)`, dépassent `n / 8` (5 avec 40 posts) ;
- **la règle d'une erreur type, appariée** (Breiman et al. 1984) : parmi les
  pénalités dont PRESS ne dépasse le minimum que d'au plus une erreur type
  de leur écart, mesurée post à post, la plus forte. Le minimum seul se
  laisse prendre au hasard : sur 40 tirages de posts sans effet, il gardait
  un faux effet « solide » dans 2 (un ×0,55 sur un réseau) ; avec la
  règle, dans aucun. L'écart apparié reste étroit quand un effet est net :
  la durée ×2 du §4.4 n'est pas écrasée.

**La mise en commun** (Gelman 2006) : les écarts d'un groupe suivent un a
priori demi-normal d'échelle `τ = 0,3` en log, soit ±35 % d'écart typique
entre groupes ; leur pénalité est `σ² / τ²`. Un compte de 25 posts hérite
de ce que les autres comptes disent, sans être écrasé. L'écart d'un
groupe sur un niveau prend en plus la pénalité du facteur : il n'est
jamais moins rétréci que l'effet commun. Sans cela, quand chaque compte a
son écart, la somme des écarts refait l'effet commun à moindre coût, la
validation croisée ne distingue plus l'un de l'autre et l'effet commun
s'efface (vu sur les posts de la capture : tout passait dans les écarts
des comptes, aucun effet commun ne restait). `τ` reste à 0,3 tant
qu'un niveau (niche, réseau, compte) n'a pas **trois groupes de 30
posts** ; au-delà, il est le mode a posteriori, vraisemblance marginale du
ridge fois l'a priori, sur huit valeurs de 0,05 à 0,6
(`model/marginal.rs`) : `ln p(y | τ) = −½ [ln det A − ln det Λ +
(yᵀy − yᵀXβ) / σ²]`, que le balayage de Woodbury donne aussi.

### 4.3 Un effet, son intervalle, son mot

L'effet d'un niveau est un contraste des coefficients : la moyenne de ses
colonnes chez les posts qui l'ont, moins chez ceux qui ont un autre niveau
du même facteur (un mot ou un hashtag : contre son absence) ; sur un
réseau, interactions comprises. Tous réseaux, et par réseau pour la durée
et le créneau.

**Les intervalles** sont ceux de la **loi a posteriori du ridge**, lu
comme une régression bayésienne à a priori gaussien centré sur 0 :
`β | y ~ N(β̂, σ² A⁻¹)`, `σ² = RSS / (n − tr H)`. D'où `ln(effet) = cᵀβ̂`
d'écart type `√(σ² cᵀA⁻¹c)`, les intervalles à 80 et 95 %,
`P(effet > 1)` et le mot (§3.2), avec les mêmes seuils que les constats.
La p-valeur `2 (1 − Φ(|z|))` s'inscrit au **même registre** que les écarts
du §3 : le nombre d'écarts testés les compte tous, et Benjamini-Hochberg
les juge ensemble. Sous « pas d'effet », la variance a posteriori est plus
large que celle de `cᵀβ̂` (`σ² A⁻¹XᵀXA⁻¹`) : la p-valeur est prudente. Un
effet démêlé est **retenu** s'il passe le registre, dépasse 15 % et est au
moins « probable ».

Pourquoi pas un bootstrap des résidus : il faudrait régler les pénalités
à chaque tirage pour qu'il dise quelque chose de plus que la loi a
posteriori, soit des centaines d'ajustements, et un tirage semé n'est pas
plus honnête qu'une forme fermée.

**Limites de ces intervalles**, à garder en tête :

- les pénalités et `σ²` sont pris pour sûrs une fois choisis : l'incertitude
  du choix n'y est pas ;
- ils supposent un bruit à peu près normal en log ; les viraux sont bornés,
  pas modélisés (pas d'erreur de Student) ;
- le rétrécissement tire un grand effet vers ×1 : l'intervalle est centré
  sur l'effet rétréci, et peut manquer un effet très fort sur peu de posts ;
- deux posts du même jour ne sont pas indépendants ; le modèle les compte
  comme tels.

**Ce qu'un post seul peut faire** : la valeur ajustée moyenne des posts qui
ont le niveau, plus le résidu « un post à la fois » de chaque post
comparé, une erreur hors échantillon (jackknife, Barber et al. 2021) ; ses
déciles donnent les « 8 fois sur 10 » des suggestions.

### 4.4 Mesuré

`insight/tests/model.rs`, sur des posts simulés :

- **Deux facteurs confondus** : 200 posts, moitié courts, les courts sortent
  le soir 85 fois sur 100, les longs 15 ; seule la durée compte (×2), bruit
  log-normal d'écart type 0,5. Sur huit tirages semés, **décrit**, le soir
  paraît faire ×1,59 à ×1,80 ; **démêlé**, il fait ×1,00 à ×1,01 et n'est
  jamais retenu, la durée courte ×1,81 à ×1,97, « solide », son intervalle
  à 95 % couvre le vrai ×2 dans les huit.
- **Aucun effet** : 40 tirages de 200 posts (deux comptes, deux réseaux,
  quatre facteurs à trois niveaux tirés à part, bruit 0,8), 720 effets
  estimés : médiane ×1,002, 95 % sous ×1,014 de ×1, le plus loin ×1,21 (une
  durée sur un réseau) ; **aucun tirage** ne garde d'effet démêlé.
- **Le temps** (`insight/tests/bench.rs`, `release`) : 485 posts, 200
  colonnes, réglage des pénalités compris : **médiane 95 ms**, pire
  119 ms sur 20 ajustements, sur un poste partagé chargé par d'autres
  compilations. Le ticket demande moins de 200 ms.

### 4.5 À l'écran

« Ce qui marche maintenant » montre les effets démêlés retenus et les
tendances ; « À essayer » les suggestions qui en sortent. Dessous, la
carte **« Décrit et démêlé »** met en regard, pour les écarts décrits
facteur par facteur, ce qu'ils deviennent démêlés, avec la barre et le
mot de l'effet démêlé : « Décrit : un facteur à la fois, sans tenir compte
des autres. Démêlé : son effet propre, toutes choses égales par
ailleurs. » Un écart décrit qui fond une fois démêlé allait avec un autre
facteur. Le rapport pour l'agent ouvre sur le modèle : ses effets, ses
pistes, ses pénalités et ses `τ`.

## 5. Maintenant

Pour le format, le sujet, l'accroche, le ton, l'heure, le jour et la
durée : la performance relative des posts des **14 derniers jours** qui
ont ce niveau, contre celle des posts des **60 jours d'avant** qui
l'avaient. Même exigence : 5 posts de chaque côté, inscrits au même
registre que les constats (§3.1), retenus s'ils dépassent 15 % et sont au
moins « probables ». Un niveau en hausse est dit « en hausse », l'inverse
« en baisse ».

## 6. Les créneaux

Une grille jour × tranche de 3 h, tous réseaux puis par réseau : la
performance relative médiane de chaque case et son nombre de posts. Une
case de moins de 5 posts se montre en retrait.

## 7. Les suggestions

Déduites **des effets démêlés retenus seulement** (§4), au plus 6,
chacune avec son intervalle de prédiction en fréquences naturelles (« 8 fois sur 10, un
post comme ça fait entre ×0,6 et ×2,4 de ton ordinaire » : un effet moyen
n'est pas une promesse pour le prochain post) : « Publie sur
TikTok le mardi vers 19 h » (un créneau, un jour ou une heure qui
marche), « Mise sur l'accroche « Question » », « Moins de format « … » »,
« Garde les sous-titres ». Jamais un signal des exports des réseaux
(SV-440) : une rétention se constate, elle ne se décide pas. Jamais « ne
publie pas le lundi » : le meilleur
créneau le dit mieux. Jamais un mot du texte : il va avec l'accroche ou le
sujet qui l'emploient, et se lit dans le rapport. Pas deux suggestions sur
le même facteur dans le même découpage. Sans effet démêlé retenu, aucune
suggestion : un écart décrit (§3), même retenu, n'en donne pas.

## 8. La prévision précoce (SV-459)

Pour un post d'**une heure à sept jours**, `engine/early.rs` prévoit ses
vues à J+7, dit une fourchette, et place sa trajectoire face aux posts
d'avant de son compte. Il tourne au début de `study()`, avant la
performance relative, qui prend la prévision comme vues à J+7 d'un post
de 72 h à 7 jours.

**Le modèle** (`early/fit.rs`) : Szabo et Huberman (2010) à deux points
(Pinto et al. 2013). À l'âge `t` du post, la croissance qui lui reste,
`g = ln V(J+7) − ln V(t)`, est apprise sur les posts **terminés** du même
réseau (vus avant et après J+7), lus au même âge dans leur histoire :

    g = c_compte + β · (pente − pente moyenne)

- `pente` : la pente en log de ses vues depuis la moitié de son âge (ou son
  premier relevé) ; la vitesse des premières heures est l'indice le plus
  sûr d'un décollage (Cheng et al. 2014). Sans deuxième relevé, le terme
  tombe et c'est Szabo-Huberman à un point.
- `β` : la régression des croissances sur les pentes, à l'intérieur de
  chaque compte, rétrécie vers zéro comme si cinq posts sans vitesse s'y
  ajoutaient, bornée entre 0 et deux fois la durée qui reste (en log).
- `c_compte` : la croissance moyenne du compte **rétrécie vers celle du
  réseau** par Bayes empirique, `c = μ + B (ā − μ)` avec
  `B = τ² / (τ² + σ² / n)` ; `σ²` est la variance à l'intérieur des
  comptes, `τ = 0,3` en log (Gelman 2006), estimé par les moments à partir
  de trois comptes d'au moins trente posts. Un compte de trois posts
  terminés reste près du réseau ; un compte nouveau prend le réseau.
- Il faut au moins **5 posts terminés** sur le réseau. Moins, la pente du
  post seul prolonge ses vues, et la fourchette reste « large ».

Un post de référence n'entre qu'aux âges que sa relève a vraiment
traversés : rien ne s'extrapole hors de ses relevés.

**La fourchette** (`early/backtest.rs`) est conforme (Angelopoulos et
Bates 2021) : les erreurs `ln vraies − ln prévues` de l'histoire rejouée
(ci-dessous), du **compte** s'il en a au moins 20, sinon du **réseau** ;
les 10e et 90e rangs conformes, `⌊(n+1)·0,1⌋` et `⌈(n+1)·0,9⌉`. Elles
viennent de l'âge rejoué juste en deçà de celui du post (1, 2, 3, 6, 12,
24, 48, 72 ou 120 h) : plus large que l'âge exact, jamais plus étroite.
Moins de 20 erreurs : « fourchette large », sans chiffres.

**L'histoire rejouée** : à chaque âge, chaque post terminé est prévu
comme il l'aurait été à `publication + âge`, avec les seuls posts dont les
vues à J+7 étaient déjà sues (leur relevé d'après J+7 avait eu lieu), et
sa fourchette tirée des seules erreurs déjà connues. Rien du futur n'y
entre. L'écran (carte « Prévisions précoces », fiche du post) et le
rapport disent, à +1 h, +6 h et +24 h, le nombre de posts rejoués,
l'erreur médiane (« à ×1,3 près ») et combien de fois la fourchette a
tenu : « ces prévisions ont été justes 8 fois sur 10 sur tes posts ».

Mesuré sur des histoires simulées (`insight/tests/early.rs`, graine 42 :
160 posts de deux comptes, vues finales log-normales, temps de montée
tirés entre 3 et 30 h) :

| Prévue à | Posts rejoués | Erreur médiane | Dans la fourchette |
|---|---|---|---|
| +1 h | 142 | ×1,45 | 89 sur 110 (8,1 sur 10) |
| +6 h | 142 | ×1,10 | 99 sur 110 (9,0 sur 10) |
| +24 h | 144 | ×1,04 | 100 sur 114 (8,8 sur 10) |

La fourchette tient un peu plus souvent que 8 fois sur 10 : les premières
erreurs connues viennent de modèles ajustés sur peu de posts, plus larges
que ceux d'aujourd'hui. Elle pèche par prudence, jamais l'inverse.

**Démarre fort, démarre lentement** (`early/start.rs`) : le centile de
trajectoire est le rang de `ln V(t)` parmi les posts d'avant du compte
relevés au même âge (au moins 10, sinon rien). Au 90e centile ou plus, le
post **démarre fort** si sa vitesse des trois dernières heures garde au
moins 80 % de celle des trois d'avant (la moitié de son âge sous 6 h) :
une montée endogène tient, un pic exogène retombe (Crane et Sornette
2008). Au 10e ou moins, il **démarre lentement**. Jamais avant deux
relevés. La pastille se voit sur sa ligne dans le tableau de l'Analyse, en
tête de sa fiche, et dans la carte « Posts qui démarrent » de la Vue
d'ensemble.

Rien de tout cela n'est un test d'écart : ni p-valeur ni constat, rien
n'entre au registre des fausses découvertes.

## 9. Ruptures et usure (SV-461)

### 9.1 Le changement de régime d'un compte

Un nouvel algorithme, une nouvelle série, un nouveau public : l'ordinaire
d'un compte change, et comparer ses posts d'après à la médiane de ceux
d'avant les dirait tous meilleurs, ou tous moins bons
(`engine/regime.rs`). Il tourne juste après `relative::relate()`.

**La série** : les `ln(vues à J+7)` de chaque compte (un compte Buffer est
sur un seul réseau), dans l'ordre de publication. C'est la performance face
à l'ordinaire **fixe** du compte, pas face à la médiane glissante, qui
s'adapte à la rupture et la masquerait.

**BOCPD** (Adams et MacKay 2007, `regime/bocpd.rs`), écrit à la main : la
loi de la longueur de série après chaque post, sous un a priori conjugué
Normale-Gamma (moyenne : la médiane de la série, comptée comme un post ;
précision Gamma(3, 2 s²), `s` l'écart type robuste des différences
successives, `MAD / 0,6745 / √2`). La prédiction est une Student, la
récursion exacte. **Hasard constant 1/100** : une rupture tous les 100
posts a priori. **Alerte** quand `P(rupture dans les 10 derniers posts) ≥
0,7` ; la rupture est alors le début de la série la plus probable parmi
elles, et les alertes d'une même rupture n'en font qu'une. Chaque régime a
au moins 6 posts, avant comme après. La recommandation 9 de
`recherche-moteur-2026.md` disait 1/40 et 5 posts ; mesuré ci-dessous, 1/40
donne 12 fausses alertes sur 100 séries de bruit au lieu de 3, et une
fenêtre de 5 posts ne retrouve qu'un tiers des ruptures d'un écart type et
demi, celle de 10 posts six sur dix.

**Le CUSUM en contrôle** (Page 1954, `regime/cusum.rs`) : bilatéral, sur
les écarts réduits à la moyenne du régime en cours (au moins 5 posts),
`k = 0,5`, `h = 5` ; à chaque alerte, le régime repart du dernier post où
la somme était nulle. Une rupture de BOCPD n'est retenue que si le CUSUM
en place une à 4 posts près, et si elle change l'ordinaire d'au moins
15 % (le seuil des constats) : un creux de quelques posts suivi d'un
retour au niveau d'avant est une rupture pour BOCPD, pas un nouvel
ordinaire. Le modèle de SV-458 tourne après le recentrage, qu'il lit : le
CUSUM lit donc les écarts à la moyenne du régime, pas les résidus du
modèle (§10).

**La rupture de mesure connue** : depuis le 31 mars 2025, `YouTube` compte
une vue des Shorts à chaque lancement (`recherche-moteur-2026.md`, §7).
Sur un compte `YouTube` qui a des posts des deux côtés, elle est posée
d'office ; BOCPD cherche ensuite de part et d'autre.

**Après une rupture**, un post se compare à la médiane des 20 posts d'avant
**de son régime** ; tant que le régime en a moins de 3, à l'ordinaire du
régime d'avant multiplié par l'écart des deux (médiane des 20 premiers
posts du régime ÷ médiane des 20 derniers d'avant). Tout ce qui suit
(constats, modèle, maintenant, créneaux, suggestions) lit cette performance
recentrée. L'écran dit, dans la carte « Ce qui a changé » de l'Analyse :
« rire.au.bureau · depuis le 05/12, ton ordinaire a changé (×2,4) », et la
courbe des vues par jour de la Vue d'ensemble porte un trait pointillé à la
date, libellé « rire.au.bureau ×2,4 », la phrase au survol.

Une rupture ne s'inscrit pas au registre des fausses découvertes : placée
là où les deux côtés diffèrent le plus, elle n'a pas de p-valeur honnête.
Sa rigueur vient des deux méthodes ensemble, mesurée sur des séries
simulées (`insight/tests/regime.rs`, 100 tirages semés de 60 posts, un par
jour, bruit log-normal d'écart type 0,6, rupture au 31e post) :

| Série | Retrouvée à ±3 posts | Délai médian |
|---|---|---|
| baisse ×0,3 (deux écarts types) | 86 sur 100 | 6 posts |
| hausse ×3,3 | 85 sur 100 | 6 posts |
| bruit seul | 3 séries sur 100 avec une fausse alerte | — |

Le délai est le nombre de posts publiés après la rupture avant qu'elle
soit repérée à sa place. Une rupture d'un écart type et demi (×0,4) n'est
retrouvée que dans 6 séries sur 10 : sur un compte bruité, un petit
changement de niveau se confond avec le hasard, et le moteur se tait.

### 9.2 L'usure d'un format

Un format, une accroche ou une série répétés de près finissent-ils par
rendre moins (`engine/wear.rs`) ? Pour chaque post qui porte le niveau, son
**rang de répétition récente** est le nombre de posts du même compte qui le
portaient dans les 30 jours d'avant, plafonné à 8. L'effet est `exp` de la
pente de `ln(vues à J+7 ÷ ordinaire)` selon ce rang : ce que coûte une
répétition rapprochée de plus. L'ordinaire est la médiane des vues à J+7
du compte **dans son régime** (§9.1), fixe : la médiane glissante, tirée
vers le bas juste après un format qui s'use, ferait paraître s'user les
autres formats, moins répétés à ce moment-là (vu sur les séries simulées :
un « vlog » sans usure sortait « solide »).

**Garde-fou contre la régression vers la moyenne** : le post qui a lancé
le niveau sur un compte n'entre pas au calcul (un format s'adopte souvent
après un succès), et il faut au moins 6 répétitions et 3 rangs différents.
**Et contre le début de l'histoire** : un post des 30 premiers jours connus
de son compte n'entre pas non plus, son rang, compté sur moins de jours,
serait faussement bas (vu sur la capture : une accroche ordinaire sortait
« solide » parce que les premiers posts relevés avaient tous un rang bas).
La preuve suit celle d'un écart (§3) : intervalles 80 et 95 % d'un
bootstrap semé des posts, p-valeur du test des rangs de Kendall (τ, ex
æquo et continuité corrigés), inscrite **au même registre** que les
écarts, tous réseaux puis par réseau. Le niveau **s'use** si la pente est
retenue, au moins « probable », et si trois répétitions coûtent au moins
15 % ; une pente que le registre ne retient pas mais dont P dépasse 0,80
se dit « pourrait s'user », une piste. Une usure retenue compte dans « k
retenus ».

Mesuré (`insight/tests/wear.rs`, 120 posts d'un compte, un par jour, le
format par blocs de 10 jours tous les 40 jours, bruit d'écart type 0,5) :
une usure de ×0,85 par répétition est retrouvée dans **97 tirages sur
100**, effet médian estimé ×0,85 ; sans usure, **2 tirages sur 100**
disent qu'un niveau s'use. Un format dont seul le premier post a brillé ne
donne ni usure ni piste.

## 10. Où brancher la suite

Le registre est le point de passage commun : tout ce qui teste un écart y
inscrit sa p-valeur avant le jugement de `study()` (`engine.rs`), et le
nombre d'écarts testés reste juste.

- **Le modèle (SV-458)** : `model::fit` (`engine/model.rs`) prend les
  `Sample` après `relate()` et rend un `Model` : ses effets portent un
  `Finding` comme les constats, et donc un `Ratio`. Le `Design` (colonnes,
  lignes, `y`) et le `Tuned` (pénalités, `β`, `A⁻¹`, valeurs ajustées,
  leviers, `σ²`) sont calculés là et lâchés à la fin de `fit`.
- **Les ruptures et le modèle (SV-461)** : le CUSUM lit aujourd'hui les
  écarts à la moyenne du régime (§9.1). Le modèle tourne après le
  recentrage, qu'il lit ; lui faire lire ses résidus, `design.y −
  state.fitted` de `Tuned`, demande un second passage. L'indicatrice des
  régimes (`Study.shifts`, la mesure Shorts comprise) peut devenir une
  colonne de `model/groups.rs`, comme le mois.
- **SV-462, les essais** : fait (§13). Le Thompson « top-two » tire dans
  la loi a posteriori de chaque effet de `Model.estimates`, lue dans son
  intervalle à 95 % ; le bruit du calculateur n'est pas `Model.noise`
  mais celui des résidus du compte corrigés par son ordinaire (§13.1),
  `Model.noise` ne servant qu'à défaut de 10 posts.
- **SV-463, le brouillon** : fait (§11). `Design` et `Tuned` restent
  lâchés à la fin de `fit`, mais `fit` en tire avant les **bancs**
  (`model/bench.rs`, `Model.benches`) : ce qu'il faut au serveur pour
  prévoir, réseau par réseau. Un facteur que le montage apprendrait à
  fixer s'ajoute à `Steer`, à `STEERED` (`bench/terms.rs`) et à
  `choose.rs` côté serveur ; l'accroche et l'ouverture l'ont fait
  (SV-480, §11.2).
- **SV-464, les décrochages** : fait (§14). Ses tests s'inscrivent au
  même `Ledger`, ses verdicts disent les mêmes mots. Un essai (SV-462) dit
  les mêmes mots mais ne s'inscrit pas au registre (§13.3). Un genre de
  geste de plus (un zoom, un effet) s'ajoute à `MomentKind` dans
  `svarog_timeline::moments`, et à `Gestures::of` ; l'étude d'événements
  le teste sans autre changement.
- **L'ouverture dans le modèle** (SV-480) : texte, parole et coupe avant
  3 s sont des colonnes du modèle (`model/design.rs`, `FACTORS`), après
  la musique. Les posts simulés du §4.4 n'en portent pas : leurs mesures
  ne changent pas ; sur de vrais posts publiés depuis Svarog, trois
  familles de plus se règlent.

## 11. Prévoir un brouillon (SV-463)

Dans l'onglet Contrôle, « Avant de publier » situe le montage ouvert
face à l'ordinaire du compte, pour le réseau visé : « 8 fois sur 10, un
post comme ça fait entre ×0,6 et ×2,4 de ton ordinaire (médiane ×1,1) »,
puis ce que le montage n'explique pas, chiffre à l'appui (Martin et al.
2016 : le contenu seul explique moins de la moitié de la variance), puis
les leviers. Par MCP, `timeline_inspect {checks: true, network}` rend la
même chose sous `forecast`.

### 11.1 La ligne du brouillon

Le brouillon est une ligne de plus de la matrice du §4.1, posée sur
`design.columns` (`model/bench/terms.rs`) :

| Colonnes | Poids pour le brouillon |
|---|---|
| ordonnée, réseau visé | 1 |
| durée, cadence des coupes, sous-titres, musique, texte, voix et coupe avant 3 s, accroche, série | 1 sur la colonne de son niveau, plus l'interaction réseau × niveau, plus l'écart de chaque niche et de chaque compte sur ce niveau pesé par la part des posts du réseau dans le groupe ; un niveau trop rare prend la colonne des niveaux rares ; aucune accroche devinée, celle des posts qui n'en ont pas |
| jour, heure, créneau | le **créneau prévu** (SV-480) : les colonnes de son jour, de sa tranche et du créneau, comme un niveau ; sans créneau prévu, leur moyenne sur les posts du réseau |
| format, ton, sujet, texte, hashtags, média | leur moyenne sur les posts du réseau : le brouillon ne les fixe pas |
| écarts des niches et des comptes | la part des posts du réseau dans chaque groupe : le brouillon ne dit pas sous quel compte il sortira |
| mois | celui du post le plus récent |

La prévision est `xᵀβ` ; la médiane et les « 8 fois sur 10 » ajoutent à
`xᵀβ` les déciles 5, 1 et 9 des résidus « un post à la fois » des posts
du réseau, comme `effects::alone` (§4.3). La phrase de l'avertissement
cite la part des écarts des posts du réseau que le modèle prédit hors
échantillon, `1 − Σ r² / Σ (y − ȳ)²`.

**Ce qui part au serveur** n'est ni un post ni une matrice. Diffusion,
à chaque analyse refaite, écrit `prevision.json` dans le dossier de
l'analyse du cache (`insight/forecasts.rs`) : pour chaque réseau, ses
posts terminés, `base` (`xᵀβ` de ce qui ne dépend pas du montage), les
déciles des résidus, et pour chaque facteur que le montage fixe, chacun
de ses niveaux avec sa tranche (`min`, `max`) ou sa valeur, ce qu'il
ajoute (`mean`) et son levier. Le serveur (`tools/timeline/checks/
forecast.rs`) décrit le montage comme Diffusion décrit une vidéo publiée
depuis Svarog (`insight/project.rs`) : durée de la timeline, clips actifs
des pistes vidéo par minute, une langue de sous-titres ou une piste de
sous-titres non vide, une piste son nommée « musi… », « music… » ou
« bgm » qui porte un clip, le dossier du projet ; il prend le niveau de
chaque facteur, ou « inconnu », et additionne. Les tranches viennent
d'une seule table (`engine/bands.rs`), celle des posts.

**L'ouverture et l'accroche, une seule implémentation** (SV-480). Les
règles de l'ouverture (texte qui commence avant 3 s, piste de voix
nommée « voix… », « voice… », « narr… », « vo… » qui parle avant 3 s,
plan qui commence entre 1/20 et 3 s) et celles des indices du
catalogue (SV-438) sont dans le domaine, `svarog_timeline::opening`, que
la fenêtre et le serveur lisent tous deux : Diffusion y ramène le texte
d'un `.svarog` publié (`insight/project/opening.rs`, `Glimpse`), le
serveur la timeline ouverte (`Opening::of`). Le **catalogue**, lui, est
une donnée : livré avec Diffusion, complété des niches de l'utilisateur,
il n'est pas dans le domaine (il faudrait `toml`, et les niches de
l'utilisateur ne sont que chez Diffusion). Le fichier de prévision porte
donc, pour chaque réseau, ses accroches — le commun, puis celles des
niches de ses comptes, dans l'ordre où la première l'emporte à égalité —
avec leur nom et leurs indices (`insight/forecasts.rs`). Le serveur les
cherche dans l'ouverture du brouillon puis la première ligne de la
légende (`caption`), comme Diffusion sur un post (`guess.rs`) ; une
accroche sans colonne prend celle des accroches rares, aucune accroche
celle des posts qui n'en ont pas. Faute de savoir sous quel compte il
sortira, un brouillon peut recevoir l'accroche d'une niche que ce compte
n'a pas ; un post publié, jamais.

**Le créneau prévu** se règle dans Contrôle › Avant de publier (jour et
tranche) ou par `timeline_inspect {checks, network, slot: {day:
"tuesday", hour: 19}}`, l'heure à Paris. Chaque créneau du fichier porte
son jour (`day`, 0 pour lundi) et ses heures (`min`, `max`) ; le serveur
prend celui où tombe le créneau prévu.

### 11.2 Les leviers

Pour chaque niveau qu'un brouillon peut porter, et chaque autre niveau
du même facteur qui a sa colonne : `Δ = x_vers − x_depuis`, l'effet
`exp(Δᵀβ)`, d'écart type a posteriori `√(σ² ΔᵀA⁻¹Δ)` (§4.3). Le créneau
part du créneau prévu, ou de sa moyenne, vers chacun des créneaux dont
le jour, la tranche ou lui-même a une colonne ; la série n'est pas un
levier. **L'ouverture en est un** (SV-480) : l'accroche, le texte, la
voix et la coupe avant 3 s, chacun depuis le niveau du brouillon vers
un autre qui a sa colonne. Tous les changements s'inscrivent à **un
registre à eux**, jugé par Benjamini-Hochberg à q = 0,10 (celui de
l'analyse n'en compte aucun : un brouillon n'est pas un écart des
posts). Le créneau a 57 départs (les 56 créneaux et sa moyenne) : les
compter tous ensemble ferait trois mille essais, quand un brouillon n'en
affronte que cinquante-six. **Chaque départ du créneau a donc son
registre** : ses changements de créneau, plus ceux des autres facteurs,
qui se jugent, eux, dans le registre du départ « moyenne » — celui de
SV-463, inchangé. Un levier est le meilleur changement depuis un niveau
qui est retenu, va avec plus de vues, d'au moins 15 %, et est au moins
« probable ».

**Choisi rétréci, chiffré relâché** (Meinshausen 2007, lasso relâché).
La règle d'une erreur type (§4.2) rétrécit fort : sur les posts simulés
ci-dessous, une durée courte qui fait ×2 sortait à ×1,45–×1,87, et son
intervalle à 95 % ne couvrait le vrai ×2 qu'une fois sur six. Le levier
se juge donc sur le modèle réglé (registre, mot, seuil de 15 %), et son
effet et son intervalle à 80 % se lisent sur le même modèle, la pénalité
des facteurs du levier ramenée au bas de la grille (×0,5), les autres
inchangées. L'intervalle est un peu plus large, et centré sur ce que les
posts disent.

Le clic d'un levier mène à l'endroit du montage : la fin de la timeline
pour la durée, les clips de la musique, la tête de lecture au début pour
la cadence et les sous-titres (la réponse MCP nomme leurs pistes,
`track_ids`), le début (`at: 0`) pour l'ouverture et l'accroche. Le
levier du créneau porte le créneau où aller, `slot: {day, hour}` : son
clic le prévoit et refait le contrôle, et la prévision se compare
ensuite à lui. L'accroche se dit par son nom du catalogue, « aucune
accroche » quand l'ouverture n'en désigne pas.

### 11.3 Le silence

Rien n'est prévu, et l'écran dit pourquoi, quand le réseau a **moins de
30 posts terminés** (vus avant et après J+7, ou pour la première fois
après, qui ont leur performance relative), quand le modèle ne s'est pas
réglé, quand le carré est visé (aucun réseau de Diffusion), quand
Diffusion n'a pas encore écrit de fichier, ou sur une timeline vide.
`forecast {silent: "too_few_posts", posts: 12}` ; les autres codes :
`no_model`, `no_network`, `no_analysis`, `empty_timeline`.

### 11.4 Mesuré

`insight/tests/draft.rs`, 160 posts simulés d'un compte `TikTok`, un par
jour, bruit log-normal d'écart type 0,5, durée (courte ou longue),
sous-titres, musique et heure tirés à part :

- **Deux leviers qui comptent** (court ×2, musique ×0,6) : sur six tirages
  semés, depuis « 1 à 3 min » le levier « moins de 15 s » est proposé
  dans les six, ×1,68 à ×2,12 ; depuis « avec musique », « sans » dans
  les six, ×1,41 à ×1,74 (le vrai : ×1,67). L'intervalle à 95 % couvre
  les deux vraies valeurs dans cinq tirages sur six. Aucun levier depuis
  un post court, aucun sur les sous-titres.
- **Aucun effet** : vingt tirages, aucun levier dans aucun.
- **Sous 30 posts terminés** : silence, `too_few_posts`.

`insight/tests/draft_opening.rs` (SV-480), les mêmes 160 posts, accroche
(question, secret, pov), texte, voix et coupe avant 3 s, et tranche
horaire (9–12 h, 12–15 h, 18–21 h) tirés à part :

- **Une ouverture et un créneau qui comptent** (question ×1,8, texte avant
  3 s ×1,6, soir ×1,8 ; voix et coupe sans effet) : sur huit tirages
  semés, depuis « secret » le levier mène à « question » dans les huit,
  ×1,73 à ×2,14, depuis « pov » dans les huit, ×1,44 à ×2,07 ; depuis
  « sans texte », vers « avec » dans les huit, ×1,34 à ×2,00 ; depuis le
  créneau prévu « lundi 9–12 h », vers un créneau de 18–21 h dans les
  huit, ×1,46 à ×2,08, et depuis la moyenne dans sept. Tous « solides ».
  L'intervalle à 95 % couvre le vrai effet dans 8 tirages sur 8 pour
  l'accroche et le créneau, 6 sur 8 pour le texte. Aucun levier depuis
  « question », « avec texte » ou « mardi 18–21 h », aucun sur la voix ni
  la coupe.
- **Aucun effet** : vingt tirages, aucun levier d'ouverture ni de créneau
  dans aucun, depuis aucun des 57 départs du créneau.

Les limites du §4.3 valent ici : ce que le modèle ne connaît pas (le
sujet du moment, une collaboration) n'est pas dans la prévision, et un
levier dit ce qui est allé avec plus de vues sur ces posts-là, jamais ce
que le changement fera.

## 12. La rétention relative à la durée, et les 3 premières secondes (SV-460)

Recommandation 6 de `recherche-moteur-2026.md` (§4.2). `engine/retention.rs`
tourne juste après les ruptures (§9.1), avant tout test.

### 12.1 Le % vu à durée égale

Une vidéo de 12 s est mécaniquement vue plus loin qu'une de 3 min :
comparer des % moyens vus bruts dirait « fais court » à chaque fois (Wu,
Rizoiu et Xie 2018 ; `YouTube` compare lui-même à la « rétention typique »
des vidéos de durée semblable). Chaque post qui a un % moyen vu et une
durée se rapporte donc à ce que **son compte** fait à cette durée
(`retention/curve.rs`) :

| Posts du compte avec % vu et durée | Référence | Le post vaut |
|---|---|---|
| moins de 20, ou moins de deux tranches de 3 posts | la médiane des autres posts du compte dans sa **tranche de durée** (`engine/bands.rs`, la table des posts et du brouillon), s'ils sont au moins 3 | `% vu ÷ médiane` |
| 20 et plus, sur au moins deux tranches de 3 posts | la **courbe** `logit(% vu) = a + b · ln(durée)` du compte | `% vu ÷ attendu` |

**La courbe.** `b` est la pente de Theil-Sen (Sen 1968) : la médiane des
pentes de toutes les paires de posts de durées différentes ; `a` la
médiane de `logit − b · ln(durée)`. Deux nombres, aucun réglage, et la
médiane résiste à près de 30 % de points aberrants : un viral, une boucle
ou un export mal lu ne la déplacent pas. Elle est **monotone** : une
droite, et une pente positive (plus long, plus vu) est ramenée à zéro.
Le logit garde l'attendu entre 0 et 100 % ; pour l'ajustement, le % vu
est borné à 1–99 %, une boucle propre (plus de 100 %) gardant ensuite son
rapport entier à l'attendu.

**La durée** est celle du montage pour une vidéo publiée depuis Svarog,
sinon la durée moyenne vue divisée par le % moyen vu (les deux sont dans
l'export de `YouTube` Studio). Sans % moyen vu (`TikTok`, Instagram), il
se déduit de la durée moyenne vue et de la durée du montage, pour les
seules vidéos publiées depuis Svarog.

Le % relatif donne au post un niveau, **« moins que d'ordinaire »**
(sous ×0,87), **« comme d'ordinaire »** ou **« plus que d'ordinaire »**
(au-delà de ×1,15, l'écart des constats), comparé aux vues comme tout
facteur (§3) ; c'est un résultat, aucune suggestion n'en sort. Le niveau
brut (« 80 à 100 % ») reste dans la fiche du post et dans les écarts.

### 12.2 La part restée après l'accroche

| Réseau | Mesure | D'où |
|---|---|---|
| `YouTube` (Shorts) | « a choisi de regarder » | export de YouTube Studio |
| Instagram | 1 − taux de saut (part des vues passées dans les 3 premières secondes) | export de Meta Business Suite, libellé « Skip rate » non vérifié sur un fichier |
| `TikTok` | rétention à 3 s, si une colonne la nomme | ses exports connus ne la donnent pas ; la courbe par seconde ne s'exporte pas en fichier (`exports-reseaux.md`), elle s'importe post par post (§14) |
| autres | aucune | pas d'export que Svarog lise |

Les mesures des réseaux ne se comparent pas entre elles : chacune se
rapporte à la **médiane de son compte pour la même mesure**, dès 4 posts.
Elle donne un niveau comme le % relatif (« Restés après l'accroche »),
comparé aux vues.

**Croisée avec l'accroche** (`retention/hook.rs`) : pour l'étiquette
d'accroche (SV-438) et les trois traits de l'ouverture du montage
(`insight/project/opening.rs` : un texte qui commence avant 3 s, une piste
de voix qui parle avant 3 s, un plan qui commence entre 0,05 et 3 s), les
posts qui ont le niveau contre ceux qui ont un autre niveau du même
facteur, sur leur part restée relative. Tous réseaux, puis par réseau ;
5 posts de chaque côté ; rapport des médianes, intervalles du bootstrap
semé, p-valeur du test des rangs, **inscrite au registre commun** (§3.1)
et jugée par Benjamini-Hochberg avec les autres écarts ; retenu s'il
passe, dépasse 15 % et est au moins « probable », jamais « solide » : un
écart décrit facteur par facteur. Un retenu compte dans « k retenus ».
Une parole sans piste de voix reste inconnue : la voix d'un clip filmé ne
se voit pas dans le projet.

### 12.3 À l'écran

La carte **« L'accroche et la rétention »** de l'Analyse, sous « Ce qui a
changé » : une ligne par réseau, ce qu'elle lit pour le % vu (« 44 posts
face à la courbe durée → % vu du compte », ou la médiane de leur tranche)
et pour l'accroche (« 1 − taux de saut · 44 posts »), ou pourquoi la
mesure manque ; puis les écarts retenus, avec leur barre et leur mot :
« Accroche : Question — va avec ×1,3 de spectateurs restés après
l'accroche, 30 posts contre 30 ». Aucun seuil n'est montré comme
officiel : tout se dit face à l'ordinaire du compte. La fiche d'un post
dit son « % vu, à durée égale : ×1,2 de ton ordinaire ». Le rapport pour
l'agent reprend la carte, pistes comprises. Le serveur MCP n'expose pas
l'analyse (seulement les bancs du brouillon, §11, où la rétention n'entre
pas) : rien n'y change.

### 12.4 Mesuré

Sur des exports CSV écrits par l'épreuve, importés comme la fenêtre les
importe (`insight/tests/retention.rs`, `insight/tests/hooks.rs`) :

- **Seule la durée joue** : 60 Shorts de 10 s à 4 min, `logit(% vu) =
  1,5 − 0,9 ln(durée / 10)`, bruit d'écart type 0,3 ; sur huit tirages
  semés, la pente de `ln(% vu brut)` sur `ln(durée)` va de −0,41 à −0,49,
  celle de `ln(% vu relatif)` de −0,012 à +0,019. Avec 12 posts (les
  tranches), le % relatif moyen des vidéos de 12 s et de 45 s est ×1 à 5 %
  près, quand leur % brut va du simple au double.
- **Une accroche qui retient** : 60 Reels, la question à 35 % de saut
  contre 50 % (×1,3 restés), bruit de 6 points : retenue, au-dessus de ×1,
  dans **10 tirages sur 10**, « pov » jamais du mauvais côté.
- **Une coupe avant 3 s** : 60 Shorts publiés depuis Svarog, un sur trois
  coupe avant 3 s, 82 % contre 64 % choisissent de regarder : retenue
  dans **10 tirages sur 10**. Avec 80 % contre 68 % (×1,18, au ras des
  15 %), 8 sur 10.
- **Aucun effet** : 40 tirages de 60 Reels, accroche et texte d'ouverture
  tirés à part : **aucun** ne garde d'écart d'accroche.

## 13. Les essais (SV-462)

Recommandation 10 de `recherche-moteur-2026.md` (§5). Un post A contre un
post B ne prouve rien : sur un compte dont les posts s'écartent d'en
général ×1,9 de leur ordinaire, il faut des dizaines de posts par
variante pour voir +30 %. `engine/trial/` le dit, aide à planifier un
essai qui conclut, le juge, et propose quoi essayer. La carte **« Essais »**
de l'Analyse, sous « Prévisions précoces », en est l'écran.

### 13.1 Le calculateur

    n par variante = 2 (t₁₋α/₂ + t₁₋β)² σ² / δ²,   δ = ln(écart visé)

**α = 5 %** bilatéral, **puissance 80 %** (`trial/power.rs`). `t` sont les
quantiles de Student à `k − 1` degrés de liberté, `k = 2n / taille d'un
bloc` (4 en ABBA, 2 en paires de Trial Reels), par point fixe depuis la
formule normale (1,96 et 0,84) ; Student par Cornish-Fisher (Abramowitz
et Stegun 26.7.5). Pourquoi pas la formule normale seule : l'ordre est tiré
bloc par bloc, et ce sont les blocs, moins nombreux que les posts, que le
test retourne. Mesuré, un essai ABBA de 24 posts par variante calculé à la
normale ne voyait l'écart visé que **728 fois sur 1 000**. `n` est pair,
jamais sous **12** : sous six blocs (64 ordres), la p-valeur de
permutation ne descend pas sous 5 %.

**σ, le bruit du compte**, n'est pas une constante : l'écart type des
résidus de ses posts d'histoire (au moins 10 qui ont leurs vues à J+7)
dans la régression de `ln(vues à J+7)` sur `ln(ordinaire)`, celle-là même
qui corrige l'essai (§13.3). Pas `Model.noise` (§4) : le modèle retire
l'effet de tous les autres facteurs, que l'essai laisse varier ; il
promettrait trop peu de posts. Faute de 10 posts, l'écran le prend tout de
même, « sans doute trop optimiste ».

L'écran dit, pour l'écart visé (×1,2, ×1,3, ×1,5, ×2) : « 96 posts par
variante, 192 en tout · 5 % de risque de conclure à tort, 8 chances sur 10
de le voir s'il est là », et « avec 10 posts par variante, tu ne verrais
qu'un écart d'au moins ×2,9 » (`detectable`, la même formule retournée).

### 13.2 Déclarer, et l'ordre tiré

Un essai : un compte, un facteur que le créateur décide (ni un résultat
des exports, ni un mot ou un hashtag, ni la série), deux niveaux A et B,
l'écart visé, le bruit et le nombre de posts qui en sortent. Il se
déclare d'un clic depuis « Quoi essayer ensuite », ou à la main
(facteur, puis les niveaux que portent les posts).

**L'ordre** (`trial/plan.rs`) : bloc par bloc, ABBA ou BAAB, tiré par
`SplitMix64` semé par l'essai (FNV-1a du compte, du facteur, des niveaux
et de l'instant de déclaration). Tiré, l'ordre ne dépend de rien de ce qui
fait les vues : le créateur ne garde pas « la bonne idée » pour le bon
jour. En blocs ABBA, une dérive lente du compte tombe autant sur A que sur
B. Relu, le plan redit le même ordre.

**Les posts se marquent au fil de leur publication** : à chaque analyse
refaite après une relève, les posts du compte publiés depuis la
déclaration entrent, dans l'ordre de publication, jusqu'aux posts prévus ;
le `i`-ème porte la `i`-ème variante. Un post n'entre que dans un essai.
L'écran dit la variante du prochain post et les huit suivantes. Un post
dont l'étiquette contredit sa variante est compté et dit, mais jugé comme
prévu (en intention de traiter : l'écarter rouvrirait la porte au choix).
Diffusion › Publier n'est pas touché : la publication ne sait rien de
l'essai, c'est la relève qui marque.

**Gardé** dans `essais.json`, dans le dossier de l'analyse du cache, à
côté du rapport : ni clé Buffer ni texte, le plan, les clés des posts
marqués et, dès qu'un post a ses vues à J+7, ses `ln(vues)` et
`ln(ordinaire)` (`insight/trials.rs`) : un essai de 200 posts dure plus
que les 90 jours où l'histoire garde un post. Un fichier abîmé se lit comme « aucun
essai ».

### 13.3 Juger l'essai

**CUPED** (Deng et al. 2013, `trial/cuped.rs`) : `y = ln(vues à J+7)`,
`x = ln(ordinaire)`, la médiane des 20 posts d'avant (§1), connue avant
la publication. Corrigé : `y − θ (x − x̄)`, `θ = cov(x, y) / var(x)` borné
à [0, 2], estimé sur tous les posts de l'essai **sans regarder leur
variante**. Avec `θ = 1` c'est la performance relative ; `θ` estimé retire
de l'ordinaire ce qui en passe vraiment dans les vues.

**Le test de permutation** (Bojinov et Shephard 2019, `trial/permute.rs`) :
seuls comptent les blocs complets dont chaque post a ses vues à J+7. Un
bloc a autant de A que de B ; l'écart des moyennes est `Σ c_b / m`, `c_b`
la somme des B moins celle des A. L'autre ordre que le tirage aurait pu
donner à un bloc change le signe de son `c_b`. La p-valeur bilatérale est
la part des `2^k` ordres dont l'écart est au moins aussi grand : tous
comptés jusqu'à 12 blocs, sinon 4 000 tirés et `(1 + au moins aussi
grands) / 4 001` (Phipson et Smyth 2010). La correction ne dépend pas de
l'ordre : le test reste exact.

**La règle d'arrêt, annoncée d'avance** : contrôles à 25, 50 et 75 % des
blocs prévus, où l'essai ne conclut que si `p < 0,001` (Haybittle-Peto),
puis à 100 %, où il conclut si `p < 0,05`. Entre deux contrôles rien
n'est dit de l'écart : un coup d'œil à chaque post gonflerait les fausses
alertes. Tant qu'il ne conclut pas : « Pas encore concluant, il faut
N posts de plus », N les posts prévus pas encore publiés, et combien
attendent leurs vues à J+7, et le dernier contrôle passé avec sa p-valeur.

**Le verdict** dit l'effet de B face à A, `exp` de l'écart des moyennes,
ses intervalles à 80 et 95 % d'après l'écart type des deux moyennes
(variance commune), et le **mot** de SV-457 (§3.2) tiré de `P(effet > 1)`.
Un essai randomisé peut dire « solide » et **« cause »** : « « Interdiction »
cause ×1,4 des vues de « Question directe », essai randomisé sur 24 blocs
(p = 0,003) ». C'est justifié parce que l'ordre a été tiré : rien de ce
qui fait les vues n'a choisi quel post porterait la variante. Un essai
complet sans p < 0,05 dit « Pas d'écart prouvé sur les N posts prévus :
B fait entre ×0,9 et ×1,2 des vues de A à 95 %. Un écart de ×1,3 aurait été
vu 8 fois sur 10. »

Un essai **n'entre pas au registre** des fausses découvertes (§3.1) : un
test annoncé d'avance avec son propre risque α, pas un écart cherché
parmi des centaines ; l'y inscrire diluerait les deux.

### 13.4 Les Trial Reels

Un essai d'Instagram peut se publier en **paires de Trial Reels** (case
« En Trial Reels, par paires », pour un compte Instagram) : les deux
variantes ensemble, montrées d'abord à des non-abonnés, l'ordre de la
paire (AB ou BA) tiré comme un bloc. L'analyse est la même, par paires :
le test retourne chaque paire.

Où ils apparaissent (recherche du 25/12/2026) :

- **Buffer** les publie : `createPost` accepte
  `metadata.instagram.trialReelGraduationStrategy` (`manual` ou
  `automatic`), et le même champ se relit sur `InstagramPostMetadata`, à
  côté de `type: reel` (<https://developers.buffer.com/reference.html> ;
  changelog Buffer du 7/10/2026). Aucune métrique propre aux essais : les
  `metrics` génériques du post. Svarog ne demande pas encore ce champ à
  Buffer ; un Trial Reel lui arrive comme un Reel, et se marque par son
  ordre de publication comme tout post.
- **L'API Graph d'Instagram** les publie (`trial_params.graduation_strategy`,
  `MANUAL` ou `SS_PERFORMANCE`, changelog Meta du 3/12/2025) mais ne les
  distingue pas en lecture : `media_product_type` vaut `REELS`.
- **L'export de Meta Business Suite** : aucune source ne dit qu'une colonne
  les marque, ni même qu'ils y figurent. Non vérifié sur un fichier.
- Leurs chiffres viennent vers 24 h (Meta, décembre 2024), le partage
  automatique se décide sur 72 h ; l'essai les juge à J+7 comme les
  autres posts, partagés ou non aux abonnés : le partage est une
  conséquence des vues, il ne fausse pas la comparaison des deux variantes
  d'une paire.

### 13.5 Quoi essayer ensuite

Un **Thompson « top-two »** (Russo 2016, `trial/next.rs`) sur les effets
démêlés tous réseaux du modèle (§4) : pour chaque facteur décidable,
chaque niveau tire dans sa loi a posteriori, normale en log, centrée sur
`ln(effet)`, d'écart type `(ln haut₉₅ − ln bas₉₅) / (2 × 1,96)` ; le meilleur
tirage est le meneur, on retire (50 fois au plus) jusqu'à ce qu'un autre
gagne, le challenger. Sur **2 000 tours**, la paire la plus tirée est
l'essai du facteur. Top-two cherche à identifier le meilleur niveau, pas à
jouer le meilleur connu. Semé par le jour de l'analyse.

**Ce qu'il apprendrait**, dit à l'écran : la chance aujourd'hui que le
meneur fasse mieux, `Φ(Δ / s)`, et la chance que les deux s'écartent d'au
moins 15 %, `Φ((Δ − ln 1,15) / s) + Φ((−Δ − ln 1,15) / s)`,
`s = √(s₁² + s₂²)` (les deux effets lus comme indépendants, une
approximation). Les facteurs se rangent par cette seconde chance ; une
paire déjà tranchée (`P ≥ 0,90`) ou qui a moins de 2 chances sur 10 de
s'écarter de 15 % n'est pas proposée ; **au plus 3**. Sur les posts de la
capture, le modèle rétrécit fort ses effets et ne propose rien : l'écran
le dit.

### 13.6 Mesuré

`insight/tests/trial.rs`, 1 000 essais simulés par cas, semés : un compte
de 40 posts d'histoire, puis l'essai, un post par jour ; l'ordinaire grandit
de 0,4 % par jour, sa médiane glissante le mesure à 15 % près (écart type
en log), les vues s'en écartent d'un bruit log-normal d'écart type 0,5 ;
B fait ×1,5 (l'écart visé) ou ×1 les vues de A. Le bruit est mesuré sur
l'histoire, le nombre de posts en sort (une trentaine par variante), la règle
d'arrêt est suivie contrôle par contrôle.

| Essai | Conclut | Annoncé |
|---|---|---|
| ABBA, sans effet | **50 sur 1 000** (32 à tort vers A, 18 vers B) | au plus 5 % |
| ABBA, effet ×1,5 | **813 sur 1 000**, aucun dans le mauvais sens | 80 % |
| Trial Reels, sans effet | **53 sur 1 000** | au plus 5 % |
| Trial Reels, effet ×1,5 | **799 sur 1 000**, aucun dans le mauvais sens | 80 % |

L'erreur type de 1 000 tirages est de 0,7 point à 5 %, 1,3 point à 80 %.
Deux analyses du même essai disent la même chose ; le plan, l'ordre, le
tirage des permutations et le Thompson sont semés.

## 14. Où on décroche dans le montage (SV-464)

La recommandation 7 de `recherche-moteur-2026.md` : la courbe de rétention
seconde par seconde d'un post, croisée avec les gestes de son montage. Le
code : `svarog_timeline::moments` (les gestes), `insight/export/curve.rs`
(le fichier de courbe), `insight/engine/drops/` (les décrochages et
l'étude d'événements), `insight/curves.rs` (ce que la timeline reçoit).

### 14.1 La courbe d'un post

Aucun réseau n'exporte la courbe par seconde dans un fichier depuis son
interface (`exports-reseaux.md`, « La courbe de rétention seconde par
seconde ») : elle s'importe **post par post**, dans la fiche du post
ouvert (« Importer la courbe… »), parce qu'un fichier de courbe ne dit pas
de quel post il s'agit. Le format est un CSV à deux colonnes, temps et
part restée ; les noms des champs de l'API `YouTube` Analytics
(`elapsedVideoTimeRatio`, `audienceWatchRatio`) et du Business API de
`TikTok` (`second`, `percentage`) se lisent aussi. La courbe est ramenée à
un point par seconde depuis 0, interpolée entre les points du fichier, et
gardée dans le fichier de Diffusion (`Archive.curves`).

### 14.2 Les gestes

Une seule implémentation dans le domaine, `Gestures` ; Diffusion la nourrit
du texte du `.svarog` publié (`insight/project/moments.rs`) :

| Geste | Instant |
|---|---|
| coupe | le début d'un clip actif d'une piste vidéo |
| titre | le début d'un calque d'une piste de textes |
| musique | le début d'un clip d'une piste dont le nom dit la musique (`musi`, `music`, `bgm`) |
| silence | la fin d'une réplique des sous-titres suivie d'un trou d'au moins 0,7 s ; sans sous-titres, entre deux clips d'une piste de voix |

Ce qui commence avant 1/20 s (le premier plan, la musique de fond) n'est
pas un geste. Un silence au milieu d'un clip de voix sans sous-titres ne se
voit pas : le détecteur de SV-429 demanderait le son.

### 14.3 Les décrochages d'un post

La courbe se lit en taux de départ, `h(t) = 1 − R(t+1)/R(t)`. La **pente
attendue** à `t` est la médiane des départs des secondes entières à 1,5 à
4,5 s de part et d'autre (au moins trois) : elle suit la descente propre à
la vidéo sans demander d'autres courbes du compte. Un **décrochage** est
une seconde où le départ fait au moins deux fois cette pente et coûte au
moins 3 points de spectateurs ; de plusieurs secondes de suite, la plus
coûteuse. Les **deux premières secondes** (le défilement et sa traîne, que
§12.2 mesure déjà) et les deux dernières ne comptent pas. Chaque
décrochage nomme les gestes tombés dans la seconde qui l'entoure.

### 14.4 L'étude d'événements

**Sur un post** (`drops/excess.rs`), pour chaque genre de geste : la
médiane, en log, de `(h + 0,002) / (pente + 0,002)` sur les secondes de la
courbe qui suivent un geste de ce genre, moins la même médiane sur ses
secondes sans aucun geste (au moins trois). Le post est son propre témoin :
ce qui fait partir ses spectateurs partout s'annule.

- La seconde qui suit un geste à `t` recouvre deux secondes de la courbe ;
  le geste prend celle qu'elle recouvre le plus, et **touche** les deux.
  Une seconde qu'un geste d'un autre genre touche aussi est écartée ; une
  seconde « sans geste » n'est touchée par aucun. Interpoler entre les
  points étalait le départ d'une coupe sur la seconde d'après : les titres
  tombés juste après une coupe qui fait partir étaient retenus (×1,3).
- **Sur tous les posts** (`drops.rs`, `drops/signed.rs`) : l'effet est
  `exp(médiane des écarts)`, ses intervalles d'un bootstrap semé de la
  médiane (500 tirages) ; sa p-valeur, du **test des signes**, exact :
  autant d'écarts positifs que négatifs sous « pas d'effet ». Il ne suppose
  pas les écarts symétriques, ce que le test des rangs signés supposerait :
  un post qui n'a qu'un geste d'un genre donne un écart d'une seule
  seconde, dont la loi est penchée. Mesuré : quand la courbe s'interpolait
  encore, les rangs signés retenaient des musiques « solides » sans aucun
  effet dans 2 tirages sur 40 ; les signes dans aucun.
- Tous réseaux, puis par réseau ; au moins 5 posts qui montrent le geste.
  Chaque p-valeur est **inscrite au registre commun** (§3.1) et jugée par
  Benjamini-Hochberg avec les autres écarts. Retenu s'il passe, dépasse
  15 % et est au moins « probable ».
- **« Solide » est permis**, là où un écart facteur par facteur s'en tient
  à « probable » (§3.2) : chaque post se compare à lui-même et l'instant
  d'un autre geste est écarté. Ce qui se passe à l'image à ce moment-là,
  que le montage ne nomme pas, reste confondu : les phrases disent « va
  avec », jamais « fait partir ».

### 14.5 À l'écran

- **La fiche d'un post**, carte « Rétention seconde par seconde » : le
  bouton d'import, la courbe, ses décrochages (« 0:12 · −6 points en une
  seconde · juste après une coupe »).
- **L'Analyse**, carte « Où on décroche dans le montage », sous l'accroche :
  les excès retenus, tous réseaux d'abord, chacun sa barre d'intervalle,
  son mot et sa phrase (« Après un silence — va avec ×1,6 de départs dans
  la seconde qui suit, 204 posts ») ; en pied, les posts, les écarts testés
  et retenus, et « va avec ne veut pas dire fait partir ». Sous 5 posts,
  ce qu'il manque. Le rapport pour l'agent en reprend les lignes.
- **La timeline** (`window/retention.rs`, une bande à part au-dessus de la
  règle) : pour le projet ouvert, la courbe de ses deux posts les plus
  récents, étirée de sa plus basse à sa plus haute après la première
  seconde ; chaque décrochage, un repère rouge à son instant, dit au survol
  ce qu'il a coûté, face à quelle pente et après quel geste ; un clic pose
  la tête de lecture sur la trame de cet instant. Diffusion envoie les
  courbes à la fenêtre comme ses constats (`Tabs::curves`,
  `Window::know_curves`), la fenêtre garde celles de son projet
  (`Window::know_project`). Sans courbe importée, rien ne s'ajoute.

### 14.6 Mesuré

`insight/tests/drops.rs` : 40 posts de 20 à 60 s sur deux réseaux, un
départ de 30 % dans la première seconde, puis `1,2 % + 5 % · e^(−t/6)` par
seconde, chaque seconde multipliée par un bruit log-normal d'écart type
0,35 ; des coupes tous les 2 à 5 s, deux titres, une musique sur trois
posts, trois silences ; la part restée intégrée au dixième de seconde,
relevée à chaque seconde au dixième de point et écrite en CSV à la
française, lue par le lecteur de fichiers de courbe.

| Cas | Tirages | Résultat |
|---|---|---|
| un silence double les départs de la seconde qui suit | 20 | silence retenu **20 fois sur 20**, effet tous réseaux de ×1,41 à ×1,97 (médiane ×1,71) ; aucun autre geste retenu |
| aucun geste ne fait rien | 40 | **1 tirage sur 40** retient un geste (384 écarts testés en tout) |
| une coupe fait ×2,5 | 1 | coupe retenue « solide », ×2,03 (×1,88 à ×2,19 à 95 %) ; titres non retenus |

L'effet mesuré reste sous l'effet simulé : la seconde qui suit un geste
tombe à cheval sur deux secondes de la courbe, et celle qu'il prend n'en
recouvre en moyenne que les trois quarts. Benjamini-Hochberg tient la part
des fausses découvertes parmi les retenus sous 10 % ; sans aucun effet, un
tirage sur 40 en retient une, sous les 10 % de tirages qu'il admet.

## Limites

- La relève ne passe que quand on regarde Diffusion : un post dont
  personne n'a ouvert la page dans sa première heure n'a pas de vues à
  +1 h, et n'entre ni dans la prévision à cet âge ni dans son histoire
  rejouée. Entre deux relevés espacés, la vitesse est lissée.

- Un post que la relève a vu pour la première fois après J+7 (les posts
  publiés avant que l'histoire existe) garde ses vues ramenées au mieux
  par ses deux premiers relevés : il peut rester au-dessus de ses vues
  réelles à J+7.

- Les vues viennent de Buffer (SV-435) : un réseau qui ne les rend pas
  laisse ses posts sans performance relative.
- Rétention, revisionnages et sources de trafic ne viennent que des
  exports importés (SV-440) : un réseau sans export que Svarog lise
  (LinkedIn, X) n'en a pas, et l'écran le dit.
- Les décrochages ne lisent que les courbes importées à la main, post par
  post (§14.1), et les gestes que le projet nomme : un changement de
  sujet, un geste à l'image, une voix qui s'arrête au milieu d'un clip
  sans sous-titres ne s'y voient pas, et vont avec les départs qu'on prête
  aux gestes voisins.
- Corrélation, pas causalité : un constat dit ce qui est allé avec plus de
  vues sur ces posts-là, pas ce qui les a causées. Seul un essai
  randomisé (§13) dit « cause ». Démêlé ne veut pas dire
  causal : le modèle ne tient compte que des facteurs qu'il connaît ; ce
  qu'il ne voit pas (le sujet du moment, une collaboration) peut encore
  aller avec un facteur. Les suggestions sont des
  pistes à éprouver.
- Rien ne dit les tendances extérieures (sons, sujets du moment) : Buffer
  ne les donne pas ; `algorithmes-2026.md` dit ce qu'on en sait par
  ailleurs.
