"""Optional headless import and verification of the editable Blender scene.

uv run --isolated --python 3.13 --with bpy==5.3.1 python tools/art/blender.py
"""

from pathlib import Path

import bpy
from studio import finish

TARGET = Path(__file__).resolve().parents[2] / "dist/v2"
GLB = TARGET / "RainyNight-Avenue.glb"
BLEND = GLB.with_suffix(".blend")
SHOTS = ("Avenue", "Maple", "Puddle", "Cross street", "Reverse", "Overhead")


def verify():
    assert len(bpy.data.cameras) == 6
    meshes = [obj for obj in bpy.data.objects if obj.type == "MESH"]
    assert len(meshes) > 40000, "Instancing extension was not imported"
    assert sum(o.data.name.startswith("leaf") for o in meshes) > 44000
    assert all(i.packed_file for i in bpy.data.images if i.source == "FILE")
    print(
        f"{len(meshes)} mesh objects, {len(bpy.data.materials)} materials, {len(bpy.data.cameras)} cameras"
    )
    print("Instanced triangles", sum(len(obj.data.loop_triangles) for obj in meshes))


def setup():
    scene = bpy.context.scene
    scene.name = "Rainy Night II | Avenue at 4.28 s"
    scene.unit_settings.system = "METRIC"
    scene.camera = bpy.data.objects["Avenue"]
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 64
    scene.cycles.use_denoising = True
    scene.render.resolution_x = 1920
    scene.render.resolution_y = 1080
    scene.render.resolution_percentage = 100
    scene.render.filepath = "//RainyNight.png"
    # Frame numbers correspond to keys 1–6 in the player. The scene remains
    # frozen at 4.28 s as the editor switches cameras.
    scene.frame_start = 1
    scene.frame_end = len(SHOTS)
    for frame, name in enumerate(SHOTS, 1):
        marker = scene.timeline_markers.new(name, frame=frame)
        marker.camera = bpy.data.objects[name]
    scene.frame_set(1)
    scene.world = bpy.data.worlds.new("Cloudy night")
    tree = scene.world.node_tree
    if tree is None:
        scene.world.use_nodes = True
        tree = scene.world.node_tree
    bg = tree.nodes.get("Background")
    bg.inputs[0].default_value = (0.108, 0.15, 0.245, 1.0)
    bg.inputs[1].default_value = 0.22
    # A light rig for offline look development. The real-time build has
    # its own projectors, volumetric pass, colour response and rain.
    lamps = bpy.data.collections.new("Street light rig")
    scene.collection.children.link(lamps)

    def light(position, color, power):
        source = bpy.data.lights.new("Street lamp", "POINT")
        source.color = color
        source.energy = power
        source.shadow_soft_size = 0.25
        lamp = bpy.data.objects.new("Street lamp", source)
        lamp.location = position
        lamps.objects.link(lamp)

    for i in range(-4, 5):
        light(
            (-3.12 if i % 2 == 0 else -3.53, -(7 + 18 * i), 3.03),
            (1.0, 0.61, 0.23),
            22.0,
        )
    for i in range(-6, 7):
        light((12.12, -(3 + 12 * i), 4.48), (0.55, 0.75, 1.0), 35.0)
    finish(scene)
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type == "VIEW_3D":
                view = area.spaces.active
                view.region_3d.view_perspective = "CAMERA"
                view.overlay.show_overlays = False
                view.shading.color_type = "TEXTURE"
                view.clip_start = 0.01
                view.clip_end = 300
    # Drop source-machine absolute paths. The content stays embedded.
    for im in bpy.data.images:
        if im.source == "FILE":
            assert im.packed_file
            im.filepath_raw = "//textures/" + im.name
    bpy.context.preferences.filepaths.save_version = 0


if __name__ == "__main__":
    bpy.ops.wm.read_factory_settings(use_empty=True)
    status = bpy.ops.import_scene.gltf(
        filepath=str(GLB), import_pack_images=True, import_select_created_objects=False
    )
    assert "FINISHED" in status
    verify()
    setup()
    pending = BLEND.with_suffix(".pending.blend")
    bpy.ops.wm.save_as_mainfile(filepath=str(pending), compress=True)
    bpy.ops.wm.open_mainfile(filepath=str(pending), load_ui=False, use_scripts=False)
    verify()
    assert bpy.context.scene.compositing_node_group
    assert bpy.data.objects["Rain mist"].active_material
    assert bpy.data.cameras["Maple"].dof.use_dof
    atlas = bpy.data.images["transmission.jpg"]
    assert atlas.packed_file and tuple(atlas.size) == (2048, 2048)
    leaves = [m for m in bpy.data.materials if m.name.startswith("Fallen leaves")]
    assert len(leaves) >= 4
    for m in leaves:
        backlit = next(n for n in m.node_tree.nodes if n.label == "Backlit tissue")
        assert backlit.image == atlas and backlit.outputs[0].is_linked
    assert all(bpy.data.objects[f"Headlamp {i}"].data.energy > 500 for i in range(1, 5))
    for frame, name in enumerate(SHOTS, 1):
        bpy.context.scene.frame_set(frame)
        assert bpy.context.scene.camera.name == name
    pending.replace(BLEND)
    print("Round-trip", BLEND.name, BLEND.stat().st_size)
