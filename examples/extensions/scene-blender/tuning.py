"""Les réglages de la recette appliqués à la scène chargée, dans Blender.

Une scène venue d'un fichier garde ce que la recette ne demande pas de
changer : un texte vide garde le sien, « Garder la caméra du fichier »
garde sa caméra, « Garder la lumière du fichier » sa lumière.
"""

import math

import bpy
from mathutils import Matrix, Vector

ENGINES = {"eevee": "BLENDER_EEVEE", "cycles": "CYCLES"}
# Les cartes que Cycles essaie, dans l'ordre ; le processeur sinon.
GPU_BACKENDS = ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI")


class Refused(Exception):
    """Une scène qui ne peut pas rendre ce que la recette demande."""


def render_settings(scene, settings):
    values = settings["values"]
    render = scene.render
    render.engine = ENGINES[values["engine"]]
    render.resolution_x = settings["width"]
    render.resolution_y = settings["height"]
    render.resolution_percentage = 100
    render.fps, render.fps_base = settings["fps"][0], float(settings["fps"][1])
    render.film_transparent = bool(values["transparent"])
    image = render.image_settings
    image.file_format = "PNG"
    image.color_mode = "RGBA" if values["transparent"] else "RGB"
    samples = int(values["samples"])
    if values["engine"] == "cycles":
        scene.cycles.samples = samples
        scene.cycles.device = "GPU" if _gpu() else "CPU"
    else:
        scene.eevee.taa_render_samples = samples


def _gpu():
    """Vrai si une carte graphique sert Cycles."""
    preferences = bpy.context.preferences.addons["cycles"].preferences
    for backend in GPU_BACKENDS:
        try:
            preferences.compute_device_type = backend
        except TypeError:
            continue
        preferences.refresh_devices()
        cards = [d for d in preferences.devices if d.type == backend]
        if cards:
            for card in cards:
                card.use = True
            return True
    return False


def named(kind, name):
    """L'objet de genre `kind` nommé `name`, ou le premier par nom."""
    found = sorted((o for o in bpy.context.scene.objects if o.type == kind), key=lambda o: o.name)
    if not name:
        return found[0] if found else None
    for candidate in found:
        if candidate.name == name:
            return candidate
    raise Refused(f"aucun objet « {name} » de genre {kind} dans la scène")


def text(values):
    if not values["text"]:
        return
    target = named("FONT", values["text_object"])
    if target is None:
        print("aucun objet texte : le texte de la recette ne sert pas", flush=True)
        return
    target.data.body = values["text"]


def light(values):
    if values["light_from_scene"]:
        return
    target = named("LIGHT", values["light_object"])
    if target is None:
        print("aucune lumière : couleur et intensité ne servent pas", flush=True)
        return
    rgba = values["light_color"]
    # La couleur de la recette est en sRGB ; Blender éclaire en linéaire.
    target.data.color = [_linear(int(rgba[i : i + 2], 16) / 255) for i in (1, 3, 5)]
    target.data.energy = float(values["light_power"])


def _linear(channel):
    if channel <= 0.04045:
        return channel / 12.92
    return ((channel + 0.055) / 1.055) ** 2.4


def camera(scene, values):
    """La caméra que la recette place, créée s'il le faut."""
    if values["camera_from_scene"]:
        if scene.camera is None:
            raise Refused("la scène n'a pas de caméra : décocher « Garder la caméra du fichier »")
        return None
    if scene.camera is None:
        scene.camera = bpy.data.objects.new("Caméra", bpy.data.cameras.new("Caméra"))
        scene.collection.objects.link(scene.camera)
    held = scene.camera
    # Une caméra contrainte ou animée par le fichier reprendrait la main.
    held.constraints.clear()
    held.animation_data_clear()
    held.parent = None
    held.data.lens = float(values["focal"])
    held.data.sensor_width = 36.0
    return held


def aim(held, values, moment):
    """Place `held` sur son tour, au moment `moment` de 0 à 1."""
    target = Vector((values["target_x"], values["target_y"], values["target_z"]))
    start = Vector((values["camera_x"], values["camera_y"], values["camera_z"]))
    turn = Matrix.Rotation(math.radians(values["orbit"]) * moment, 3, "Z")
    position = target + turn @ (start - target)
    held.location = position
    direction = target - position
    if direction.length > 1e-6:
        held.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
