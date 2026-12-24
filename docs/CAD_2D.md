# Draft in millimeters

![The desktop editor showing a dimensioned drawing and its four-hole solid](../screenshot/cad-linked-panel.png)

## On the canvas

Click **CAD** below the cube in the left toolbar. On a blank page the
first confirmed shape creates a calibrated drawing. Existing CAD frames
keep their origin and scale. If there are several, select the frame you
want before entering CAD. A new frame goes alongside existing design work.

Choose **Samples** and click a thumbnail to open an editable copy on a new
page. Your previous drawing stays on its page. To try the linked preview,
open the [four-hole plate](examples/linked-panel.op), click **+** by Width,
then **Apply**. The width changes from 80 to 81 mm and the horizontal
hole spacing changes from 68 to 69 mm. Use Undo to go back.

| Sample | What to try |
| --- | --- |
| [Spur gear](examples/cad-gear.op) | Change the thickness, then tilt the view to see the keyway and web pockets. |
| [Brake rotor](examples/cad-rotor.op) | Switch to Top and measure between two mounting holes. |
| [Instrument panel](examples/cad-console.op) | Select the display cutout in 3D and find the corresponding outline. |
| [Combination wrench](examples/cad-wrench.op) | Inspect the 12-point socket and export the inner and outer profiles. |

<details>
<summary>View the 24-tooth spur gear in the editor</summary>

![Dimensioned spur gear with a 6 mm keyway and its linked 3D preview](../screenshot/cad-gear.png)

</details>

These examples demonstrate geometry and file exchange. The tooth profiles
and radii use straight segments. Verify tolerances, material and loads
separately before considering manufacture. For 2D drawings, try the
[layout](examples/cad-layout.op) or [profile](examples/cad-profile.op).

### Drawing by hand

Select a tool by name and click on the drawing. The strip below the tools
shows the next point to choose. **Finish** ends an open polyline. Click
its first point to close it. **Cancel** clears the current operation.

Keyboard shortcuts are optional. To try numeric entry, follow these steps.

1. Press **L**, type `0,0` and press Enter. Turn on ortho with **F8**,
   point to the right, type `100`, then press Enter.
2. Press **C** and hover over the midpoint. Click when the marker appears,
   enter `10` and press Enter. This sets the radius in millimeters.
3. Press **L** and hover where the circle crosses the line. Click the
   intersection at 40 or 60 mm. Type `@0,25` and press Enter.
4. Use **V** to pick an outline, Delete to remove it and the usual undo
   and redo shortcuts to step through edits. Escape cancels unfinished
   input. Escape again or the close button returns to design mode.

Click to place points or type coordinates with Enter. **R** takes opposite
corners of a rectangle. A length follows the pointer. For a line, `25<30`
means 25 mm at 30 degrees counterclockwise from +X. Coordinates override
snaps and ortho. **F3** toggles snapping to endpoints, midpoints, centers
and intersections. The chain button starts each new line at the last end.
The fit button brings the drawing frame back into view.

### Curves and precision edits

**A** draws an arc from its start through a second point to its endpoint.
**P** starts a polyline. Pick or type successive vertices, then press Enter
with an empty input for an open path or return to the first vertex to close.
Backspace removes an unconfirmed vertex when the input is empty. When drawing
a line, move near a perpendicular foot or a tangent point to snap to it.
**G** shows a visual grid whose spacing adapts to zoom.

Open **Edit & dim** or use the following shortcuts.
Select geometry by its outline. A completed edit takes one undo step.

| Key | Operation | After choosing the object |
| --- | --- | --- |
| M / D | Move / Copy | Pick a base and a destination, e.g. `0,0` then `@20,-5` |
| Q | Rotate | Pick the pivot and enter the counterclockwise angle in degrees |
| I | Mirror | Give two points on the mirror axis |
| O | Offset | Type a positive distance and click on the desired side |
| T | Trim | Pick a boundary first, then the portion to discard |
| E | Extend | Pick a boundary first, then the end to extend |
| F / H | Fillet / Chamfer | Pick two straight edges on the sides to keep. Enter the radius or equal setback |

Trim uses one boundary object per operation. A boundary may have multiple
edges. Corners split the participating paths into separate segments.
Offsets use mitered joins and reject collapsed edges and self-crossing
results. For interactive offset validation the limit is 4,096 polyline
segments. Arc paths use cubic control handles for display. CAD checks
the handles when reading a path so a deformed arc loses its circular snaps.

