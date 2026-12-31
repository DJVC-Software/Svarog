# Performance — crate `render`

Mesures des opérations du crate `render` face aux budgets de
`docs/INGENIERIE.md` § 4.2. Chaque ligne dit comment elle a été obtenue ;
une mesure sans procédure ne vaut rien.

## Aperçu d'une trame (`FramePreview::render_frame`, SV-082)

Budget de référence : `preview_frame` 1080p, cache froid, depuis proxy,
< 300 ms. Il s'applique à l'outil MCP (SV-149), avec le proxy (SV-056) et
le cache de trames (SV-181). **SV-082 ne le tenait pas** : l'adaptateur
compilait le segment entier et lisait le média **à sa résolution native,
depuis le début du fichier**, sans `-ss` d'entrée (SV-288) et sans proxy.

**SV-287 le tient en 480 px sur la 1080p ; sur la 4K, il est dans le
bruit.** Il faut les deux moitiés de cette phrase, et la seconde est la
plus utile :

- **En 480 px sur la fixture 1080p**, 238 / 242 ms à `t = 9 s` depuis le
  proxy contre 381 / 392 depuis la source. Le budget est tenu, avec
  60 ms de marge.
- **Mais une source 1080p ne reçoit jamais de proxy** sous la politique
  livrée — `ProxyRule::WhenLargerThan { height: 1080 }` teste
  `height > limit` (`media/src/service/policy.rs`). La ligne ci-dessus
  est donc mesurée sur un proxy écrit **à la main**, comme
  `ProxyRule::Always` le ferait, et elle ne décrit aucun projet livré tel
  quel.
- **Sur la 4K — la seule population que le moteur proxifie —, le budget
  ne peut pas être déclaré tenu** : 308 / 315 ms à `t = 4 s` en 480 px,
  contre 757 / 769 depuis la source. Le proxy divise la latence par 2,4
  et la laisse **à cheval sur les 300**. C'est ce que **SV-291** va
  chercher.
- En **pleine résolution** le proxy est **écarté** — l'agrandir
  inventerait des pixels —, et la ligne 1920 × 1080 ne gagne rien.

Le seek d'entrée (SV-288) et le cadre réduit (SV-291) sont les deux
leviers qui restent.

**« À cheval » est une mesure, pas une prudence.** Trois exécutions de
la procédure ci-dessous donnent, pour la cellule 4K depuis le proxy,
**291 / 294**, **308 / 315** et **330 / 340** ms — la ligne des 300 tombe
au milieu. Aucune de ces trois sessions ne permet donc de conclure, dans
un sens ni dans l'autre : ce qui se lit d'une table est l'écart entre
deux colonnes de la **même** exécution, jamais un absolu comparé à un
seuil pris ailleurs. L'écart, lui, ne bouge pas : le proxy retire à
chaque fois entre 2,4 et 2,5 fois la latence.

Procédure : `just fixtures`, puis

```bash
rm -f target/perf/render-frames.log
for i in 1 2 3 4 5 6 7; do
  cargo nextest run -p svarog-render --test preview --test-threads 1 \
    --cargo-profile release -E 'test(the_latency_of_a_preview_is_measured_and_recorded)'
done
sort target/perf/render-frames.log
```

`the_latency_of_a_preview_is_measured_and_recorded`
(`crates/render/tests/preview/latency.rs`) écrit une ligne par appel
(opération, fixture, disposition, **origine**, instant, ms).
`--test-threads 1` : deux décodages 1080p en parallèle se volent les
cœurs, et c'est la latence d'un appel seul qu'on mesure. Profil
`release` : en `dev`, la lecture des huit mébioctets d'une trame native
double la mesure.

**Les deux origines sont mesurées dans la même exécution, entrelacées
instant par instant** (SV-287) : le test appelle `render_frame` sur
l'index nu puis sur le même index dont l'entrée porte son proxy. Une
mesure « avant » prise dans une autre session ne dirait rien — mesuré,
le même binaire sur la même fixture rend 348 / 356 ms à `t = 9 s` en
480 px un soir et 520 / 547 une heure plus tôt, le poste portant alors
trois machines virtuelles et deux navigateurs. Ce qui se lit d'une table
est l'**écart entre deux colonnes de la même exécution**, jamais le
nombre absolu.

