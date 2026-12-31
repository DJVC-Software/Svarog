"""Le script que Blender exécute (`blender -b … --python scene.py -- …`).

Le dernier argument, après `--`, est la demande en JSON que `main.py` a
construite. La scène est celle du .blend chargé, celle d'un script de
l'utilisateur lancé dans une scène vide, ou la démonstration ; les
réglages s'appliquent, puis chaque image du média se rend sous son
numéro, `00001.png`…

**Blender ne survit pas à son lanceur.** Sous Linux, `main.py` demande au
noyau de le tuer avec lui ; ailleurs, la boucle de rendu vérifie entre
deux images que le lanceur est toujours là, et s'arrête sinon.
"""

import json
import math
import os
import sys

# Le dossier d'une extension est installé, pas un espace de travail.
sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy  # noqa: E402

import demo  # noqa: E402
import tuning  # noqa: E402

# Ce qui précède un refus pour `main.py`, sur la sortie de Blender. La
# progression, elle, se lit dans les « Saved: '…' » que Blender écrit.
ERROR = "SVAROG-ERROR "


def scene_from(settings):
    script = settings["script"]
    if script:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        with open(script, encoding="utf-8") as source:
            code = compile(source.read(), script, "exec")
        exec(code, {"__name__": "__main__", "__file__": script})
    elif not bpy.data.filepath:
        demo.build()
    return bpy.context.scene


def scene_time(values, index, frames):
    """L'instant de la scène que montre l'image `index` du média."""
    start, end = int(values["frame_start"]), int(values["frame_end"])
    if end == 0:
        return float(start + index)
    if frames == 1:
        return float(start)
    return start + (end - start) * index / (frames - 1)


def render(scene, settings, held, launcher):
    values, frames = settings["values"], settings["frames"]
    for index in range(frames):
        moment = scene_time(values, index, frames)
        whole = math.floor(moment)
        scene.frame_set(whole, subframe=moment - whole)
        if held is not None:
            tuning.aim(held, values, index / (frames - 1) if frames > 1 else 0.0)
        scene.render.filepath = os.path.join(settings["output_dir"], f"{index + 1:05d}.png")
        still(scene)
        if not alive(launcher):
            os._exit(3)


def still(scene):
    """Rend et enregistre l'image courante.

    Un Blender peut voir une carte graphique sans savoir rendre dessus
    (noyaux CUDA non compilés, par exemple) : Cycles repasse alors au
    processeur, pour cette image et les suivantes, et le journal le dit.
    """
    try:
        bpy.ops.render.render(write_still=True)
    except RuntimeError as refusal:
        if scene.render.engine != "CYCLES" or scene.cycles.device != "GPU":
            raise
        print(f"Cycles passe au processeur, la carte refuse : {refusal}", flush=True)
        scene.cycles.device = "CPU"
        bpy.ops.render.render(write_still=True)


def alive(pid):
    """Vrai tant que le lanceur `pid` vit."""
    if os.name != "nt":
        # Orphelin, Blender est adopté : son parent n'est plus le lanceur.
        return os.getppid() == pid
    import ctypes

    kernel = ctypes.windll.kernel32
    handle = kernel.OpenProcess(0x00100000, False, pid)  # SYNCHRONIZE
    if not handle:
        return False
    try:
        return kernel.WaitForSingleObject(handle, 0) == 0x102  # WAIT_TIMEOUT
    finally:
        kernel.CloseHandle(handle)


def main():
    settings = json.loads(sys.argv[sys.argv.index("--") + 1])
    launcher = os.getppid()
    scene = scene_from(settings)
    values = settings["values"]
    tuning.render_settings(scene, settings)
    tuning.text(values)
    tuning.light(values)
    held = tuning.camera(scene, values)
    render(scene, settings, held, launcher)


try:
    main()
except tuning.Refused as refusal:
    print(f"{ERROR}{refusal}", flush=True)
    sys.exit(1)
