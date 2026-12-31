# Compatibilité — conteneurs et codecs

Ce que la sonde du crate `media` (`FfprobeProber`, SV-050) lit d'un fichier
selon son conteneur et le codec de ses flux, et ce que le test
`crates/media/tests/compat/` en garantit. Mesuré sur ffmpeg 9.0.1 (gyan.dev,
full build) ; la matrice vaut pour ffmpeg ≥ 7.0, la version minimale que
`FfmpegBinaries` exige au démarrage (SV-051).

La sonde ne regarde pas l'extension : elle rend le nom du démultiplexeur que
ffprobe a choisi d'après le contenu (`mov,mp4,m4a,3gp,3g2,mj2`,
`matroska,webm`, `mpegts`), alias compris. Les colonnes ci-dessous sont donc
des formes de fichier, pas des suffixes.

## Lecture du tableau

| État | Sens |
|---|---|
| **testé** | Le test écrit la combinaison par `ffmpeg -f lavfi` — deux secondes, un seul flux — et la sonde la relit : conteneur, durée à la tolérance près, codec du flux, dimensions ou fréquence. Sur un poste dont le ffmpeg n'a pas l'encodeur, le test dit la cellule non évaluée et passe : elle y vaut « attendu ». |
| **attendu** | ffmpeg sait relire la combinaison — même démultiplexeur et mêmes étiquettes de codec qu'une cellule testée — mais refuse de l'écrire : sans fixture, pas de test. Un fichier de cette forme venu d'un autre outil devrait passer ; un échec est un ticket. |
| **refusé** | Le conteneur ne porte pas ce codec : ffmpeg refuse de l'écrire, ou l'écrit en flux privé que ffprobe relit en `data` et que la sonde écarte. |

## Vidéo

| Codec | mp4 | mov | mkv | webm | mts |
|---|---|---|---|---|---|
| h264 | testé | testé | testé | refusé | testé |
| hevc | testé | testé | testé | refusé | testé |
| av1 | testé | attendu | testé | testé | refusé |
| prores | attendu | testé | testé | refusé | refusé |
| vp9 | testé | attendu | testé | testé | refusé |

## Audio

| Codec | mp4 | mov | mkv | webm | mts |
|---|---|---|---|---|---|
| aac | testé | testé | testé | refusé | testé |
| mp3 | testé | testé | testé | refusé | testé |
| opus | testé | attendu | testé | testé | testé |
| pcm (`pcm_s16le`) | testé | testé | testé | refusé | refusé |
| flac | testé | attendu | testé | refusé | refusé |

## Pourquoi chaque cellule non testée

- **webm** : la spécification WebM ne prévoit que VP8, VP9, AV1, Vorbis, Opus
  et WebVTT ; ffmpeg refuse le reste (« Only VP8 or VP9 or AV1 video and
  Vorbis or Opus audio and WebVTT subtitles are supported for WebM »). Un
  `.webm` qui porte autre chose est un Matroska mal nommé : la sonde le lit
  comme tel, en `matroska,webm`.
- **mov × av1, vp9, opus, flac** : QuickTime ne les définit pas et ffmpeg ne
  les écrit qu'en MP4 (« av1 only supported in MP4 and AVIF », « vp9 only
  supported in MP4 », « opus only supported in MP4 », « flac only supported in
  MP4 »). mov et mp4 partagent le démultiplexeur et les étiquettes `av01`,
  `vp09`, `Opus`, `fLaC` : un mp4 de la cellule voisine re-marqué `qt  ` se
  relit à l'identique, mais ce n'est pas un vrai fichier QuickTime — d'où
  « attendu », pas « testé ».
- **mp4 × prores** : pas d'étiquette ProRes en MP4 (« Could not find tag for
  codec prores in stream #0, codec not currently supported in container ») ;
  même démultiplexeur que mov, même vérification par re-marquage — attendu.
- **mts × av1, prores, vp9, pcm, flac** : MPEG-TS n'a pas de type de flux
  pour ces codecs. ffmpeg les écrit en flux privé, ffprobe les relit en
  `data` (`bin_data`) et la sonde les écarte (SV-050) : seul dans le fichier,
  `Error::Unsupported` « ni vidéo ni audio » ; à côté d'un flux reconnu, le
  média est lu sans lui.

## Ce que la sonde rend

- **Conteneur** : le nom du démultiplexeur, alias compris.
- **Durée** : celle de `format`. mp4, mov, mkv et webm l'écrivent : à une
  trame près (40 ms à 25 i/s), l'amorce AAC et le pré-saut Opus compris.
  MPEG-TS ne l'écrit pas : ffprobe l'estime d'après les horodatages des
  paquets PES, où le multiplexeur groupe plusieurs trames audio (2 930 octets
  par PES, ~180 ms à 128 kb/s). Mesuré sur deux secondes : 1,941 s en AAC,
  2,040 s en MP3, 2,000 s en Opus. Tolérance du test : 250 ms sur mts.
- **Flux** : le codec tel que ffprobe le nomme — `h264`, `hevc`, `av1`,
  `prores`, `vp9` ; `aac`, `mp3`, `opus`, `pcm_s16le`, `flac`. Le format de
  pixels et la disposition des canaux ne sont pas garantis par la matrice :
  `prores_ks` écrit en `yuv422p10le` quoi qu'on lui demande, et un PCM mono
  n'a de disposition qu'avec certaines versions de ffprobe.

## Refaire la mesure

```bash
cargo nextest run -p svarog-media --test compat --no-capture
```

Un test par ligne du tableau ; `--no-capture` montre les cellules non
évaluées sur ce poste. Les encodeurs exigés : `libx264`, `libx265`,
`libaom-av1`, `prores_ks`, `libvpx-vp9`, `aac`, `libmp3lame`, `libopus`,
`pcm_s16le`, `flac` — tous dans la construction de gyan.dev où la matrice a
été mesurée ; un ffmpeg qui n'en a pas un laisse sa cellule non évaluée.