La timeline est un clip unique de la fixture entière, à 25 i/s dans le
cadre de sa propre résolution : l'aperçu n'y a ni coupe, ni trou, ni
calque à monter, et ce qui se mesure est donc le **plancher** du chemin.
Son segment fait toute la durée, donc la fenêtre compilée aussi.

**Les deux fixtures du dépôt y passent, et il en faut deux.** La 1080p
porte la croissance en `t` — une seule image clé, à 0 s. La 4K est la
**seule population que la politique livrée proxifie**, donc la seule que
SV-287 serve pour de vrai : une ligne de proxy mesurée sur la 1080p
seule décrirait un fichier que le moteur n'écrit pas.

La table porte les **deux origines**. Les cellules vides de la pleine
résolution ne sont pas une omission : `FrameScale::Full` ne lit
**jamais** un proxy 540p sur un cadre 1080p, il faudrait l'agrandir. Les
deux colonnes viennent de la même exécution, entrelacées.

| Opération | Fixture | Disposition | Instant | depuis source | depuis proxy | Machine |
|---|---|---|---|---|---|---|
| `render_frame` | `testsrc-1080p-10s.mp4` | 1920 × 1080 | 1 s | 185 / 194 | — (écarté) | A |
| `render_frame` | `testsrc-1080p-10s.mp4` | 1920 × 1080 | 5 s | 392 / 402 | — (écarté) | A |
| `render_frame` | `testsrc-1080p-10s.mp4` | 1920 × 1080 | 9 s | 600 / 617 | — (écarté) | A |
| `render_frame` | `testsrc-1080p-10s.mp4` | 480 × 270 | 1 s | 144 / 151 | **109 / 116** | A |
| `render_frame` | `testsrc-1080p-10s.mp4` | 480 × 270 | 5 s | 258 / 276 | **169 / 179** | A |
| `render_frame` | `testsrc-1080p-10s.mp4` | 480 × 270 | 9 s | 381 / 392 | **238 / 242** | A |
| `render_frame` | `testsrc-4k-5s.mp4` | 480 × 270 | 4 s | 757 / 769 | **308 / 315** | A |

Min / médiane de n = 7 par cellule ; n = 14 en pleine résolution, les
deux index y rendant la même chose. Mesuré le 2026-09-25, le proxy écrit
par `FfmpegProxyMaker` sous `ProxyPolicy::default()` — 960 × 540 pour la
1080p, 250 trames, 25 i/s.

**Toute la table sort du port**, par la procédure ci-dessus et par elle
seule : `BENCHES` (`crates/render/tests/preview/latency.rs`) porte les
deux fixtures, et chaque cellule est une ligne de
`target/perf/render-frames.log`. Aucune n'est reprise d'un banc hors
`cargo`.

**Quatre exécutions de la même procédure, et ce qu'elles disent.** La
session de la livraison de SV-287 donnait 137 / 140, 238 / 247 et
348 / 356 pour la colonne source en 480 px, et 105 / 108, 161 / 170,
217 / 226 pour le proxy ; une reprise du même jour, poste plus chargé,
142 / 146, 248 / 252, 355 / 364 et 109 / 114, 168 / 172, 225 / 230 ; une
troisième, sous une charge plus lourde encore, monte les absolus de
14 % — 397 / 413 et 261 / 269 à `t = 9 s` ; la table ci-dessus est la
quatrième. **L'écart, lui, tient** : à `t = 9 s` en 480 px, le proxy
retire 131, 130, 136 puis 143 ms selon la session, et le rapport reste
entre 1,55 et 1,60. C'est ce que la note ci-dessus annonce — deux
exécutions ne se comparent que colonne à colonne — et c'est pourquoi
**un budget comparé à un absolu ne se conclut pas d'une session**.

**Le budget de SV-149 en 480 px : 238 / 242 ms pour 300 sur la 1080p,
308 / 315 sur la 4K.** Tenu d'un côté, à cheval de l'autre, et la 4K est
le côté qui compte — c'est la seule source qu'un projet livré verra
proxifiée. Il n'est pas tenu non plus en pleine résolution, et ce
ticket-ci n'y peut rien : un proxy 540p ne remplit pas un cadre 1080p
sans inventer des pixels. La table de SV-082, prise dans une autre
session encore, donnait 154 / 158, 264 / 272 et 384 / 387 pour la
colonne « source » en 480 px : c'est le **même code** sur le même poste,
une charge différente. Voir la procédure ci-dessus.

