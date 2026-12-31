"""Trouver Blender, lui construire ses arguments, suivre ce qu'il écrit.

Tout ce qui ne demande pas Blender lui-même vit ici, pour s'éprouver sans
lui : Svarog le fait avec un faux Blender qui note ses arguments.
"""

import glob
import json
import os
import re
import shutil
import subprocess
import sys

# Le chemin de Blender, quand il n'est pas dans le PATH.
VARIABLE = "SVAROG_BLENDER"
# Les dossiers où les installateurs officiels le posent hors du PATH.
KNOWN = {
    "darwin": ["/Applications/Blender.app/Contents/MacOS/Blender"],
    "win32": [r"C:\Program Files\Blender Foundation\Blender*\blender.exe"],
}
# Ce que Blender écrit après chaque image enregistrée.
SAVED = re.compile(r"Saved: '(.+)'")
# Le refus que `scene.py` écrit, en clair.
REFUSED = "SVAROG-ERROR "
# Une ligne d'erreur de Blender ou de Python : « Error: … », « NameError: … ».
FAULT = re.compile(r"^[A-Za-z_.]*(Error|Exception): ")
# La ligne générique qui suit toute erreur de script, et n'en dit rien.
SCRIPT_FAILED = "Error: script failed"


class Missing(Exception):
    """Blender introuvable, ou un chemin réglé qui ne mène à rien."""


def find(environ, platform=sys.platform):
    """Le chemin de Blender : la variable, le PATH, puis les dossiers connus."""
    asked = environ.get(VARIABLE)
    if asked:
        if os.path.isfile(asked):
            return asked
        raise Missing(f"{VARIABLE} vaut « {asked} », qui n'est pas un fichier : corriger ce chemin")
    found = shutil.which("blender", path=environ.get("PATH", ""))
    if found:
        return found
    for pattern in KNOWN.get(platform, []):
        matches = sorted(glob.glob(pattern))
        if matches:
            return matches[-1]
    raise Missing(
        "Blender introuvable : l'installer depuis https://www.blender.org/download/ "
        f"ou donner le chemin de son programme dans la variable {VARIABLE}"
    )


def arguments(blender, settings, scene_file, here):
    """La ligne de commande de Blender, argument par argument.

    `--factory-startup` ignore les préférences et les modules de
    l'utilisateur, pour qu'une recette rende pareil sur chaque poste ;
    `-Y` refuse les scripts qu'un .blend embarque : seul `scene.py`
    s'exécute.
    """
    line = [blender, "-b", "--factory-startup", "-Y", "--python-exit-code", "1"]
    if scene_file and scene_file.lower().endswith(".blend"):
        line.append(scene_file)
    line += ["--python", os.path.join(here, "scene.py"), "--", json.dumps(settings)]
    return line


def start(line):
    """Blender lancé, ses deux sorties dans un même tube.

    Une trace Python de Blender va sur sa sortie d'erreur : mêlée à la
    sortie, sa dernière ligne peut dire pourquoi un rendu échoue.
    """
    return subprocess.Popen(
        line,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
        preexec_fn=_die_with_parent if sys.platform.startswith("linux") else None,
    )


def _die_with_parent():
    """Dans l'enfant, avant Blender : le noyau le tue quand le lanceur meurt.

    Svarog arrête une génération en tuant ce lanceur, sans signal
    rattrapable ; sans cela Blender continuerait de rendre, orphelin.
    """
    import ctypes
    import signal

    pr_set_pdeathsig = 1
    ctypes.CDLL(None, use_errno=True).prctl(pr_set_pdeathsig, signal.SIGKILL)


def follow(lines, frames, say):
    """Lit la sortie de Blender : la progression, et ce qui dit un échec.

    Chaque ligne va aussi au journal (la sortie d'erreur). Rend le nombre
    d'images enregistrées, le refus écrit par `scene.py` s'il y en a un, et
    la cause la plus parlante d'un échec de Blender lui-même : sa dernière
    ligne d'erreur, à défaut sa dernière ligne.
    """
    saved, reason, cause = 0, None, None
    for raw in lines:
        line = raw.rstrip("\n")
        print(line, file=sys.stderr, flush=True)
        if line.startswith(REFUSED):
            reason = line[len(REFUSED) :]
        elif SAVED.search(line):
            saved += 1
            say(progress=round(min(saved / frames, 1.0), 4))
        elif FAULT.match(line.strip()) and not line.startswith(SCRIPT_FAILED):
            cause = line.strip()
        elif line.strip() and (cause is None or not FAULT.match(cause)):
            cause = line.strip()
    return saved, reason, cause
