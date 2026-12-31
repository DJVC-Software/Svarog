"""La scène de démonstration, construite par code dans Blender (SV-514).

Aucun .blend binaire dans le dépôt : un titre 3D posé debout sur un sol,
une lumière de studio, une caméra. Les réglages de la recette (texte,
lumière, caméra) s'appliquent ensuite comme sur n'importe quelle scène.
"""

import math

import bpy
from mathutils import Vector


def build():
    """Vide la scène courante et y pose la démonstration."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    world = bpy.data.worlds.new("Monde")
    world.color = (0.09, 0.09, 0.1)
    scene.world = world
    _title(scene)
    _floor(scene)
    _light(scene)
    camera = bpy.data.objects.new("Caméra", bpy.data.cameras.new("Caméra"))
    scene.collection.objects.link(camera)
    scene.camera = camera


def _material(name, color, metallic, roughness):
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    shader = material.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = color
    shader.inputs["Metallic"].default_value = metallic
    shader.inputs["Roughness"].default_value = roughness
    return material


def _title(scene):
    curve = bpy.data.curves.new("Titre", type="FONT")
    curve.body = "SVAROG"
    curve.align_x = "CENTER"
    curve.size = 1.6
    curve.extrude = 0.18
    curve.bevel_depth = 0.03
    curve.bevel_resolution = 3
    title = bpy.data.objects.new("Titre", curve)
    # Debout sur le sol, face à la caméra qui regarde vers +Y.
    title.rotation_euler = (math.radians(90), 0, 0)
    title.location = (0, 0, 0.05)
    curve.materials.append(_material("Or", (1.0, 0.7, 0.25, 1), 0.85, 0.3))
    scene.collection.objects.link(title)


def _floor(scene):
    mesh = bpy.data.meshes.new("Sol")
    half = 200.0
    mesh.from_pydata(
        [(-half, -half, 0), (half, -half, 0), (half, half, 0), (-half, half, 0)],
        [],
        [(0, 1, 2, 3)],
    )
    mesh.materials.append(_material("Sol", (0.08, 0.085, 0.1, 1), 0.0, 0.35))
    scene.collection.objects.link(bpy.data.objects.new("Sol", mesh))


def _light(scene):
    data = bpy.data.lights.new("Lumière", type="AREA")
    data.size = 5.0
    light = bpy.data.objects.new("Lumière", data)
    light.location = (3.0, -5.0, 6.0)
    aim = Vector((0, 0, 0.8)) - light.location
    light.rotation_euler = aim.to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(light)
