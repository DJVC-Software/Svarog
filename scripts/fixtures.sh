#!/bin/sh
# Médias de test, générés par ffmpeg dans target/fixtures/. Aucun binaire dans
# le dépôt (docs/INGENIERIE.md § 3.5). Idempotent : ne régénère que ce qui
# manque. scripts/fixtures.ps1 produit les mêmes fichiers avec les mêmes
# arguments ; toute modification ici se reporte là-bas.
#
# | Fichier                    | Contenu                                   | Durée |
# |----------------------------|-------------------------------------------|-------|
# | testsrc-1080p-10s.mp4      | testsrc 1920x1080 25 i/s H.264 + AAC 440 Hz | 10 s  |
# | testsrc-4k-5s.mp4          | testsrc 3840x2160 25 i/s H.264 + AAC 440 Hz | 5 s   |
# | sine-440-10s.wav           | sinus 440 Hz, mono, 48 kHz, PCM 16 bits   | 10 s  |
# | testsrc-720p-noaudio-5s.mp4| testsrc 1280x720 25 i/s H.264, sans audio | 5 s   |
# | corrupt.mp4                | les 65 536 premiers octets de la 1080p (moov absent) | — |
# | testsrc-2audio-5s.mp4      | testsrc 1280x720 + deux pistes AAC (fra 440 Hz, srp 880 Hz) | 5 s |
set -eu

dir="${FIXTURES_DIR:-target/fixtures}"
ffmpeg="${FFMPEG:-ffmpeg}"

if ! command -v "$ffmpeg" >/dev/null 2>&1; then
  echo "fixtures: ffmpeg introuvable ; l'installer ou renseigner FFMPEG=<chemin>" >&2
  exit 1
fi
mkdir -p "$dir"

# gen <fichier> <arguments ffmpeg…> : n'exécute ffmpeg que si le fichier manque.
gen() {
  out="$dir/$1"; shift
  if [ -f "$out" ]; then
    echo "fixtures: $out présent"
    return
  fi
  echo "fixtures: génère $out"
  "$ffmpeg" -hide_banner -loglevel error -y "$@" "$out"
}

video="-c:v libx264 -preset veryfast -pix_fmt yuv420p"
audio="-c:a aac -b:a 128k"

# shellcheck disable=SC2086 # $video et $audio sont des listes d'arguments.
gen testsrc-1080p-10s.mp4 \
  -f lavfi -i "testsrc=size=1920x1080:rate=25" -f lavfi -i "sine=frequency=440:sample_rate=48000" \
  -t 10 $video $audio
# shellcheck disable=SC2086
gen testsrc-4k-5s.mp4 \
  -f lavfi -i "testsrc=size=3840x2160:rate=25" -f lavfi -i "sine=frequency=440:sample_rate=48000" \
  -t 5 $video $audio
gen sine-440-10s.wav \
  -f lavfi -i "sine=frequency=440:sample_rate=48000" -t 10 -ac 1 -c:a pcm_s16le
# shellcheck disable=SC2086
gen testsrc-720p-noaudio-5s.mp4 \
  -f lavfi -i "testsrc=size=1280x720:rate=25" -t 5 -an $video
# shellcheck disable=SC2086
gen testsrc-2audio-5s.mp4 \
  -f lavfi -i "testsrc=size=1280x720:rate=25" \
  -f lavfi -i "sine=frequency=440:sample_rate=48000" \
  -f lavfi -i "sine=frequency=880:sample_rate=48000" \
  -t 5 -map 0:v -map 1:a -map 2:a $video $audio \
  -metadata:s:a:0 language=fra -metadata:s:a:1 language=srp

# Le mp4 1080p est écrit sans faststart : son moov est en fin de fichier, donc
# un fichier tronqué est illisible — c'est le cas d'erreur voulu.
if [ ! -f "$dir/corrupt.mp4" ]; then
  echo "fixtures: génère $dir/corrupt.mp4"
  head -c 65536 "$dir/testsrc-1080p-10s.mp4" > "$dir/corrupt.mp4"
else
  echo "fixtures: $dir/corrupt.mp4 présent"
fi
