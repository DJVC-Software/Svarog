# Timeline — opérations sur 10 000 clips

Budget (docs/INGENIERIE.md § 4.2) : « opération de timeline sur 10 000
clips : < 1 ms, O(log n) ». Banc : `crates/timeline/benches/ops.rs`
(SV-046), joué par `just bench`, ou seul par
`cargo bench -p svarog-timeline --bench ops`.

## Machine de référence

| | |
|---|---|
| Processeur | AMD Ryzen 5 5600H, 6 cœurs / 12 fils, portable sur secteur |
| Mémoire | 24 Go |
| Système | Windows 11 Home 10.0.26200 |
| Toolchain | rustc 1.98.1 (48a229cea 2026-09-01), profil `bench` (`release`, sans assertions de débogage) |
| Harnais | criterion 0.8.2 sans `rayon` ni `plotters`, 100 échantillons, 3 s de chauffe, 5 s de mesure |
| Date | 2026-09-14 |

## Ce que le banc mesure

Fixture `fixtures::large(10_000)` : une piste vidéo, 10 000 clips d'une
seconde bout à bout sur `[0, 10 000)` s, base 48 kHz, sans transition ni
trou. Tout se joue au milieu de la timeline, en 5 000,5 s : l'instant
traverse le clip 5 000, et la moitié des clips le suit — le pire cas d'un
recul.

| Banc | Opération | Ce qui est chronométré |
|---|---|---|
| `clip_at` | `Track::clip_at(5 000,5 s)` | une recherche dans l'index par instant de début |
| `clips_in` | `Track::clips_in([4 999,5, 5 001,5))` | trois clips, dont deux entamés, consommés |
| `clips_at` | `Timeline::clips_at(5 000,5 s)` | toutes pistes, ici une seule |
| `segments` | `Timeline::segments()` | 10 001 bornes, 10 000 segments d'un clip |
| `insert` | `Timeline::insert` sans ripple | scission du clip 5 000, recul de 5 000 clips, pose |
| `overwrite` | `Timeline::overwrite` d'un clip d'une seconde | deux clips rognés, un posé |
| `split` | `Timeline::split(5 000,5 s)` | un retrait, deux poses, un identifiant neuf |
| `remove_clip` | `Timeline::remove_clip` du clip 5 000 | index par identifiant, puis index de la piste |

Les lectures partagent une timeline construite une fois. Chaque écriture
part d'une timeline fraîche, reconstruite hors du chronomètre à chaque
itération (`iter_batched_ref`) : la timeline ne se clone pas, elle porte son
générateur d'identifiants. La libération de la timeline usée est hors
chronomètre aussi.

## Mesures

Quatre passes le même jour, médiane de criterion par passe. La passe 2 a
partagé la machine avec d'autres commandes ; les passes 1, 3 et 4 étaient
seules. L'intervalle de confiance à 95 % d'une passe est serré (± 1 à 12 %) ;
c'est d'une passe à l'autre que les écritures bougent, jusqu'à × 1,6 sur
`insert` et `split` : un portable qui enchaîne les passes ne tient pas sa
fréquence. La colonne « retenu » est la pire des quatre passes : c'est elle
qui se compare au budget.

| Banc | Passe 1 | Passe 2 | Passe 3 | Passe 4 | Retenu | Budget | Tenu |
|---|---|---|---|---|---|---|---|
| `clip_at` | 172 ns | 174 ns | 122 ns | 143 ns | 174 ns | < 1 ms | oui |
| `clips_in` | 705 ns | 760 ns | 492 ns | 838 ns | 838 ns | < 1 ms | oui |
| `clips_at` | 116 ns | 131 ns | 127 ns | 150 ns | 150 ns | < 1 ms | oui |
| `segments` | 5,58 ms | 7,69 ms | 5,52 ms | 6,32 ms | 7,69 ms | < 1 ms | **non** |
| `insert` | 1,98 ms | 1,92 ms | 3,02 ms | 2,09 ms | 3,02 ms | < 1 ms | **non** |
| `overwrite` | 22,5 µs | 14,4 µs | 18,8 µs | 13,4 µs | 22,5 µs | < 1 ms | oui |
| `split` | 9,24 µs | 8,35 µs | 15,4 µs | 13,1 µs | 15,4 µs | < 1 ms | oui |
| `remove_clip` | 2,25 µs | 1,82 µs | 2,83 µs | 1,79 µs | 2,83 µs | < 1 ms | oui |

Dernière passe en entier (intervalle de confiance à 95 %, médiane au
centre) :

```
clip_at       time:   [137.58 ns 142.83 ns 147.76 ns]
clips_in      time:   [787.52 ns 838.38 ns 897.90 ns]
clips_at      time:   [145.61 ns 150.35 ns 155.81 ns]
segments      time:   [6.1742 ms 6.3172 ms 6.4769 ms]
insert        time:   [2.0649 ms 2.0947 ms 2.1257 ms]
overwrite     time:   [13.065 µs 13.382 µs 13.718 µs]
split         time:   [11.921 µs 13.137 µs 14.733 µs]
remove_clip   time:   [1.7277 µs 1.7897 µs 1.8556 µs]
```

## Écarts au budget

**`insert` dépasse le budget : 1,9 à 3,0 ms au lieu de < 1 ms.** C'est
l'écart annoncé par SV-032 : retrouver et scinder le clip traversé est
O(log n), mais le recul réindexe chaque clip qui commence après `at` —
O(k log n) pour `k` clips, 5 000 ici, les clés du `BTreeMap` étant des
positions absolues — et le plan de recul se calcule deux fois par piste,
au jugement puis à l'écriture. Chaque clip reculé coûte trois calculs
rationnels avec PGCD en `i128` (nouvelle position, puis son intervalle) et
une écriture dans l'index par identifiant. Tenir O(log n) demanderait des
positions relatives, un décalage par sous-arbre : décision à prendre sur
mesure (§ 4.1), dans le ticket d'optimisation SV-251, ouvert sur cette
mesure. Le banc ne mesure que l'insertion au milieu ; en fin de timeline,
`k` est nul et il ne reste que la pose.

**`segments` dépasse le budget : 5,5 à 7,7 ms.** L'opération est linéaire
par nature : elle rend un segment par clip, 10 000 ici, chacun avec sa
recherche du clip sous sa borne, son calcul de durée et son `Vec`. Le
budget « < 1 ms, O(log n) » est celui des opérations de montage ; il ne
peut pas s'appliquer à une lecture de la timeline entière. Le rendu par
segments (§ 4.3, levier 4) en est le seul consommateur, une fois par rendu.

Les six autres opérations tiennent le budget avec deux à trois ordres de
grandeur de marge. `overwrite` et `split` coûtent une dizaine de
microsecondes pour quelques accès à un `BTreeMap` : chaque intervalle de
clip se recalcule (`Clip::timeline_range`, deux PGCD), et une pose en
recalcule trois. C'est la structure qui tient O(log n), pas la constante.

## Rejouer

```
just bench
```

Le journal est dans `target/ci-logs/bench.log`, les échantillons dans
`target/criterion/` ; criterion y compare chaque passe à la précédente.
Sur secteur, machine seule ; et plusieurs passes plutôt qu'une, la
fréquence d'un portable bougeant d'une passe à l'autre.
