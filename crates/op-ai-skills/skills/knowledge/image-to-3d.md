---
name: image-to-3d
description: Build or refine editable native OP Studio 3D models from a photo, drawing, ImageGen concept or multiview sheet. Use for 图转 3D, reference-based modeling, part edits and GLB delivery.
phase: [generation]
trigger:
  keywords: [image-to-3d, image to 3d, photo to 3d, 3d model, 3d modeling, 3d modelling, 3d mesh, 3d stage, create_3d_scene, update_3d_scene, get_3d_scene, glb export, export glb, 图转3d, 图转 3d, 图片转3d, 图片转 3d, 转成3d, 转成 3d, 做成3d, 做成 3d, 3d建模, 3d 建模, 3d模型, 3d 模型, 3d舞台, 3d 舞台, 三维建模, 三维模型, 三维舞台, 看图建模, 照图建模, 按图建模, 多视图建模, 三视图建模, 四视图建模, 根据图片建模, 参考图建模, 还原成3d, 还原成 3d, 导出glb, 导出 glb]
priority: 12
budget: 2150
category: knowledge
---

# Image to editable 3D in OP Studio

Use this workflow when the requested deliverable is a model. Answer questions without editing. A request for a 2D interface, thumbnail, or style treatment alone stays in the 2D workflow. Preserve the source document and edits outside the requested object.

## Read the reference before making geometry

1. Inspect the supplied images. Distinguish geometry, material patterns, cast shadows and reflections. Record which view controls each feature. For a text-only design, use ImageGen when available and requested to design the object first. Keep an approved reference fixed. For missing views use that reference as the edit target if generation is allowed. Without image generation, work from available evidence and identify inferred surfaces.
2. Use matching orthographic front, side and back views to measure volume, plus a 45° view to check overlap. Add top or bottom only when needed. Ask for identical pose, focal length, object scale, trim placement and lighting across images. Verify top views look along the vertical axis. For a twelve-view turntable, label camera angles in 30° steps and check that asymmetric marks stay on the same physical side. Keep individual views when required. Resolve conflicting generated views in favor of the original. Never claim hidden details are measured.
3. Mark the bounding box, centerline, ground plane, widest rows, joints and seams. With target height H and front image height h, scale front pixel offsets by H/h. Measure x from the center and y upward from the bottom minus H/2. Align the side view by the same landmarks and measure depth independently. Align a real-world dimension if supplied. Otherwise choose a useful stage scale and explain it.

## Author native geometry

Inspect the active page and selection before a write. Use the available tool interface. On full MCP, call `get_editor_state` or `batch_get`, then `create_3d_scene` once for the target. On an existing layer start with `get_3d_scene` and keep its nodeId. Lean MCP needs the full catalog for these tools. The modeling agent interprets the reference and supplies geometry. The tools consume structured data, never a path to an image as a mesh.

- Separate editable components by stable unique part IDs and meaningful groups. Keep the view layer's x, y, width and height separate from part coordinates. Y points up, +Z faces the front camera at yaw 0. Use XYZ degrees, 100 stage units per meter, and a centered subject about 180–220 units high for a first view.
- Block out silhouettes with box, sphere, cylinder, cone, capsule and torus. For organic profiles, sample width and depth at matching heights. Use `surface.loft` with 2–128 rows of [y,centerX,centerZ,radiusX,radiusZ] from bottom to top. For each row take midpoints and half-widths of the front and side outlines. Divide offsets and radii by the corresponding part size. Make radii positive and keep the entire ring in the local cube. The editor interpolates and caps the rings. Use sides 24–40 for round objects. Check at grazing angles. Normalize vertices to the part-local cube [-0.5,0.5] before applying size and at. Supply `surface` as counterclockwise triangles or a procedural recipe. Retain kind for initial creation.
- Use `surface.sweeps` paths of [x,y,z,radius] for cords, rims and curved handles. A relief panel uses origin, u, v, offset, grid and lines of [u,v,radius]. Keep swept radii inside the cube. Use separate layers for silhouette-changing trim. Material maps carry smaller details. Limit each custom surface to 65,536 triangles and a scene to 256 parts, 1,200,000 custom triangles and 24 MiB. Split at actual seams.
- Match the base color before tuning light. Compare a moving highlight under a fixed view. Start with softbox lighting for cloth. Satin uses a narrow traveling highlight, lace uses openwork and opacity over a lining, pearl uses low roughness and fur uses bump for fiber length. Confirm finish names in the connected schema. Start with a finish preset and override only the fields that need tuning. Use roughness, metallic, opacity and these reflection weights in [0,1]. Decrease roughness to sharpen highlights, lower specular to dim dielectric reflections, and use clearcoat with coat_roughness to add a second glossy layer. For fibers, set sheen with sheen_roughness and anisotropy for directional highlights. Try satin with sheen 0.38, roughness 0.24 and anisotropy 0.7, or pearl with clearcoat 0.6 and coat_roughness 0.2. Avoid painting baked highlights onto the object.

