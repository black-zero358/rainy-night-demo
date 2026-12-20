"""Cycles lighting, optical surfaces and lens glow for the editable scene."""

import math

import bpy
from mathutils.bvhtree import BVHTree


def emit_lenses(collection, body, hue):
    """Sample the sedan's curved panels, including the swept outer corners."""
    data = body.data
    bvh = BVHTree.FromPolygons(
        [v.co for v in data.vertices], [p.vertices[:] for p in data.polygons]
    )
    for front in [True, False]:
        label = "Low beam" if front else "Tail light"
        color = (*hue, 1.0) if front else (1.0, 0.012, 0.003, 1.0)
        material = bpy.data.materials.new(label)
        material.use_nodes = True
        tree = material.node_tree
        tree.nodes.remove(tree.nodes["Principled BSDF"])
        light = tree.nodes.new("ShaderNodeEmission")
        light.inputs["Color"].default_value = color
        light.inputs["Strength"].default_value = 110 if front else 9
        material.cycles.emission_sampling = "NONE"
        tree.links.new(
            light.outputs[0], tree.nodes["Material Output"].inputs["Surface"]
        )
        pos, indices = [], []
        direction = -1 if front else 1
        for sign in [-1, 1]:
            for step in range(33):
                u = step / 32
                x = sign * (0.452 + 0.34 * u)
                h = (0.69 if front else 0.892) + 0.053 * u
                half = (0.040 if front else 0.046) * (
                    0.38 + 0.62 * math.sin(math.pi * u) ** 0.45
                )
                for row in range(5):
                    z = h + (row * 0.5 - 1) * half
                    p = bvh.ray_cast((x, direction * 3.0, z), (0, -direction, 0))[0]
                    assert p is not None
                    pos.append((x, p.y + direction * 0.004, z))
                    if row and step:
                        j = len(pos) - 1
                        quad = (j - 6, j - 1, j, j - 5)
                        indices.append(quad if sign * direction < 0 else quad[::-1])
        mesh = bpy.data.meshes.new(label)
        mesh.from_pydata(pos, [], indices)
        mesh.materials.append(material)
        ob = bpy.data.objects.new(label, mesh)
        ob.parent = body
        collection.objects.link(ob)


def atmosphere(scene, collection):
    # A finite volume avoids attenuating the entire background at infinity.
    vertices = [
        (x, y, z) for z in [-0.6, 15.0] for y in [-88.0, 88.0] for x in [-20.0, 23.0]
    ]
    mesh = bpy.data.meshes.new("Rain mist")
    mesh.from_pydata(
        vertices,
        [],
        [
            (0, 2, 3, 1),
            (4, 5, 7, 6),
            (0, 1, 5, 4),
            (1, 3, 7, 5),
            (3, 2, 6, 7),
            (2, 0, 4, 6),
        ],
    )
    mat = bpy.data.materials.new("Rain mist")
    mat.use_nodes = True
    tree = mat.node_tree
    tree.nodes.remove(tree.nodes["Principled BSDF"])
    volume = tree.nodes.new("ShaderNodeVolumeScatter")
    volume.inputs["Density"].default_value = 0.010
    volume.inputs["Anisotropy"].default_value = 0.49
    volume.inputs["Color"].default_value = (0.48, 0.68, 1.0, 1.0)
    tree.links.new(volume.outputs[0], tree.nodes["Material Output"].inputs["Volume"])
    mesh.materials.append(mat)
    fog = bpy.data.objects.new("Rain mist", mesh)
    fog.display_type = "WIRE"
    fog.hide_select = True
    collection.objects.link(fog)
    scene.cycles.volume_bounces = 1


def optics(scene):
    tree = bpy.data.node_groups.new("Rainy Night | Lens", "CompositorNodeTree")
    tree.interface.new_socket(
        name="Image", in_out="OUTPUT", socket_type="NodeSocketColor"
    )
    render = tree.nodes.new("CompositorNodeRLayers")
    render.location = (-340, 180)
    render.scene = scene
    glare = tree.nodes.new("CompositorNodeGlare")
    glare.inputs["Type"].default_value = "Fog Glow"
    glare.inputs["Threshold"].default_value = 0.62
    glare.inputs["Strength"].default_value = 0.49
    glare.inputs["Size"].default_value = 0.61
    glare.location = (0, 180)
    output = tree.nodes.new("NodeGroupOutput")
    output.location = (350, 180)
    tree.links.new(render.outputs["Image"], glare.inputs["Image"])
    tree.links.new(glare.outputs["Image"], output.inputs["Image"])
    scene.compositing_node_group = tree
    scene.render.use_compositing = True


def finish(scene):
    extras = bpy.data.collections.new("Mist and headlights")
    scene.collection.children.link(extras)
    scene.view_settings.exposure = 1.66
    scene.view_settings.look = "AgX - Medium High Contrast"
    scene.cycles.sample_clamp_indirect = 4.0
    bodies = sorted(
        [
            o
            for o in scene.objects
            if o.type == "MESH" and o.data.name.startswith("sedan")
        ],
        key=lambda o: o.location.y,
    )
    for i, body in enumerate(bodies):
        source = bpy.data.objects[f"Headlamp {2 * i + 1}"]
        emit_lenses(extras, body, source.data.color[:])
        for n in [1, 2]:
            lamp = bpy.data.objects[f"Headlamp {2 * i + n}"]
            lamp.location.y -= 0.083
            lamp.data.energy = 1380.0
            lamp.data.shadow_soft_size = 0.056
            lamp.data.spot_size = 1.66
    light = bpy.data.lights.new("Canopy bounce", "AREA")
    light.energy = 47
    light.color = (0.81, 0.9, 1.0)
    light.shape = "DISK"
    light.size = 5.5
    fill = bpy.data.objects.new("Canopy bounce", light)
    fill.visible_glossy = False
    fill.location = (1.0, 3.75, 3.0)
    extras.objects.link(fill)
    surface_materials()
    focus = bpy.data.cameras["Maple"].dof
    focus.use_dof = True
    focus.focus_distance = 0.317
    focus.aperture_fstop = 10.0
    atmosphere(scene, extras)
    optics(scene)


