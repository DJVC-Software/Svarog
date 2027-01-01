"""La synchronisation par le son (SV-536) : décoder le son de chaque prise,
puis trouver, par corrélation croisée, de combien elle commence après la
prise de référence.

Sans Svarog : ce module ne parle qu'à ffmpeg et à numpy. ffmpeg est cherché
comme Svarog le cherche, dans `SVAROG_FFMPEG_DIR` puis dans le `PATH`.
numpy n'est importé qu'à l'appel : l'onglet peut dire qu'il manque sans
tomber.
"""

import os
import shutil
import subprocess
from dataclasses import dataclass

# 8 kHz suffisent : un échantillon fait 0,125 ms, bien sous une image, et
# la corrélation d'une prise de cinq minutes tient dans quelques Mo.
RATE = 8_000
# Le pic doit dépasser le reste de la corrélation d'autant d'écarts types :
# deux prises sans son commun donnent un pic au hasard, vers 4 ou 5.
SHARPNESS_MIN = 8.0


class Missing(RuntimeError):
    """Ce que le paquet demande et que le poste n'a pas."""


class Unsynced(RuntimeError):
    """Une prise dont le son ne se retrouve pas dans la référence."""


@dataclass(frozen=True)
class Offset:
    """De combien une prise commence après la référence, en secondes (négatif
    si elle commence avant), et la netteté du pic qui le dit."""

    seconds: float
    sharpness: float


def numpy():
    """Le module numpy, ou `Missing` qui dit comment l'avoir."""
    try:
        import numpy as module
    except ImportError as missing:
        raise Missing("numpy manque : pip install --user numpy") from missing
    return module


def ffmpeg() -> str:
    """Le chemin de ffmpeg, cherché comme Svarog le cherche."""
    folder = os.environ.get("SVAROG_FFMPEG_DIR")
    if folder:
        found = shutil.which("ffmpeg", path=folder)
        if found:
            return found
    found = shutil.which("ffmpeg")
    if not found:
        raise Missing("ffmpeg introuvable : ni dans SVAROG_FFMPEG_DIR, ni dans le PATH")
    return found


def lacking() -> list[str]:
    """Ce qui manque au poste pour synchroniser, une phrase par manque."""
    said = []
    for probe in (numpy, ffmpeg):
        try:
            probe()
        except Missing as missing:
            said.append(str(missing))
    return said


def decode(path: str, seconds: float):
    """Le son de `path`, mono à `RATE`, sur ses `seconds` premières secondes."""
    np = numpy()
    command = [
        ffmpeg(), "-v", "error", "-nostdin", "-i", path, "-map", "0:a:0",
        "-t", f"{seconds:.3f}", "-ac", "1", "-ar", str(RATE), "-f", "f32le", "pipe:1",
    ]
    done = subprocess.run(command, capture_output=True, check=False)
    if done.returncode != 0:
        said = done.stderr.decode("utf-8", "replace").strip().splitlines()
        raise Unsynced(f"{os.path.basename(path)} : son illisible ({said[-1] if said else 'ffmpeg'})")
    samples = np.frombuffer(done.stdout, dtype=np.float32)
    if samples.size < RATE // 10:
        raise Unsynced(f"{os.path.basename(path)} : moins d'un dixième de seconde de son")
    return samples


def offset(reference, other) -> Offset:
    """De combien `other` commence après `reference`, les deux à `RATE`."""
    np = numpy()
    a = reference - reference.mean()
    b = other - other.mean()
    size = 1 << int(a.size + b.size - 1).bit_length()
    correlation = np.fft.irfft(np.fft.rfft(a, size) * np.conj(np.fft.rfft(b, size)), size)
    # Rang k : a[t + k] ≈ b[t], `other` commence k échantillons après.
    # Les rangs négatifs sont au bout du tampon circulaire.
    lags = np.concatenate([correlation[: a.size], correlation[size - b.size + 1 :]])
    ranks = np.concatenate([np.arange(a.size), np.arange(-b.size + 1, 0)])
    peak = int(np.argmax(lags))
    spread = float(lags.std())
    sharpness = float((lags[peak] - lags.mean()) / spread) if spread > 0 else 0.0
    return Offset(seconds=float(ranks[peak]) / RATE, sharpness=sharpness)


def aligned(paths: list[str], seconds: float) -> list[float]:
    """Le décalage de chaque prise de `paths` sur la première, en secondes.

    `Unsynced` nomme la première prise dont le pic n'est pas assez net.
    """
    sounds = [decode(path, seconds) for path in paths]
    offsets = [0.0]
    for path, sound in zip(paths[1:], sounds[1:]):
        found = offset(sounds[0], sound)
        if found.sharpness < SHARPNESS_MIN:
            name = os.path.basename(path)
            raise Unsynced(f"{name} : aucun son commun avec {os.path.basename(paths[0])} trouvé")
        offsets.append(found.seconds)
    return offsets