A small example for a cream pendant with a curved brass loop follows. Use actual proportions and colors from the user's reference.

```json
{"name":"Pendant","width":480,"height":480,"scene":{"spin":false,"softbox":true,"yaw":0,"pitch":0,"parts":[
  {"id":"drop","group":"Body","kind":"sphere","at":[0,-25,0],"size":[104,136,62],"color":"#FFF0D6","finish":"pearl","roughness":0.21,"clearcoat":0.64,"coat_roughness":0.21,"smooth":70,"surface":{"sides":36,"loft":[[-0.50,0,0,0.035,0.035],[-0.43,0,0,0.29,0.29],[-0.18,0,0,0.49,0.49],[0.02,0,0,0.45,0.43],[0.26,0,0,0.28,0.25],[0.50,0,0,0.137,0.12]]}},
  {"id":"loop","group":"Hardware","kind":"box","at":[0,65,0],"size":[68,76,56],"color":"#D8AE63","finish":"gold","metallic":0.85,"surface":{"sides":16,"sweeps":[[[-0.12,-0.38,0,0.055],[-0.18,-0.20,0,0.055],[-0.29,-0.06,0,0.055],[-0.32,0.10,0,0.055],[-0.26,0.25,0,0.055],[-0.14,0.34,0,0.055],[0,0.37,0,0.055],[0.14,0.34,0,0.055],[0.26,0.25,0,0.055],[0.32,0.10,0,0.055],[0.29,-0.06,0,0.055],[0.18,-0.20,0,0.055],[0.12,-0.38,0,0.055]]]}}
]}}
```

## Refine and verify

- Read back the node and check IDs, bounds, materials and triangle counts. Request `partId` to recover a procedural recipe. Raw triangles may return a count and a null recipe. Retain source geometry separately.
- Patch the specific part with `update_3d_scene`, for example `{"nodeId":"n1","part":{"id":"drop","size":[110,136,66]},"view":{"yaw":45,"spin":false}}`. Replace n1 with the actual returned ID. Omit kind on material or transform edits because setting kind clears a custom surface. A new part requires kind. Remove only a requested part with removePart. Respect locked layers.
- Record the original camera. Match front, side, back and oblique framing with yaw 0, 90, 180 and 45, pitch 0 and spin off. Compare renders at equal height against the references. Fix outline and thickness before seams, color, texture scale and glints. Check floating parts, clipping, inverted faces and gaps. Restore the chosen camera. When renders are unavailable, report structural checks only.
- Save the editable .op when requested. For GLB, use `export_item` with itemId and format glb or `export_nodes` with nodeIds and format glb. Decode bytes_base64 from the result or each files entry. Check errors, glTF magic and visible node names. GLB is a static delivery copy. Report which angles were inspected and any remaining differences.

## External CLI

With the full OP Studio server running, use `op tools` to check capabilities. A local CLI can also launch `op start --headless --file study.op` for an isolated document. Save the example JSON as pendant.json and substitute the real node ID for NODE.

```sh
op 3d create @pendant.json
op 3d get NODE --part loop
op 3d update NODE '{"part":{"id":"drop","size":[110,136,66]},"view":{"yaw":45}}'
op export --item NODE --format png --output check.png
op 3d export NODE --output pendant.glb
```

Use the CLI only when shell access is available. A host with native tools can perform the same edits directly. A reference image on a plane or an imported GLB cannot stand in for an editable reconstruction.
