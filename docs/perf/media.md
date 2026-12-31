# Performance — crate `media`

Mesures des opérations du crate `media` face aux budgets de
`docs/INGENIERIE.md` § 4.2. Chaque ligne dit comment elle a été obtenue ;
une mesure sans procédure ne vaut rien.

## Extraction d'une trame (`FfmpegFrameSource::frame_at`, SV-055)

Budget de référence : `preview_frame` 1080p, cache froid, depuis proxy,
< 300 ms. Il s'applique à l'outil MCP (SV-149) sur un proxy 540p (SV-056)
avec le cache de trames (SV-181). L'adaptateur de SV-055 est le premier
étage de ce chemin : il travaille ici **sur la source**, sans proxy ni cache.
Ces lignes fixent le point de départ, pas la tenue du budget.

Procédure : `just fixtures`, puis

```bash
rm -f target/perf/media-frames.log
for i in 1 2 3 4 5 6 7 8 9 10; do
  cargo nextest run -p svarog-media --test frames --test-threads 1 --cargo-profile release
done
sort target/perf/media-frames.log
```

Chaque appel de `frame_at` des tests d'intégration écrit une ligne
(opération, fixture, classe, instant, ms). `--test-threads 1` : deux
décodages 1080p en parallèle se volent les cœurs, et c'est la latence d'un
appel seul qu'on mesure. Profil `release` : en `dev`, la lecture des huit
mébioctets d'une trame native double la mesure.

| Opération | Fixture | Classe | Instant | ms (min / médiane, n) | Machine |
|---|---|---|---|---|---|
| `frame_at` | `testsrc-1080p-10s.mp4` | `Native` (1920×1080) | 5 s | 368 / 603, n = 20 | A |
| `frame_at` | `testsrc-1080p-10s.mp4` | `Thumbnail` (320×180) | 5 s | 340 / 619, n = 10 | A |
| `frame_at` | `testsrc-4k-5s.mp4` | `Proxy` (960×540) | 2 s | 642 / 948, n = 10 | A |

Références en ligne de commande, même machine, même session (min de 8) :

| Commande | ms |
|---|---|
| `ffmpeg -version` (coût d'un lancement) | 117 |
| `ffprobe -v error -print_format json -show_format -show_streams` sur la 1080p | 137 |
| `ffmpeg -ss 4 -i 1080p -ss 1 … -s 1920x1080 pipe:1` | 312 |
| `ffmpeg -ss 4 -i 1080p -ss 1 … -s 320x180 pipe:1` | 299 |
| `ffmpeg -ss 1 -i 4k -ss 1 … -s 960x540 pipe:1` | 624 |

Machine A : AMD Ryzen 5 5600H (6 cœurs, 12 fils), 24 Gio, Windows 11 Home,
ffmpeg 9.0.1 (gyan.dev, full build), Rust 1.98.1. Mesuré le 2026-09-14 avec
la machine à ~50 % de charge (machine virtuelle et autres tâches en cours) :
d'où l'écart entre le minimum et la médiane ; le minimum est le plancher de
cette machine, la médiane ce qu'un poste chargé voit.

Lecture :

- Deux lancements de processus par trame (ffprobe puis ffmpeg) coûtent à eux
  seuls ~250 ms sous Windows, avant tout décodage. La sonde est là pour les
  dimensions de la source et pour refuser un instant hors durée ; c'est le
  premier poste à faire disparaître (description déjà connue de l'index, ou
  port qui la reçoit).
- Sur la 1080p, ffmpeg décode depuis l'unique image clé (à 0 s) jusqu'à 5 s :
  125 trames H.264. Un proxy 540p à groupe d'images court (SV-056) réduit ce
  poste ; un pool de processus (SV-184) et la FFI (§ 2.5, second temps)
  suppriment le lancement.
- `Native` et `Thumbnail` se tiennent à ~30 ms : le transfert de huit
  mébioctets par le tuyau pèse peu face au décodage et au lancement.
