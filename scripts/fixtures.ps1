# Médias de test, générés par ffmpeg dans target/fixtures/. Même table et mêmes
# arguments que scripts/fixtures.sh, qui fait foi ; toute modification là-bas
# se reporte ici. Idempotent : ne regenere que ce qui manque.
$ErrorActionPreference = 'Stop'

$dir = if ($env:FIXTURES_DIR) { $env:FIXTURES_DIR } else { 'target/fixtures' }
$ffmpeg = if ($env:FFMPEG) { $env:FFMPEG } else { 'ffmpeg' }

if (-not (Get-Command $ffmpeg -ErrorAction SilentlyContinue)) {
  Write-Error "fixtures: ffmpeg introuvable ; l'installer ou renseigner FFMPEG=<chemin>"
  exit 1
}
New-Item -ItemType Directory -Force $dir | Out-Null

# `$args` est une variable automatique de PowerShell : un paramètre de ce nom
# arrive vide. D'où `$argv`.
function Gen([string]$name, [string[]]$argv) {
  $out = Join-Path $dir $name
  if (Test-Path $out) { "fixtures: $out present"; return }
  "fixtures: genere $out"
  & $ffmpeg -hide_banner -loglevel error -y @argv $out
  if ($LASTEXITCODE -ne 0) { throw "ffmpeg a echoue sur $name" }
}

$video = @('-c:v', 'libx264', '-preset', 'veryfast', '-pix_fmt', 'yuv420p')
$audio = @('-c:a', 'aac', '-b:a', '128k')

Gen 'testsrc-1080p-10s.mp4' (@('-f', 'lavfi', '-i', 'testsrc=size=1920x1080:rate=25',
  '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000', '-t', '10') + $video + $audio)
Gen 'testsrc-4k-5s.mp4' (@('-f', 'lavfi', '-i', 'testsrc=size=3840x2160:rate=25',
  '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000', '-t', '5') + $video + $audio)
Gen 'sine-440-10s.wav' @('-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000',
  '-t', '10', '-ac', '1', '-c:a', 'pcm_s16le')
Gen 'testsrc-720p-noaudio-5s.mp4' (@('-f', 'lavfi', '-i', 'testsrc=size=1280x720:rate=25',
  '-t', '5', '-an') + $video)
Gen 'testsrc-2audio-5s.mp4' (@('-f', 'lavfi', '-i', 'testsrc=size=1280x720:rate=25',
  '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000',
  '-f', 'lavfi', '-i', 'sine=frequency=880:sample_rate=48000',
  '-t', '5', '-map', '0:v', '-map', '1:a', '-map', '2:a') + $video + $audio +
  @('-metadata:s:a:0', 'language=fra', '-metadata:s:a:1', 'language=srp'))

# Le mp4 1080p est écrit sans faststart : moov en fin de fichier, donc un
# fichier tronqué est illisible — c'est le cas d'erreur voulu.
$corrupt = Join-Path $dir 'corrupt.mp4'
if (Test-Path $corrupt) { "fixtures: $corrupt present" }
else {
  "fixtures: genere $corrupt"
  $bytes = [System.IO.File]::ReadAllBytes((Join-Path $dir 'testsrc-1080p-10s.mp4'))
  [System.IO.File]::WriteAllBytes($corrupt, $bytes[0..65535])
}
