"""Scène Blender : l'exemple Blender des médias générés de Svarog (SV-514).

Le contrat (docs/extensions/generateurs.md) : Svarog lance ce programme
une fois par génération, sans shell, depuis ce dossier. La demande arrive
en une ligne JSON sur l'entrée standard ; ce programme trouve Blender, le
lance sans fenêtre sur `scene.py`, et traduit sa sortie : une ligne
`{"progress": …}` par image enregistrée, `{"error": "…"}` avant de sortir
en échec. Les images numérotées (00001.png…) vont dans `output_dir`.
"""

import json
import os
import sys

# Le protocole est en UTF-8 ; sous Windows, un tube serait sinon lu et
# écrit dans la page de code de la console (SV-539).
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")

CONTRACT = 1
HERE = os.path.dirname(os.path.abspath(__file__))


def say(**message):
    print(json.dumps(message, ensure_ascii=False), flush=True)


def fail(reason):
    say(error=reason)
    sys.exit(2)


def read_request():
    try:
        asked = json.loads(sys.stdin.readline())
    except json.JSONDecodeError as error:
        fail(f"demande illisible : {error}")
    if asked.get("svarog_generator") != CONTRACT:
        fail(f"contrat {asked.get('svarog_generator')} inconnu, celui-ci parle le {CONTRACT}")
    if asked.get("generator") != "scene":
        fail(f"générateur « {asked.get('generator')} » inconnu de cette extension")
    if int(asked.get("frames") or 0) < 1:
        fail("la demande ne dit pas combien d'images rendre")
    return asked


def settings_of(asked):
    """Ce que `scene.py` reçoit, et le fichier de scène choisi."""
    values = asked.get("values") or {}
    scene_file = values.get("scene")
    if scene_file and not os.path.isfile(scene_file):
        fail(f"fichier de scène introuvable : {scene_file}")
    num, den = (int(part) for part in str(asked.get("frame_rate", "30/1")).split("/"))
    script = scene_file if scene_file and scene_file.lower().endswith(".py") else None
    settings = {
        "values": values,
        "output_dir": asked["output_dir"],
        "frames": int(asked["frames"]),
        "width": int(asked["width"]),
        "height": int(asked["height"]),
        "fps": [num, den],
        "script": script,
    }
    return settings, scene_file


def main():
    import launch

    asked = read_request()
    settings, scene_file = settings_of(asked)
    try:
        blender = launch.find(os.environ)
    except launch.Missing as missing:
        fail(str(missing))
    process = launch.start(launch.arguments(blender, settings, scene_file, HERE))
    print(f"Blender lancé : {blender} (pid {process.pid})", file=sys.stderr, flush=True)
    saved, reason, cause = launch.follow(process.stdout, settings["frames"], say)
    code = process.wait()
    if reason:
        fail(reason)
    if code != 0:
        fail(f"Blender s'est arrêté en échec ({code}) : {cause or 'aucune sortie'} ; voir le journal")
    if saved < settings["frames"]:
        fail(f"Blender n'a enregistré que {saved} images sur {settings['frames']}")


if __name__ == "__main__":
    sys.dont_write_bytecode = True
    sys.path.insert(0, HERE)
    main()
