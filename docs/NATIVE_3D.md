# Native 3D stage

Click the cube below the hand tool or choose **Create 3D shape** in the shape picker.
The editor creates a native stage on the active page. The model is saved inside the
`.op` file. [Open the pavilion](examples/native-3d.op) for a small example
combining editable solids with a custom roof.

For flat parts driven by dimensions and openings in a drawing, use the
[CAD preview](CAD_2D.md#check-the-solid) on the drawing's own frame.

## Edit the model

The stage toolbar includes Move, Rotate, Scale, Orbit, Pat, [Measure distance](#measure-distance) and Exit. See [skeletal animation](#native-skeletal-animation) for playback, binding, and animated GLB export.
Hover for labels. While editing a stage, the inspector presents only model
properties. The regular 2D controls return on exit. Open the compact AI
composer at the lower left to work with an agent.

- In Layers, expand the stage. Click a part to select it. The eye and lock icons
  work for individual parts and groups. Groups organize parts and support bulk
  visibility and locking. Each part has its own transform.
- Use **Move**, **Rotate** or **Scale**. Drag the colored arrow, ring or square
  for X (red), Y (green) or Z (blue). A drag is one history step. Click the
  model to pick a visible part. Drag the background or choose **Orbit** to
  change the view. The orientation widget snaps to the side, near-top and front
  views. The wheel adjusts editor magnification. The inspector's zoom sets the
  saved view. Stop auto-spin before using a handle.
- Click a part name to rename it, or edit its hex color, XYZ coordinates,
  dimensions and angles directly. View zoom accepts percentages. Enter
  commits an edit and Escape discards an active input before leaving the stage.
- Use **Add** for a new sphere. For a custom mesh, expand the mesh row to
  reveal the primitive shapes.
  Choosing a primitive on a custom surface replaces that surface. Use undo to
  restore it. The editor can duplicate or remove a part, retaining at least one.
- **Exit** or Escape restores the 2D layout. Move and resize the outer layer there.
  Select the layer in Layers or click **3D stage** to resume editing.
- **Export GLB** in the inspector writes the visible parts of the selected
  stage. The file carries one named mesh node per part, its group, local
  translation, quaternion, scale, normals, PBR material and optional vertex
  illumination for static models. Rigged exports include joint hierarchies, skin weights and all clips. 100 stage units equal one meter. Camera movement, spin, the
  grid, 2D siblings and tool handles stay in the editor. Static PNG and PDF
  export use the saved camera. Keep the source document for editing.
- To open a stage directly on desktop, pass `--3d-stage file.op`. A separate
  single-instance port lets it coexist with the regular 2D editor.

## Measure distance

Pause playback and turn off auto-spin. Choose the ruler and click two points.
The points can lie on different parts, including locked parts. Click again
to start a new measurement. Hide an obstructing part before measuring behind it.

The first three buttons at the upper left toggle independent snap targets.
Blue means enabled. A symbol and label preview a target within 10 logical
pixels of the pointer. After picking the start, hover over a target to preview
the distance. Turn all three switches off for free surface picking.

- **Vertex** (square) includes the cone tip and corners on custom meshes.
- **Edge midpoint** (triangle) uses straight feature edges. Rounded boxes
  use nominal corners and midpoints derived from their size, so the marker
  may sit slightly outside the rounded surface.
- **Circle center** (crosshair) includes circular cylinder caps, cone bases,
  the center of a ring and inferred circular rims on custom meshes. A center
  can lie in empty space. A stretched elliptical rim has no circle target.

For custom meshes the ruler joins coincident vertices, skips flat diagonals
and looks for boundaries and creases of at least 20 degrees. It checks
isolated closed loops of at least 12 samples for planarity and a common
radius. This can miss irregular meshes or interpret a regular polygon as
a circle. When projected points nearly coincide, the nearer side takes
priority. Rotate the view or zoom in to separate them.

The fourth button fits the model for measurement. Toggle it again to
restore the original magnification. Open the [four-hole panel](examples/four-hole-panel.op)
and try this view. The panel measures 80 × 50 × 3 mm and the four holes
have a diameter of 3.2 mm. The expected center spacing on one face is
68 × 38 mm. This is a mesh fixture. Its local Z coordinates span 0.3
stage units at a Z scale of 1.

The readout shows the approximate 3D straight-line distance in stage units
and in millimeters at GLB export scale (100 units = 1 meter). The result
depends on the mesh and where you clicked. Check the original dimensions
and scale before using it for fabrication.

Viewers can measure locally. Picking points leaves the selection, document,
undo history and exports unchanged. Wheel zoom, background orbit and the
orientation widget keep both points in place. Camera edits still follow the
usual permissions and undo behavior. Changing tools, editing geometry,
resuming playback or leaving the stage clears the ruler. Press Escape to
clear the points first, then Escape again to leave the stage.

## From references to a native model

Attach a drawing or consistent views to a vision-capable agent. Ask it to **build an editable 3D model**. The embedded [image-to-3d skill](../crates/op-ai-skills/skills/knowledge/image-to-3d.md) guides the agent through shape measurement, part construction, material tuning and comparison. The model interprets the image. The native tools accept structured geometry. A single view leaves unseen depth uncertain.

The full MCP catalog exposes `get_guidelines` with `{"topic":"image-to-3d"}`, `create_3d_scene`, `get_3d_scene`, `update_3d_scene` and the two export tools. The lean catalog omits the modeling tools. In OP Studio use the full catalog for this workflow. An external agent can also load the exported skill without connecting to an editor.

```sh
op skill:export image-to-3d --out ./skills
op tools
op 3d create @docs/examples/pendant.json
```

The CLI uses the editor's HTTP MCP endpoint. If no editor is running, start a dedicated local document with `op start --headless --file study.op`. Check the connected document before writing. Replace NODE below with the returned nodeId. Create accepts either a bare scene with parts or the full MCP envelope. Create and update accept inline JSON, `@file` or stdin via `-`.

```sh
op 3d get NODE --part drop
op 3d update NODE '{"part":{"id":"drop","clearcoat":0.65,"coat_roughness":0.18},"view":{"yaw":45,"spin":false}}'
op export --item NODE --format png --output oblique.png
op 3d update NODE '{"view":{"yaw":0}}'
op 3d export NODE --output pendant.glb
```

The last command is equivalent to `op export --item NODE --format glb --output pendant.glb`. On MCP, `export_item` returns `bytes_base64` for one stage. Omit itemId to use the selection. The batch tool `export_nodes` returns one result per node. Check each entry for errors. Save the editable source, too.

### Cross sections

Use `surface.loft` for shapes measured from front and side silhouettes. Each row is `[y, centerX, centerZ, radiusX, radiusZ]` in normalized part space. Supply 2–128 rows in increasing Y order with a spacing of at least 0.00001. Radii must stay positive. Keep each entire ring inside the centered unit cube after the thickness multiplier. The stage interpolates the four outline edges, builds elliptical rings and closes both ends. Choose sides from 3 to 40. See the [pendant example](examples/pendant.json) for a tapered pearl and a separate swept loop. Send the full modified recipe when updating surface.

### Reflection controls

Every value below is in the range 0–1. For each material, move the light while keeping the camera still to distinguish reflections from the base color.

| Field | What changes |
| --- | --- |
| `specular` | Strength of the nonmetal reflection |
| `clearcoat`, `coat_roughness` | Intensity and blur of a second glossy top layer |
| `sheen`, `sheen_roughness` | Strength and width of the edge reflection on fabric |
| `anisotropy` | Stretch of a highlight along the UV tangent |

The GLB writer records active effects using [specular](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_materials_specular), [clearcoat](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_materials_clearcoat), [sheen](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_materials_sheen) and [anisotropy](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_materials_anisotropy) extensions. Viewers with limited extension support can use the base metallic and roughness values. Lighting and tone mapping depend on the viewer.

### Orthographic matching

Use `camera_target` to orbit a detail in place. The three world coordinates select the centre shared by the stage, picking, and native export. The camera moves while part transforms and visibility stay unchanged. Omit this field or set it to null to orbit the origin. Coordinates must be finite and in the range −100000 to 100000. Existing documents omit this property.

```sh
op 3d update NODE '{"view":{"camera_target":[0,77.2,0],"orthographic_height":31,"yaw":30,"pitch":0,"spin":false}}'
op 3d update NODE '{"view":{"camera_target":null,"orthographic_height":null}}'
```

Set `orthographic_height` to a positive vertical span in stage units (0.01–100000). At zoom 1 a 362 by 362 stage with height 362 projects one stage unit to one logical pixel regardless of depth. The same parallel projection applies to export, picking and edits. Set the property to null to switch back to perspective. The field is omitted for legacy scenes. Use a build supporting this property to open an orthographic document.

```sh
op 3d update NODE '{"view":{"orthographic_height":362,"zoom":1,"yaw":30,"pitch":0,"spin":false}}'
op export --item NODE --format png --output matched.png
op 3d update NODE '{"view":{"orthographic_height":null}}'
```

## Model authoring tools

Use the full MCP catalog or a connected chat/design agent. The same native
model is shared by the stage, tool calls and export. Have the agent list the
page with `batch_get` before editing an existing node.

Example arguments for `create_3d_scene`

```json
{
  "name": "Signal light",
  "x": 32, "y": 32, "width": 480, "height": 480,
  "scene": {
    "yaw": 24, "pitch": 12, "shadows": true,
    "parts": [
      {"group":"Stand","id":"Base","kind":"cylinder","size":[125,18,125],"at":[0,-68,0],"color":"#344259"},
      {"group":"Stand","id":"Stem","kind":"cylinder","size":[21,78,21],"at":[0,-22,0],"color":"#D49C4E"},
      {"group":"Light","id":"Bulb","kind":"sphere","size":[94,94,94],"at":[0,55,0],"color":"#FFC665","emission":0.6}
    ]
  }
}
```

Use the returned `nodeId` in the following calls.

| Tool | Example arguments |
| --- | --- |
| `get_3d_scene` | `{"nodeId":"n1"}` |
| `update_3d_scene` | `{"nodeId":"n1","part":{"id":"Bulb","color":"#76F2C6"},"view":{"yaw":45}}` |
| `export_nodes` | `{"nodeIds":["n1"],"format":"glb"}` |

An update merges the fields of a named part. New parts require `kind`.
Use `removePart` to delete by id. The full MCP export returns
`files[].bytes_base64`. Camera controls include yaw, pitch, light azimuth,
zoom, shadows, spin, vertical field of view (`fov`, 6–100 degrees) and indirect
illumination (`fill_light`, 0–1). The stage origin is at the center, +Y up, +Z toward
the viewer at zero yaw. Rotations are XYZ Euler angles in degrees.

`kind` supports `box`, `sphere`, `cylinder`, `cone`, `torus` and `capsule`.
For a custom surface, add `surface` as an array of counterclockwise triangles.
Each triangle contains three xyz positions in the centered unit cube (−0.5
through +0.5). `size` scales the surface. Editing a transform, group, material
or color leaves the custom surface intact. Omit `kind` during these updates.
The read tool returns triangle counts instead of the packed geometry.
## Carved relief and tapered paths

Choose **Add** and then **Relief** or **Sweep** to try an editable template.
On a custom mesh the shape choices are behind the geometry disclosure. The
inspector edits profile width and, for relief, the depth multiplier. The profile
lives in the source document so edits regenerate the mesh without flattening it.

To build a custom profile, supply an object for `part.surface`. Here is a
carved plaque with a curved ridge above it.

```json
{
  "sides": 12, "thickness": 1, "depth": 1,
  "sweeps": [[[-0.38,0.23,0.06,0.04],[0,0.36,0.1,0.05],[0.37,0.23,0.12,0.008]]],
  "relief": [{
    "origin": [-0.45,-0.45,0], "u": [0.9,0,0], "v": [0,0.9,0],
    "offset": [0,0,0.08], "grid": [64,64],
    "lines": [[[0.1,0.24,0.075],[0.5,0.67,0.035],[0.9,0.24,0.075]]]
  }]
}
```

- Each sweep is a list of `[x,y,z,radius]` points. Tube sections use a
  transported frame with 3–40 sides. Use a smaller radius toward a tip.
- A relief is a grid on the plane spanned by `u` and `v` from `origin`.
  Its strokes use `[u,v,radius]` in the patch's own unit square. The
  displacement at each ridge is `offset` times `depth`. Use 3–180 grid cells
  per edge, thickness 0.05–3 and depth −3 to 3. Keep generated coordinates
  inside the local cube. A rejected edit leaves the previous shape intact.
- `get_3d_scene` with `nodeId` and `partId` returns the named part and its
  sculpt recipe when available. Send the modified surface back in a patch
  to that part. Source triangles without a recipe report a null surface.

## Surface and lighting

Expand **Material** for plain color, stone, gold, iron, timber, glaze, snow,
silk, fur, satin, pearl or lace. The inspector and modeling tools seed the
numeric settings when you select a new finish. Explicit values override presets. `finish` selects the procedural maps. `roughness`,
`metallic` and `emission` range from 0 to 1. `bump` sets normal strength
(0–4), `tile_size` sets one repeat in model units (0.1–1000) and `smooth`
sets the normal crease angle for custom surfaces in degrees (0–180).

The stage uses directional lighting, a procedural sky reflection, material
response and optional shadows. GLB embeds the albedo and tangent-space normal
textures with UVs, tangents, vertex visibility and standard metallic-roughness
parameters. It contains static geometry. Lighting depends on the receiving
renderer. Retain the original stage for further procedural edits.

## Storage and bounds

The layout rectangle holds a versioned `op:3d ` JSON payload in `explain`.
The native loader turns it into an in-memory model widget. Custom surfaces
use zlib-compressed little-endian float32 triangle positions encoded as base64.
The optional `ao1:` encoding appends three linear visibility bytes per triangle.
The `vc1:` encoding stores a painted surface: shared vertices, each with a
display color, a normal and ambient visibility. The color multiplies the part's
`color`, so use white to show it unchanged. The authored normals replace
`smooth`. Supply it to the surface tools as an object with `vertices`, `faces`
and `colors` (RGB, 0–255), plus optional `normals`, `visibility` (0–1) and
`strands`. Set `strands` for hair or fur: a strand keeps the light of the skin
it grows from instead of turning dark at the silhouette. One part holds at most
65,536 vertices. Builds without this encoding cannot open the document.
The `sc1:` encoding stores a compressed sculpt recipe. The payload is limited
to 32 MiB, 256 named parts, 65,536 triangles per custom surface and 1,600,000
custom triangles per stage. Coordinates span −1000 to 1000.
Sizes span 1 to 1000. Use the inspector or AI tools to edit solid parts and
the AI surface input to author arbitrary faces. The current stage is a part
editor. It does not offer vertex sculpting or GLB import.

## Native skeletal animation

A native stage can carry an optional `rig`. Each bound part has its own
`skin`. Ordinary scenes omit both. Bind geometry is immutable during playback.
Use a build that understands these fields to edit the file. Older builds can
reject the extended scene.

### Stage controls

Open a rigged document with `openpencil-desktop --3d-rig animal.op` to start
in Orbit mode in a separate window. Click the clip name to cycle clips, the
timeline to seek and pause, or the start button to rewind. Bones toggles the
joint overlay. Click a joint or step with the previous button and bone name.
The axis button cycles X, Y and Z. A rotation step writes a key at the cursor
and supports Undo. Edit binding opens a preview panel for the current part. Use the top
arrows to choose a part and the next row to choose a joint. Rigid replaces
the part binding. Blend + adds a layer at 50% strength. Switch layers,
swap their joint, adjust strength in the bar or in five-point steps, or
remove a layer. Link matching fur includes unlocked companions with the
same initial skin. Apply commits one undoable change. Cancel discards
the preview. Set default stores the selected clip and either playback from
the start or the paused pose. Play, pause, clip audition and scrubbing
are transient. Set `rig.active`, `rig.playing` and `rig.time` in the file to
control the initial playback state.

Create rig starts a three-second clip with one joint per part. Part zero is
the root and all other parts are its children. This shortcut applies to scenes
of at most 128 unlocked parts. For articulated chains and blended skin use
the native data below.

### Minimal example

Save the JSON as swing.json and create the scene with `op 3d create @swing.json`.
The tip swings around the hinge pivot.

```json
{
  "parts": [
    {"id":"Stand","kind":"cylinder","at":[0,-38,0],"size":[12,80,12],"color":"#577684","skin":{"bone":0}},
    {"id":"Arm","kind":"box","at":[29,3,0],"size":[62,10,10],"color":"#E69A61","skin":{"bone":1}}
  ],
  "rig": {
    "bones":[{"name":"Base","pivot":[0,-78,0]},{"name":"Hinge","parent":0,"pivot":[0,3,0]}],
    "playing":true,
    "clips":[{"name":"Swing","duration":2,"tracks":[{"bone":1,"keys":[
      {"time":0,"rotation":[0,0,-25]},
      {"time":1,"rotation":[0,0,55]},
      {"time":2,"rotation":[0,0,-25]}
    ]}]}]
  }
}
```

### Data and round trip

- Set `rig.preserve_volume` to `true` to blend rigid joints with dual quaternions in the stage. This can retain the thickness of elbows and wrists during large rotations. It defaults to false. A palette with scale, shear or reflection uses affine blending. Animated GLB carries standard linear skin weights, so other viewers can show a different contour during bends.
- Bone indices start at zero. Store parents before children. Pivots are
  absolute rest coordinates in stage units. All rest axes initially align.
- A key holds a time in seconds, optional XYZ translation relative to rest,
  XYZ Euler rotation in degrees and scale. Missing TRS fields default to
  zero, zero and one. Each track has increasing times within its clip.
  Rotation uses shortest-arc quaternion interpolation. Translation and scale
  are linear. End poses hold. Use matching start and end keys for a loop.
- A skin with only `bone` follows it rigidly. A connected `chain` instead
  interpolates between the endpoints of the closest rest-pose bone segment.
  A list of `blend` entries overlays smooth directional influences in order.
  Each entry gives `bone`, `from`, `to` an optional strength from 0 to 1 (default 1), and an optional ellipsoid `mask` of
  [centerX, centerY, centerZ, radiusX, radiusY, radiusZ]. The four retained
  weights are normalized for each vertex. Coordinates use bind-pose stage space.
- The existing scene, part and mesh limits still apply. Rig bounds are 128
  bones, depth 32, 32 clips and 65,536 keys across the rig. Up to 16 blend
  entries and 64 chain joints are allowed per part.
- The full MCP tools create_3d_scene, get_3d_scene and update_3d_scene read
  the same data as the CLI. Pass a complete rig to replace the skeleton.
  `op 3d update NODE '{"part":{"id":"Arm","skin":{"bone":0}}}'` rebinds
  a part. Keep existing indices valid when replacing a skeleton.
- GLB export bakes bound vertices into meters and writes a shared skin,
  inverse bind matrices, joint and weight attributes, and all animation clips.
  View controls, editor overlays and timer state stay out of the asset.
  Some external viewers require choosing an animation manually.

### Optional measured turntables

For isolated parts, an orthographic studio preview can carry angular samples
of outgoing light alongside the editable material. The surface prefix is
`vr1:`, followed by standard Base64 of one zlib stream. Its payload consists
of the following fields in order.

1. A little-endian u32 length of the raw vc1 payload, followed by three
   little-endian f32 values for pitch (degrees), light (degrees) and fill.
2. A complete uncompressed vc1 payload of the stated length.
3. Twelve blocks at yaw 0 through 330 degrees, increasing by 30. Each block
   contains one RGBA8 per vc1 vertex in vertex order. RGB is unpremultiplied
   display color. A represents confidence and never changes mesh opacity.

Use an orthographic view, enable softbox, disable shadows and leave the part
unrigged or select a clip with only identity keys. The viewport interpolates samples around the yaw seam and reduces
their influence as the pitch, lamp or fill moves away from calibration.
Turn off softbox or switch to perspective to examine the underlying material.
A nonzero X/Z rotation, emission or non-identity animation keys also disable the capture. The
native GLB exporter intentionally keeps only relightable material data.
The renderer never needs source images or camera-facing geometry. Older
builds cannot decode vr1. Rust callers constructing camera and scene literals
can use `orthographic_height: None` for the original perspective behavior.
