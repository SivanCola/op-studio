# DXF exchange in the CAD workspace

Open the compass tool and press **F2**, then choose **Import DXF**. Each
successful import creates a separate drawing frame. Undo removes the entire
import in one step. Keep the source file for reference.

## Read the report before editing

The report gives millimeters per source unit, counts of geometry, text and
native linear dimensions, and the number of skipped records. It counts
dimension lines and labels as part of their dimension. Static dimension
pictures contribute ordinary geometry and text. Hidden content contributes
to import counts but stays out of visible exports.

Use **Left** and **Right** or the arrow buttons to see all pages. **Esc** or
**Enter** closes the report. **F2** opens the file sheet, including a button
for the last report in this CAD session. Closing the workspace ends that
session. The CLI returns the same counts as `geometry`, `text`, `dimensions`
and `skipped`. Its `warnings` array includes both conversions and losses.
`sourceUnitMm` is null for an unspecified unit or a non-import operation.

- An expanded INSERT contributes its editable members. The notice counts
  reference records visited, including nested references. One array record
  can produce many members.
- Approximation notices describe changes to appearance or behavior. For
  example, a static dimension does not update when geometry moves.
- Skips are grouped by reason. A skipped parent reference counts once.
  A skipped entity inside an expanded block counts once per occurrence.
  The reader groups additional reasons after 128 distinct messages.
- A rejected drawing leaves the document intact. For a drawing with no
  usable objects the error includes the reasons for the omissions.

The web report also warns if the expanded document exceeds the 2 MiB
limit on periodic MCP pushes. Save a local .op copy before closing the tab.
A DXF can be smaller than its expanded document. This limit does not prevent
editing or downloading a drawing in the browser.

## Supported exchange

| Source | Imported result and limits |
| --- | --- |
| Units | Model space in mm. The reader converts declared `$INSUNITS` codes 1–16 and warns when it assumes mm for code 0 or a missing declaration. Unknown codes fail. |
| LINE, CIRCLE, ARC | Editable planar geometry. Thickness is projected onto XY. Non-planar records are skipped. |
| LWPOLYLINE, 2D POLYLINE | Straight and signed circular segments stay together as a path. A single open circular segment can become an ARC. Widths reduce to strokes. Fitted and 3D sequences are skipped. |
| INSERT | Internal definitions expand with base point, rotation, scaling, reflection, row and column pitch, and nested placements. Layer 0 inherits the reference layer. Explicit BYBLOCK styles follow the parent for supported properties. No external files are opened. Nonuniform transforms that would turn circles or arcs into ellipses skip the affected object. |
| ATTRIB, ATTDEF | Visible attached values and constant definitions become text. Attribute editing and block identity do not survive expansion. |
| TEXT, MTEXT | Editable Unicode text with explicit line breaks, including long MTEXT split across records. Inline formatting becomes plain text. Fonts, wrapping, attachment, spacing and mirrored text may differ. |
| Linear or aligned DIMENSION | Rebuilt with OP's mm style. Each definition point can follow an unambiguous endpoint, midpoint or center in visible geometry. Other points stay fixed. A text override can hide the actual measurement. |
| Other DIMENSION types | Use the anonymous picture block if available. These are ordinary graphics. Missing or unsupported pictures can leave a skipped dimension or incomplete linework. |
| SOLID, TRACE, flat 3DFACE | Converted to closed paths, including arrowheads in dimension pictures. Shading is approximate. |
| Layers | Basic visibility, locking, colors, line types and weights. True color and simple indexed colors are preferred. Custom patterns and palettes can differ. |

The writer outputs visible model space as AC1021 text DXF in mm. It writes
signed bulges and closure flags, MTEXT for multiline labels, and native
linear and aligned DIMENSION records with anonymous picture blocks.
Other OP dimensions export as linework and text. Reimport attempts to
rebind recognizable points. DXF object IDs, DIMASSOC records, original
style tables, layout sheets, block definitions and fill patterns are not
round-tripped. Keep the .op document for native references and flat parts.

The reader skips unsupported entities such as SPLINE, ELLIPSE, HATCH and
LEADER. It accepts UTF-8 text up to 32 MiB, checks field and expansion
budgets, and rejects cycles and nesting beyond 24 references. An extra
ENDSEC outside a section produces a warning. Broken vertex sequences,
invalid required coordinates, singular block scales and truncated input
can reject a file. There is no binary DXF or DWG reader.

**Before fabrication**, check units, the hole count, dimensions and closed
profiles against the source. A mixed arc path supports whole-object moves,
copies, rotations and reflections. Use drawing DXF or PDF to exchange it.
It cannot be offset, trimmed, rounded or used as a linked flat-part contour.
The flat-part tool accepts circles, rectangles and simple closed straight
polylines. It rejects a selected mixed arc path, including one picked by
the command to collect closed openings.

## Reproduce the checks

Build the CLI, then run the independent fixture generator with Python and
`ezdxf==1.4.2` installed in a local virtual environment. The editor and CLI
do not depend on Python. The script prints a new output directory containing
each source DXF, saved .op file, exported DXF and a JSON summary.

```sh
cargo build --locked -p op-cli
python3 tools/check-cad-dxf.py --stress
cargo test --locked -p op-editor-core --lib cad_2d
```

| Generated drawing | Check |
| --- | --- |
| mechanical | Four block-based holes, a two-line Chinese note and 68 mm spacing |
| architecture | Two nested, rotated room references in meters with 900 mm door arcs |
| furniture | Three mirrored drawers in inches and an aligned dimension |
| machining | One closed path with four rounded corners, a reverse semicircular notch and two holes |
| partial | One usable line and six skipped records with grouped reasons |
| grid-1000, grid-10000 | Optional stress drawings. Verify every center and radius. Timings include process startup and file I/O. |

When checking aligned dimensions in ezdxf 1.4.2, measure the distance
between the extension origins. Its generic measurement helper can return
the horizontal projection when the angle is absent. The fixture also checks
the displayed value. See Autodesk's [aligned dimension group codes](https://help.autodesk.com/cloudhelp/2024/ENU/AutoCAD-DXF/files/GUID-7A123D5D-AC98-4A9A-A8CF-1A7EF5030418.htm).

To exercise the desktop or web editor, import `mechanical/source.dxf`.
Close the report and press **M**. Enter each coordinate pair followed by
Enter. Pick the lower right hole at `86.5,10`, set the base to `84,10` and
the destination to `87,10`. The dimension changes from 68 to 71 mm. Save,
reopen and export the drawing. The hole center should be at (87, 10) mm.
Undo the move in the original editing session to restore 68 mm.

The wider compatibility check uses public samples from
[LibreCAD](https://github.com/LibreCAD/LibreCAD/tree/947d616173b6f0d674a72ba9c51b9f079083fdfa/librecad)
and [ezdxf](https://github.com/mozman/ezdxf/tree/fa28efeb36133aadf3026b1ad9dade1741269eb9/examples_dxf).
The original files stay in their respective repositories. Useful stress
cases include LibreCAD's `res/dxf/dim_sample.dxf` and ezdxf's
`multi_insert_with_attribs.dxf`, `dimension_in_nested_blocks.dxf` and
`mtext_complex_inline_codes.dxf`.