### Layers, symbols and text

* **Y** opens the layer sheet. Use **+** to create a layer and click its
  name to activate it. Rename it in OP's normal layer tree. The swatch,
  millimeter width and line sample cycle through preset colors, line
  weights and continuous, dashed, center or dotted lines. The eye and
  lock control visibility and editing. Select a shape with **V**, then
  click the arrow on a layer row to move the selection there. Layer 0
  is the original board level and keeps a fixed default style.
* **N** takes a top-left insertion point, then a text height in mm
  (Enter defaults to 5). Type with the native text editor. Escape finishes.
  Use OP's design text tools for further styling.
* **U** toggles a translucent solid fill on a circle, rectangle or closed
  polyline. Pick its outline.
* **B** takes two corners of a window. Enclosed unlocked shapes on the
  current layer become a named group. **J** picks an existing block by
  its outline and places copies by the upper-left corner until Escape.
  Each copy has independent children. **X** explodes a block at its
  current position. The original and the copies can be edited separately.

### Dimensions and measurement

Use **S** for horizontal, **K** for vertical or **W** for aligned dimensions.
Pick the two references, then place the dimension line. Use **Z** to measure
the angle between two straight edges. Pick each on the desired side of the
vertex, then click to place the arc. **[** and **]** take a circle or arc and
place a radius or diameter leader. All linear values use millimeters.

Point dimensions can bind to endpoints, midpoints, centers and intersections.
Free points retain their coordinates. Each dimension is a native group with
a versioned definition. The canvas resolves its source IDs on every display.
Missing references are flagged in red. Restore the source with Undo or
select the dimension with **V**, delete it and place a new one.