def surface_materials():
    for m in bpy.data.materials:
        if not m.node_tree:
            continue
        kind = m.name.split(" · ")[0]
        tree = m.node_tree
        shader = tree.nodes.get("Principled BSDF")
        if not shader:
            continue
        inputs = shader.inputs
        link = tree.links.new

        def node(cls, x, y, tree=tree, shader=shader):
            n = tree.nodes.new("ShaderNode" + cls)
            n.location = (shader.location.x + x, shader.location.y + y)
            return n

        if kind in ("Dew", "Standing water"):
            inputs["IOR"].default_value = 1.333
            inputs["Alpha"].default_value = 1.0
            inputs["Transmission Weight"].default_value = 1.0
            inputs["Thin Wall"].default_value = True
            inputs["Base Color"].default_value = (0.92, 0.96, 1.0, 1.0)
            inputs["Roughness"].default_value = 0.044
            if kind == "Standing water":
                # Circular ripples in metres. Fading the wave before cell
                # borders keeps neighbouring wavelets smooth at their edges.
                pos = node("NewGeometry", -1420, 0)
                drops = node("TexVoronoi", -1220, 0)
                drops.voronoi_dimensions = "2D"
                drops.inputs["Scale"].default_value = 3.7
                link(pos.outputs["Position"], drops.inputs["Vector"])
                fade = node("MapRange", -890, 0)
                for i, v in enumerate([0.0, 0.31, 1.0, 0.0], 1):
                    fade.inputs[i].default_value = v
                link(drops.outputs["Distance"], fade.inputs[0])
                phase = node("Math", -925, -320)
                phase.operation = "MULTIPLY"
                phase.inputs[1].default_value = 61.0
                link(drops.outputs["Distance"], phase.inputs[0])
                wave = node("Math", -702, -320)
                wave.operation = "SINE"
                link(phase.outputs[0], wave.inputs[0])
                ring = node("Math", -478, -212)
                ring.operation = "MULTIPLY"
                link(fade.outputs[0], ring.inputs[0])
                link(wave.outputs[0], ring.inputs[1])
                n = node("Bump", -240, -200)
                n.inputs["Strength"].default_value = 0.55
                n.inputs["Distance"].default_value = 0.00046
                link(ring.outputs[0], n.inputs["Height"])
                link(n.outputs["Normal"], inputs["Normal"])
        if kind in ("Paving", "Asphalt", "Kerb"):
            # Continuous damp patches across the separate brick meshes.
            p = node("NewGeometry", -1050, -1060)
            cloud = node("TexNoise", -803, -1060)
            cloud.inputs["Scale"].default_value = 1.23
            cloud.inputs["Detail"].default_value = 4.0
            link(p.outputs["Position"], cloud.inputs["Vector"])
            mask = node("MapRange", -515, -1060)
            mask.label = "Surface moisture"
            for i, v in enumerate([0.31, 0.72, 0.07, 0.90], 1):
                mask.inputs[i].default_value = v
            link(cloud.outputs["Fac"], mask.inputs[0])
            link(mask.outputs[0], inputs["Coat Weight"])
            inputs["Coat Roughness"].default_value = 0.15
            inputs["Coat IOR"].default_value = 1.333
            normal = inputs["Normal"].links[0].from_socket
            grain = node("TexNoise", -800, -1570)
            grain.inputs["Scale"].default_value = 276.0
            grain.inputs["Detail"].default_value = 2.0
            link(p.outputs["Position"], grain.inputs["Vector"])
            bump = node("Bump", -248, -1010)
            bump.label = "Pavement grain"
            bump.inputs["Strength"].default_value = 0.25
            bump.inputs["Distance"].default_value = 0.0014
            link(grain.outputs["Fac"], bump.inputs["Height"])
            link(normal, bump.inputs["Normal"])
            link(bump.outputs["Normal"], inputs["Normal"])
            link(bump.outputs["Normal"], inputs["Coat Normal"])
        if kind == "Fallen leaves":
            inputs["Coat Weight"].default_value = 0.47
            inputs["Coat Roughness"].default_value = 0.117
            inputs["Coat IOR"].default_value = 1.333
            alpha = inputs["Alpha"].links[0]
            coverage = alpha.from_socket
            tree.links.remove(alpha)
            inputs["Alpha"].default_value = 1.0
            through = node("BsdfTranslucent", 305, -390)
            through.label = "Light through the blade"
            link(inputs["Base Color"].links[0].from_socket, through.inputs["Color"])
            normal = inputs["Normal"].links[0].from_socket
            link(normal, through.inputs["Normal"])
            link(normal, inputs["Coat Normal"])
            mixed = node("MixShader", 525, -165)
            mixed.inputs[0].default_value = 0.30
            link(shader.outputs[0], mixed.inputs[1])
            link(through.outputs[0], mixed.inputs[2])
            cutout = node("MixShader", 745, 48)
            transparent = node("BsdfTransparent", 497, 164)
            link(coverage, cutout.inputs[0])
            link(transparent.outputs[0], cutout.inputs[1])
            link(mixed.outputs[0], cutout.inputs[2])
            out = tree.nodes["Material Output"]
            out.location = (shader.location.x + 980, shader.location.y)
            link(cutout.outputs[0], out.inputs["Surface"])