Et la **même mesure sans `-frames:a 1`** sur la sortie audio jetée, même
session, même binaire par ailleurs. C'est elle qui a fait poser l'option,
et elle dit ce que la fenêtre plus longue coûterait sans :

| Disposition | 1 s | 5 s | 9 s |
|---|---|---|---|
| 1920 × 1080 | 625 / 630 | 620 / 630 | 630 / 637 |
| 480 × 270 | 390 / 405 | 394 / 409 | 398 / 408 |

Références en ligne de commande, même machine, même session (min / médiane
de 8) :

| Commande | ms |
|---|---|
| `ffmpeg -version` (coût d'un lancement) | 35 / 36 |
| `ffprobe -v error -print_format json -show_format -show_streams` sur la 1080p | 43 / 47 |
| `ffmpeg -ss 0 -i 1080p -ss 1 … -s 1920x1080 pipe:1` (la forme de `FrameSource`, t = 1 s) | 162 / 169 |
| `ffmpeg -ss 4 -i 1080p -ss 1 … -s 1920x1080 pipe:1` (t = 5 s) | 238 / 247 |
| `ffmpeg -ss 8 -i 1080p -ss 1 … -s 1920x1080 pipe:1` (t = 9 s) | 339 / 351 |

Machine A : AMD Ryzen 5 5600H (6 cœurs, 12 fils), 24 Gio, Windows 11 Home,
ffmpeg 9.0.1 (gyan.dev, full build), Rust 1.98.1. Mesuré le 2026-09-24.

### Depuis proxy (SV-287, livré)

Le graphe est celui du compilateur **à la lettre** — celui que la table
ci-dessus mesure, mot pour mot, et `the_graph_is_the_same_word_for_word_only_its_inputs_move`
le garde —, la seule différence étant le fichier que `-i` ouvre : le
proxy 540p de la fixture à la place de sa source, écrit par
`FfmpegProxyMaker` sous la `ProxyPolicy` par défaut (`scale=-2:540`,
`libx264 veryfast crf 28`, audio recopié). Sur la 1080p — 960 × 540,
250 trames, 25 i/s, 220 Kio contre 352 ; sur la 4K, le même 540p tiré
de 3840 × 2160.

**Ce que l'aperçu gagne, et où il s'arrête** (les deux colonnes de la
table ci-dessus, en écart) :

| Fixture | Disposition | Instant | source | proxy 540p | gain |
|---|---|---|---|---|---|
| 1080p | 480 × 270 | 1 s | 144 / 151 | **109 / 116** | −35 / −35 |
| 1080p | 480 × 270 | 5 s | 258 / 276 | **169 / 179** | −89 / −97 |
| 1080p | 480 × 270 | 9 s | 381 / 392 | **238 / 242** | −143 / −150 |
| 4K | 480 × 270 | 4 s | 757 / 769 | **308 / 315** | −449 / −454 |
| 1080p | 1920 × 1080 | tous | 185 → 600 | **jamais lu** | — |

**C'est sur la 4K que le proxy paie le plus, et c'est là que le budget
reste à cheval** : il retire 449 ms — la latence est divisée par 2,4 —
et il en reste 308 pour 300. Ce qui demeure est l'agrandissement
960 × 540 → 3840 × 2160 que `compile/clip.rs::fit` impose avant le
`select`, et c'est l'objet de **SV-291**.

### L'écart en pixels, et ce qu'il n'est pas

Mesuré par `the_gap_with_the_source_is_bounded_and_smaller_than_a_neighbouring_frame`
(`crates/render/tests/preview/proxy.rs`), à `t = 9 s` en 480 × 270, sur
les 518 400 octets RGBA de la trame :

| Comparaison | Σ des carrés | max de canal | PSNR | octets différents |
|---|---|---|---|---|
| proxy / source, 480 × 270 | 905 300 | **43** | **45,710 dB** | 12,3 % |
| source `n = 226` / source `n = 225` | 1 639 045 | **15** | 43,132 dB | — |
| proxy **agrandi** en 1920 × 1080 (refusé) | 360 186 380 | **213** | 31,755 dB | — |

**Trois lectures, et la deuxième ligne est la plus utile des trois.**

- Un aperçu **décalé d'une trame** est, sur cette fixture, *plus proche*
  de la source au maximum de canal (15 contre 43) et à peine plus loin en
  PSNR (43,1 contre 45,7). Un test qui n'aurait posé que « PSNR ≥ 40 dB
  et max ≤ 64 » **ne peut donc pas échouer** sur ce défaut-là. Ce qui
  sépare est la somme des carrés — 905 300 contre 1 639 045 —, et le
  test mesure son plancher **dans la même exécution** : aucun
  vérificateur ne partage la constante que le code produit.
- La troisième ligne dit de quoi « ne pas grandir en silence » parle :
  31,8 dB et un canal à 213 sur 255. Elle est obtenue en **désactivant**
  la garde de `ffmpeg/frame/proxies.rs` ; avec elle, la trame pleine
  résolution est identique **octet pour octet** à celle de la source
  (Σ = 0), ce que `a_full_frame_never_enlarges_the_proxy` asserte.
- Les deux premiers chiffres **corrigent** ce que la conception de ce
  ticket avait publié ici : 44,46 dB et 30,50 dB, mesurés à ~1,25 dB
  près par un banc hors `cargo`. Les valeurs ci-dessus sortent du port
  lui-même.

### Ce que ce ticket ne rend pas

- **La pleine résolution n'y gagne rien**, par construction.
- **`Width(1280)`** — le `large` que SV-149 publie — non plus : sur un
  cadre 1080p il demande 720 lignes, et le proxy n'en a que 540. La
  garde mord sur une taille déjà annoncée.
- **Un projet 1080p sur sources 1080p n'a aucun proxy** sous la politique
  livrée : `ProxyRule::WhenLargerThan { height: 1080 }` teste
  `height > limit`. La table ci-dessus est obtenue en écrivant le proxy
  explicitement, comme `ProxyRule::Always` le ferait. C'est un écart du
  ticket, consigné dans le journal des tickets.
- **Le budget de SV-149 ne peut pas être déclaré tenu sur la 4K**,
  c'est-à-dire sur la seule population que la politique par défaut
  proxifie : trois exécutions de la procédure ci-dessus y donnent
  291 / 294, 308 / 315 et 330 / 340 ms pour une ligne à 300. Le budget
  tombe au milieu du bruit du poste, qui déplace les absolus de 14 %
  d'une session à l'autre. Ce qui reste à gagner est l'agrandissement
  960 × 540 → 3840 × 2160 que `compile/clip.rs::fit` impose avant le
  `select`, et c'est **SV-291**.

Lecture :

- **La latence croît avec `t`, pas avec la trame.** La fixture n'a qu'une
  image clé, à 0 s : à 9 s, ffmpeg décode 225 trames H.264 avant celle
  qu'on veut. C'est le poste dominant, et c'est **SV-288** qui l'attaque —
  un `-ss` strictement avant le `-i` de l'entrée, ce que le graphe ne sait
  pas encore écrire. Les trois lignes de référence le chiffrent : la même
  extraction avec seek grossier coûtait 339 ms là où le graphe en coûtait
  563 dans la session qui a produit ces références ; la table ci-dessus,
  prise dans une autre session, en donne 600. Les deux nombres d'un
  rapport viennent de la même session, jamais de deux.
- **La fenêtre compilée est le segment entier, et elle ne coûte rien —
  à une condition.** `-frames:v 1` arrête la sortie image sur la trame
  que `select` retient, mais ffmpeg ne s'arrête que quand **toutes** ses
  sorties sont finies : la sortie audio jetée tirait le son des dix
  secondes, le démultiplexeur lisait tout le fichier, et le décodeur
  vidéo décodait tout avec lui. La latence était alors **plate à
  ~625 ms**, quel que soit `t` — trois fois le coût à `t = 1 s`. Avec
  `-frames:a 1` elle redevient proportionnelle à `t` — aux 192 / 397 /
  593 ms que mesurait la fenêtre courte de la première livraison de
  SV-082, et qui ne se comparent pas cellule à cellule à la table
  ci-dessus. Le segment entier est donc gratuit, et c'est cette option
  qui le rend gratuit.
- **La largeur demandée achète bien de la latence** : dans la table
  ci-dessus, 381 / 392 ms contre 600 / 617 à `t = 9 s` depuis la source,
  soit ~220 ms de moins pour 480 px. C'est le `scale` posé
  **après** le `select` qui la rend : redimensionner avant choisirait de
  redimensionner toutes les trames de la fenêtre. Mesuré dans l'autre
  ordre — `scale` posé avant `select` —, la même trame en 480 × 270
  coûtait **423 / 432 ms** à `t = 9 s` et 299 / 305 à `t = 5 s`, contre
  370 / 374 et 261 / 270 dans le bon ordre. Ces quatre nombres-là
  viennent de la fenêtre courte de la première livraison et n'ont pas été
  rejoués ; c'est leur **écart** qui décide de l'ordre, et il ne dépend
  pas de la longueur de la fenêtre.
- **Le budget de SV-149 est tenu en 480 px sur la 1080p — 238 / 242 ms
  à `t = 9 s` — et à cheval sur la 4K**, où il en coûte 308 / 315. C'est
  la 4K qui compte : elle est la seule population que la politique
  livrée proxifie. Il n'est pas tenu non plus en pleine résolution, où
  aucun proxy n'est lisible. Deux leviers restent : le seek d'entrée
  (**SV-288**), qui attaque la croissance en `t`, et le cadre réduit
  (**SV-291**), qui supprime l'agrandissement que le proxy paie encore.
- **Aucune épreuve ne tient ce budget.** `just check` ne juge qu'un
  plafond d'ordre de grandeur (20 s, `latency.rs::CEILING`) : un retour
  de 238 à 2 000 ms laisserait la barrière verte. Le budget se vérifie par
  la procédure ci-dessus, à la main ; l'automatiser est **SV-295**.
- **Le lancement d'un processus ne pèse presque rien ici** (35 ms) : sous
  Windows, l'aperçu ne lance **qu'un** processus, quand
  `FfmpegFrameSource` en lance deux (une sonde puis une extraction).

## Le bloc de chaîne d'un fondu (SV-289)

Depuis SV-289 la fenêtre d'aperçu n'est plus toujours le segment : dès
qu'un fondu l'ouvre ou le ferme, elle est le **bloc de chaîne** — d'une
frontière de pièce hors de toute emprise à la suivante
(`compile/single/chain.rs`). Ce que cela coûte, mesuré sur ce poste, par
le **port lui-même** (`FfmpegRenderer::render_frame`).

**Le banc est versé au dépôt** :
`crates/render/tests/preview/chain_cost.rs`, `#[ignore]`, joué par

```bash
cargo nextest run -p svarog-render --release \
    -E 'test(chain_cost)' --run-ignored all --no-capture
```

Une table de coût qu'aucun fichier ne produit n'est pas rejouable ; ces
deux-là le sont, ligne pour ligne, et une lecture qui les contredit se
règle en les rejouant.

Protocole : timeline 1920 × 1080 à 25 i/s, source `testsrc-1080p-10s.mp4`
(fixture du dépôt), clips d'une seconde lisant leur source depuis 1 s,
fondu `D = 1/2` s, trame prise sur la **dernière coupe fondue**,
disposition `Width(480)`, min / médiane de `n = 5`, profil `release`.
**Deux sessions le 2026-09-25** : la table ci-dessous est la seconde, la
première sert de contre-mesure aux deux cellules qui s'en écartent.

**Les trois colonnes sont entrelacées dans la même exécution**, et la
troisième n'est pas décorative : le budget de la ligne 5 de ce document
se dit « 1080p, cache froid, **depuis proxy**, < 300 ms ». Comparer une
colonne lue de la **source** à ce budget-là compare deux populations, ce
que SV-287 a précisément cessé de faire. Le **plancher** est la même
géométrie **sans aucun fondu**, fenêtre = segment.

### Montage entièrement fondu — le cas que le ticket nomme

| N fondus enchaînés | plancher | bloc, depuis source | bloc, depuis proxy | par maillon, plancher déduit — source | id., proxy |
|---|---|---|---|---|---|
| 1   | 142/144 | 293/297     | **199/204**   | 151 | 57  |
| 2   | 141/144 | 460/471     | 298/302       | 160 | 78  |
| 5   | 138/146 | 947/955     | 582/585       | 162 | 89  |
| 10  | 136/144 | 1712/1729   | 1047/1051     | 158 | 91  |
| 20  | 150/151 | 3281/3327   | 1961/1982     | 157 | 91  |
| 40  | 140/141 | 6518/6521   | 4122/4305     | 159 | 100 |
| 60  | 142/144 | 10414/10458 | 7632/7740     | 171 | 125 |
| 100 | 181/185 | 21747/22211 | 13713/13980   | 216 | 135 |
| 140 | 163/178 | **aucune trame** | 17580/18755 | — | 124 |
| 180 | 138/149 | **aucune trame** | 26434/27021 | — | 146 |

Les deux dernières colonnes sont un **calcul sur les deux précédentes**,
non une mesure de plus : `(min du bloc − min du plancher) ÷ N`, arrondi.
Le plancher est déduit parce qu'il ne dépend pas de `N` — c'est le
lancement du processus et la branche qu'aucun fondu n'allonge ; le
laisser dedans fait décroître la colonne à faible `N` et donne à croire
à un rendement d'échelle qui n'existe pas.

**Le coût est LINÉAIRE, ≈ 158 ms par maillon depuis la source sur ce
poste.** La colonne plancher déduit le dit : 151, 160, 162, 158, 157,
159 d'un maillon à quarante — plate à ±3 %. Un coût surlinéaire la
ferait croître. Le rapport au plancher, lui, croît bien (×2,1 à un
maillon, ×22 à vingt, ×120 à cent) — mais parce que le **plancher est
constant**, non parce que le coût par maillon augmente.

**Les deux dernières valeurs de cette colonne — 171 à soixante, 216 à
cent — ne se rejouent pas, et il ne faut pas y lire une croissance du
coût par maillon.** Une seconde session du même banc, le même jour,
mesure sur les mêmes profondeurs **172, 171, 170, 172** à vingt,
quarante, soixante et cent maillons, et **187** à cent quarante, qu'elle
rend encore. C'est la session publiée ci-dessus qui se dégrade à partir
de soixante, et son propre plancher le dit : **181 ms à cent maillons
contre ≈ 140 partout ailleurs**. La charge du poste entre dans les deux
colonnes à la fois, et c'est pourquoi la table porte le plancher de
chaque ligne plutôt qu'un plancher unique. Ce qui est mesuré, de un à
cent quarante maillons et sur deux sessions, est une **droite**.

Ce que le mécanisme décrit — « chaque maillon ajoute sa branche et son
propre décodage » — est exactement cette loi-là, et la réparation qu'une
loi linéaire appelle est un **cache par branche**, non une
restructuration du repli `xfade`.

**Le budget de 300 ms de SV-149 est tenu au premier maillon, et à lui
seul.** Lu de l'origine que le budget nomme — le proxy —, une trame de
montage entièrement fondu coûte **199 / 204 ms** à un maillon, sous les
300 avec ≈ 100 ms de marge, puis **298 / 302** à deux : le budget tombe
**à partir du deuxième maillon**, pas du premier. Lue de la source, la
même cellule coûte 293 / 297 ms et le verdict serait inverse dès le
deuxième chiffre — c'est la lecture qu'il ne faut pas faire.

**Le gain de SV-287 n'est pas annulé par le bloc : il tient.** Le proxy
retire 32 % du coût à un maillon, 39 % à dix, 40 % à vingt, 37 % à cent.
La crainte que SV-289 confiait à cette lentille — « un recul qui décode
tout le montage annulerait le gain de SV-287 » — est donc **réfutée** :
le gain est proportionnel au coût, et il grandit avec lui en valeur
absolue.

**Cette substitution mesure aussi la part du décodage d'entrée.** Le
graphe est identique des deux côtés — mêmes nœuds, même repli `xfade`,
même agrandissement imposé par `compile/clip.rs::fit` avant le
`select` —, seuls les `-i` changent. Retirer 32 à 40 % du coût en ne
changeant que l'entrée dit que le **décodage d'entrée** est le poste
dominant, et le filtrage le reste. C'est le chiffre qui départage les
trois options de SV-331.

### La falaise : au-delà d'une profondeur, il n'y a plus de trame

`ffmpeg/frame.rs::TIMEOUT` borne le processus d'aperçu à **30 s**.
Au-delà, l'aperçu ne rend pas une trame lente : il rend
`Error::Spawn { kind: TimedOut }`, dont le message — « lancer ffmpeg :
timed out » — nomme le **lancement** du processus pour ce qui est un
défaut de **profondeur de montage**. Mesuré : à **140 fondus
enchaînés**, la lecture depuis la source ne rend plus rien ; à 100 elle
rend encore, en 21,7 s. La falaise est donc entre 100 et 140 maillons
depuis la source, et au-delà de 180 depuis le proxy — qui rend encore,
en 26,4 s. Une session antérieure du même banc a mesuré 26,3 / 27,1 s à
140 maillons sans franchir le délai : la profondeur exacte dépend de la
charge du poste, la falaise non.

Un montage entièrement fondu de 141 clips d'une seconde fait 2 min 21 s.
Ce n'est pas un cas de laboratoire : c'est une géométrie de diaporama.
Ce que l'appelant de SV-149 reçoit alors est un refus qui parle de
ffmpeg, et qui ne lui dit ni que son montage est trop profond, ni qu'une
trame moins profonde se rendrait. **SV-331** le porte.

Aucune épreuve ne l'observe : `latency.rs::BENCHES` ne monte que deux
fixtures **sans fondu**, et son `CEILING` de 20 s est sous le seuil de
30.

### Montage à fondus espacés — et ce qu'un fondu SONORE change

Fondu une coupe sur deux **sur la piste image**, trame prise sur la
dernière coupe fondue ; le bloc vaut alors 2 s. La troisième colonne est
la **même géométrie dont l'image ne porte aucun fondu** et dont une
piste **son** en porte un sur **chaque** coupe — pose ordinaire d'un
montage.

| clips | plancher | bloc, image fondue une coupe sur deux | bloc, son fondu à chaque coupe |
|---|---|---|---|
| 6  | 135/139 | 299/302 | 541/568   |
| 12 | 134/136 | 295/296 | 1117/1124 |
| 22 | 135/138 | 298/299 | 2034/2061 |
| 42 | 133/136 | 296/299 | 4020/4052 |

**Colonne du milieu : ≈ ×2,2 le plancher, et plate en longueur de
montage.** Le coût croît avec la longueur de la chaîne
**ininterrompue**, jamais avec celle du montage. C'est ce qui écarte la
règle « fenêtre = `[0 ; durée)` dès que la piste porte un fondu » : elle
paierait le montage entier pour une trame que le mélange ne touche pas.

**Colonne de droite : la chaîne ininterrompue est celle de TOUTES les
pistes non muettes.** `Chain::of` collecte les emprises de chaque piste
non muette, et il le doit — c'est cet ensemble-là que
`transitions::refused` juge, donc l'inatteignabilité de
`Unsupported::TransitionAcrossWindow` en dépend. Un enchaîné sonore sur
chaque coupe porte donc la fenêtre **image** à `[0 ; durée)` : de ×4,0
le plancher à six clips à **×30 à quarante-deux**, là où la colonne du
milieu reste plate. Sur cette géométrie, la phrase de SV-331 « c'est la
longueur de la chaîne ininterrompue qui paie, jamais celle du montage »
reste vraie — mais la chaîne ininterrompue, elle, **est** le montage
entier. `chain/tests.rs::a_sound_fade_on_every_cut_widens_the_picture_block`
tient la propriété ; cette colonne en chiffre le prix.

**Aucune épreuve ne tient ces nombres**, pas plus que ceux du reste du
document : `latency.rs::CEILING` ne juge qu'un ordre de grandeur, et
l'automatisation est **SV-295**. Ce qui est versé ici est le **banc**,
pas une assertion : `chain_cost.rs` n'asserte que le rendu de sa
fixture, parce qu'un nombre de poste n'est pas un contrat.