For a temporary reading use **=** and pick two points. **/** inspects one
outline for length and, on simple closed polygons and circles, area.
Neither operation writes to the document.

### Exchange and plotting

Click **Files** in the CAD toolbar or press **F2** to open the DXF and
print sheet. Import creates a separate frame next to existing designs and
can be undone in one step. Choose A3 or A4,
orientation and the drawing-to-paper ratio, then save the PDF. Use the
window button to specify two opposite corners in model space. Full plots
that exceed the 10 mm paper margins at the chosen scale are rejected.
Print at actual size with no printer scaling.

The DXF reader accepts UTF-8 text model space up to 32 MiB. Open a DXF
to see counts, units, conversions and skipped records. Use the arrows to
page through the report. Press Escape to dismiss it and F2 to reopen it
from the file sheet. The report lasts for the current CAD session.

Blocks expand into editable objects. Signed circular segments stay in one
polyline. Linear and aligned dimensions can follow identifiable points.
Check the [DXF compatibility notes and sample drawings](CAD_DXF.md) before
using a drawing for fabrication.

Both writers use visible geometry. DXF writes AC1021 in mm and preserves
outlines. PDF includes fill shading. Keep the original DXF and the .op file
for links, hidden content, blocks and fill settings.
In PDF, Unicode titles outside the Latin repertoire use vector outlines
from the bundled Noto Sans SC face.

## Command line

Create a new, editable OP Studio drawing without starting an editor server. Build the CLI with `cargo build --locked -p op-cli` and run it from the repository root.

```sh
target/debug/op cad draw 'LINE 0,0 100,0; CIRCLE 50,0 10' --out line-and-circle.op --scale 6
target/debug/op cad dxf line-and-circle.op --out sketch.dxf
target/debug/op cad import sketch.dxf --out restored.op
target/debug/op cad pdf restored.op --paper a4 --scale 1:1 --out sketch.pdf
```

This draws a 100 mm horizontal line and a circle of radius 10 mm at its midpoint. The two intersections are at (40, 0) and (60, 0) mm. Open the resulting file in OP Studio. Each shape can be selected, moved or deleted separately. Use a new output path each time to preserve hand edits.

## Input

Coordinates are in millimeters. Positive X points right and positive Y points up. Use decimal points for fractions. Separate coordinates with a comma and successive points with a space. The first point of each command is absolute. Prefix a subsequent point with `@` to supply a displacement from the preceding point.

| Command | Arguments | Example |
| --- | --- | --- |
| `LINE` | Two or more points. Each consecutive pair creates a separate segment | `LINE -5,0 20,10 @5,-10` |
| `PLINE` | Connected vertices and optional `CLOSE` | `PLINE 0,0 30,0 10,40 CLOSE` |
| `ARC` | Start, point on arc and end | `ARC 10,0 0,10 -10,0` |
| `RECT` | Two opposite corners | `RECT 0,0 @80,50` |
| `CIRCLE` | Center and positive radius | `CIRCLE 6,6 1.6` |

Commands are case insensitive. Separate them with a newline or a semicolon. A hash mark begins a comment that lasts until the next line. Pass text directly, use `@filename` to read a text file or pass `-` to read standard input. Invalid geometry stops the operation before the output file is created.

## Draw the four-hole panel in two dimensions

```sh
target/debug/op cad draw - --scale 7 --out panel.op <<'DRAWING'
RECT 0,0 80,50
CIRCLE 6,6 1.6
CIRCLE 74,6 1.6
CIRCLE 6,44 1.6
CIRCLE 74,44 1.6
DRAWING
```

The four circles have a diameter of 3.2 mm. Their centers are 68 mm apart horizontally and 38 mm apart vertically. Click **Flat part** to link this drawing to a solid. The [standalone stage model](examples/four-hole-panel.op) has the same dimensions and can be used to test the [3D stage ruler](3d-stage.md).

## Canvas coordinates and limitations

The optional `--scale` argument sets canvas units per millimeter. It defaults to 1. At scale 7 the 80 mm rectangle spans 560 canvas units. The standard inspector displays canvas units. This setting does not configure a physical print scale.

The frame's `explain` field stores a versioned `op:cad` calibration with `topLeftMm` and `unitsPerMm`. For an untransformed frame, subtract the upper-left X coordinate from engineering X and multiply by the scale. Subtract engineering Y from the upper-left Y coordinate and multiply by the same scale. Moving the whole frame on the design canvas keeps the local origin intact.

Segments are two-anchor paths, rectangles are native rectangles, and circles are equal-width ellipses. OP's ordinary vector tools can freely alter those shapes, including stretching a circle into an ellipse. Such an ellipse loses its circular snaps. The dimension tools report the current geometry and do not constrain edits.

## Chat and MCP

Use a tool-enabled model with a request such as “Draw an 80 by 50 mm
rectangle with four diameter 3.2 holes inset 6 mm from each edge. Dimension
the hole spacing.” Follow up with “Move the upper right hole 2 mm left.”
Check the measurements before using a result. A text-only provider can
propose commands but cannot confirm that a drawing has changed.

With the full MCP catalog, inspect the active page before writing. Pick
a board explicitly when several are present. For example, on a blank page
of the running editor use the following commands.

```sh
op cad_inspect
op cad_edit 'operations=RECT 0,0 80,50; LAYER Holes; CIRCLE 6,6 1.6; CIRCLE 74,6 1.6; LAYER Dimensions; DIMX 6,6 74,6 40,-7'
op cad_inspect
```

Read the actual IDs and revision from the last inspection. Pass
`boardId` and `revision` with the next edit. The preview uses a simulated
allocator. Inspect again after a write for authoritative IDs. Inspection
returns up to 100 visible objects per call (use `offset` to continue),
layers including hidden ones and the first 100 visible dimensions.
Hidden geometry is excluded. Objects inside blocks are read-only.

- Draw with the offline LINE, RECT, CIRCLE, PLINE and ARC syntax. Use
  `LAYER name` to create or switch layers inside a batch and `LAYER 0`
  for the base layer. Add text with `TEXT x,y height label`.
- Use DIMX, DIMY, DIMALIGNED or DIMANGLE with two absolute picks and
  a placement point. DIMR and DIMD take a point on a circular edge and
  a label position. Picks use the same binding rules as the canvas.
- Modify by ID with MOVE or COPY and a delta, ROTATE and pivot plus
  degrees, MIRROR and two points, OFFSET and distance plus a side point,
  RADIUS and a circle radius, or RESIZE and a rectangle width and height.
  RESIZE fixes the lower left corner.
- Separate commands with semicolons or newlines. Each call allows up to
  256 commands and 64 KiB. One failed command rejects the entire batch.
  One undo restores the drawing. Use `cad_delete` with a single `id` for
  removal. Read-only MCP sessions can inspect drawings.

## Flat parts

Click **Flat part** to open the part panel. Click the outside contour
and each opening, or select all closed contours if every inner shape
should be cut. When no outer edge has been picked, the largest bounding
box determines the candidate. Enter the thickness or choose **Use example**,
then click **Create flat part**. One calibrated board can contain one linked part. Notes, other
shapes and annotations are independent. Hidden linked contours continue to
cut material. Locked or hidden members cannot be repositioned by a resize.

Click a value to replace it. Tab advances to the next field. Press Enter
or click Apply to commit all fields together. In Dimensions, editing only
the thickness preserves the current width and height at full precision.
Gray examples stay out of an edit until you choose **Use example**.

For keyboard entry, select a mode and type a comma-separated sequence
in millimeters. Press Enter to apply it.

| Key | Input | Meaning |
| --- | --- | --- |
| S | 100,50,3 | Width, height, thickness. The lower left stays put. |
| H | 20,20,4 | Hole center X, Y and diameter. |
| W | 40,25,24,12 | Window center X, Y, width and height. |
| G | 2,2,6,6,3.2 | Columns, rows, center insets X and Y, diameter. |
| I | 6,6,3.2 | Reset edge insets and diameter for all circular openings. |
| U | Enter | Unlink the part and keep all drawing objects. |

Click a through cut and use Delete to remove it. Undo restores the
original reference. Click **Flat part** again if the panel closes. A centered
opening follows the center. Others keep their nearest edge distance per
axis. Grid points interpolate between edge insets. Moving a point manually
releases that axis from the pattern on the next resize.

Profiles must be circles, rectangles or simple closed straight polylines.
Join disconnected edges first by redrawing them as a closed polyline.
Up to 256 openings and 4096 total input vertices are supported, with at
most 2048 vertices per polyline. Reject touching or nested cuts, crossings
and out-of-bounds openings. The part references live drawing IDs. Editing
nodes outside CAD may invalidate those references. Restore them with undo,
or unlink and select the intended contours again.

For MCP, inspect after drawing the outline. Substitute its actual id in
`PLATE outerId 3; GRID 2 2 6,6 3.2`. To use existing openings, list
their IDs after the thickness and omit GRID. Use `SIZE 100 50 3` for a
linked resize and `WINDOW 50,25 24 12` for a centered opening. The
inspection result includes the linked IDs, dimensions, net area, volume
and minimum geometric clearance between contours. No machine-specific
limits, kerf compensation or tool paths are assumed.

### Check the solid

1. Open [linked-panel.op](examples/linked-panel.op). A standalone linked
   plate opens in CAD. **Flat part** and **3D preview** toggle the panels.
   On narrow canvases, switch between the two panels to leave room for
   the drawing. The optional shortcuts are **F4** and **F6** inside CAD.
2. In **3D preview**, click **Top**, then **Measure**. Click the two lower
   hole centers from left to right. Expect 68 mm. Pick another pair for a new
   measurement. For noncircular openings the reference is the center of
   the opening's bounding box. Selection is shared with the drawing.
3. In **Flat part**, set Width to `100` and click **Apply**. The horizontal
   spacing becomes 88 mm. The vertical spacing stays at 38 mm. The holes
   keep their 6 mm center insets. Undo and check the original dimensions.
   Duplicating a whole frame gives the copy its own references.
4. Try the [L-shaped bracket](examples/linked-bracket.op) to inspect a
   window. To test an array on a new board, draw a rectangle from `-20,-5`
   to `120,75`, click **Flat part**, pick the outline and enter thickness `2`.
   Press **G** in the part panel and enter `14,8,5,5,5` for 112 holes.

The preview mesh is rebuilt from the linked geometry. Only the drawing
and its part definition are saved. Area and volume use the drawing's
analytic profiles. The preview and binary STL approximate circular edges
with straight segments. A failed resize leaves the drawing unchanged.
If an outside edit breaks a profile, repair it before exporting.

### Export contours or a mesh

With the part open, **Files** offers a cut DXF and a binary STL alongside the
ordinary drawing exports. The cut file contains only linked closed contours,
with `CUT_INNER` before `CUT_OUTER`. It excludes dimensions, text, fills and
construction geometry. Use millimeters when importing the STL. Inspect
the result and set stock, tolerances and tooling in your manufacturing
software before machining.

```sh
target/debug/op cad cut docs/examples/linked-panel.op --out contours.dxf
target/debug/op cad stl docs/examples/linked-bracket.op --out bracket.stl
```
