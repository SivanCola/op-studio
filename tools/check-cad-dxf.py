#!/usr/bin/env python3
"""Build original drawings and verify DXF -> .op -> DXF with ezdxf 1.4.2.

Run after cargo build -p op-cli. No network, third-party drawings or production
Python dependency. Each invocation writes to a new directory under --out.
"""

import argparse
import collections
import json
import math
from pathlib import Path
import subprocess
import tempfile
import time

import ezdxf
from ezdxf import units


def sheet(unit=units.MM):
    doc = ezdxf.new("R2010", units=unit)
    for name in ("CUT", "NOTE", "FIXTURE"):
        doc.layers.add(name)
    return doc


def mechanical():
    doc = sheet()
    m = doc.modelspace()
    m.add_lwpolyline([(0, 0), (100, 0), (100, 60), (0, 60)], close=True)
    block = doc.blocks.new("Bore", base_point=(3, 5))
    block.add_circle((3, 5), 2.5)
    for x in (16, 84):
        for y in (10, 50):
            m.add_blockref("Bore", (x, y), dxfattribs={"layer": "CUT"})
    m.add_mtext(r"安装板\P4 × Ø5", dxfattribs={"layer": "NOTE", "char_height": 3}).set_location((5, 35))
    m.add_linear_dim(base=(16, -9), p1=(16, 10), p2=(84, 10)).render()
    return doc


def architecture():
    doc = sheet(units.M)
    room = doc.blocks.new("Room")
    room.add_lwpolyline([(0, 0), (3, 0), (3, 4), (0, 4)], close=True)
    door = doc.blocks.new("Door")
    door.add_arc((0, 0), 0.9, 0, 90)
    door.add_line((0, 0), (0, 0.9))
    room.add_blockref("Door", (1, 0))
    m = doc.modelspace()
    m.add_blockref("Room", (6, 2), dxfattribs={
        "layer": "FIXTURE", "rotation": 90, "column_count": 2, "column_spacing": 3.2,
    })
    m.add_mtext(r"{\C1;Room A}\PLevel 1", dxfattribs={"char_height": 0.2}).set_location((4, 3))
    return doc


def furniture():
    doc = sheet(units.IN)
    m = doc.modelspace()
    drawer = doc.blocks.new("Drawer")
    drawer.add_lwpolyline([(0, 0), (20, 0), (20, 5), (0, 5)], close=True)
    drawer.add_circle((3, 2.5), 0.125)
    m.add_blockref("Drawer", (22, 1), dxfattribs={
        "layer": "FIXTURE", "xscale": -1, "row_count": 3, "row_spacing": 6,
    })
    # ezdxf 1.4.2 builds a rotated linear dimension for add_aligned_dim.
    # Keep its picture and explicitly exercise the aligned DXF subtype.
    dim = m.add_aligned_dim(p1=(2, 1), p2=(22, 6), distance=2)
    dim.render()
    dim.dimension.dxf.dimtype = 33
    dim.dimension.dxf.discard("angle")
    return doc


OUTLINE = [(5, 0, 0), (95, 0, math.sqrt(2) - 1), (100, 5, 0), (100, 55, math.sqrt(2) - 1),
           (95, 60, 0), (55, 60, -1), (45, 60, 0), (5, 60, math.sqrt(2) - 1),
           (0, 55, 0), (0, 5, math.sqrt(2) - 1)]


def machining():
    doc = sheet()
    m = doc.modelspace()
    m.add_lwpolyline(OUTLINE, format="xyb", close=True, dxfattribs={"layer": "CUT"})
    for x in (10, 90):
        m.add_circle((x, 30), 3, dxfattribs={"layer": "CUT"})
    return doc


def partial():
    doc = sheet()
    m = doc.modelspace()
    m.add_line((0, 0), (100, 0))
    m.add_ellipse((0, 0), (5, 0), 0.5)
    m.add_spline([(0, 0), (10, 10), (20, 0)])
    m.add_line((1, 2, 3), (2, 3, 4))
    m.add_point((1, 3))
    m.add_point((2, 4))
    p = doc.blocks.new("Ring")
    p.add_circle((0, 0), 2)
    m.add_blockref("Ring", (1, 5), dxfattribs={"xscale": 2})
    return doc


def grid(size):
    doc = sheet()
    m = doc.modelspace()
    for i in range(size):
        m.add_circle(((i % 100) * 10, (i // 100) * 10), 2)
    return doc


def close(actual, expected):
    a, b = tuple(actual), tuple(expected)
    assert len(a) == len(b) and all(math.isclose(x, y, abs_tol=0.00001) for x, y in zip(a, b)), (a, b)


def verify(case, path, report):
    doc = ezdxf.readfile(path)
    assert doc.units == units.MM
    audit = doc.audit()
    assert not audit.errors and not audit.fixes, [e.message for e in audit.errors + audit.fixes]
    m = doc.modelspace()
    kinds = dict(collections.Counter(e.dxftype() for e in m))
    circles = sorted((e.dxf.center.x, e.dxf.center.y, e.dxf.radius) for e in m.query("CIRCLE"))
    dims = list(m.query("DIMENSION"))
    assert all(list(e.virtual_entities()) for e in dims)
    texts = [e.plain_text() for e in m.query("MTEXT")]
    assert all(e.closed for e in m.query("LWPOLYLINE"))
    assert report["skipped"] == (6 if case == "partial" else 0)
    if case == "mechanical":
        assert kinds == dict(CIRCLE=4, LWPOLYLINE=1, DIMENSION=1, MTEXT=1)
        for actual, expected in zip(circles, [(x, y, 2.5) for x in (16, 84) for y in (10, 50)]):
            close(actual, expected)
        assert all(e.dxf.layer == "CUT" for e in m.query("CIRCLE"))
        assert texts == ["安装板\n4 × Ø5"], texts
        close([dims[0].get_measurement()], [68])
    elif case == "architecture":
        assert kinds == dict(LWPOLYLINE=2, LINE=2, ARC=2, MTEXT=1)
        for a, y in zip(sorted(m.query("ARC"), key=lambda e: e.dxf.center.y), (3000, 6200)):
            close((a.dxf.center.x, a.dxf.center.y, a.dxf.radius, a.dxf.start_angle, a.dxf.end_angle), (6000, y, 900, 90, 180))
        assert texts == ["Room A\nLevel 1"], texts
    elif case == "furniture":
        assert kinds == dict(CIRCLE=3, LWPOLYLINE=3, DIMENSION=1)
        for c, y in zip(circles, (3.5, 9.5, 15.5)):
            close(c, (19 * 25.4, y * 25.4, 0.125 * 25.4))
        # get_measurement() in ezdxf 1.4.2 projects onto the default X axis
        # when group 50 is absent. An aligned measurement uses both points.
        dim = dims[0]
        assert dim.dimtype == 1
        expected = math.hypot(20, 5) * 25.4
        close([dim.dxf.defpoint2.distance(dim.dxf.defpoint3)], [expected])
        labels = [e.dxf.text for e in dim.virtual_entities() if e.dxftype() == "TEXT"]
        assert len(labels) == 1 and abs(float(labels[0]) - expected) < 0.00051
    elif case == "machining":
        assert kinds == dict(CIRCLE=2, LWPOLYLINE=1)
        vertices = m.query("LWPOLYLINE").first.get_points("xyb")
        assert len(vertices) == len(OUTLINE)
        for a, b in zip(vertices, OUTLINE):
            close(a, b)
    elif case == "partial":
        assert kinds == dict(LINE=1)
        for term in ("ELLIPSE", "SPLINE", "non-planar", "2 × Skipped POINT", "nonuniform"):
            assert any(term in w for w in report["warnings"]), term
    else:
        size = int(case.split("-")[1])
        assert kinds == dict(CIRCLE=size)
        assert circles == sorted(((i % 100) * 10, (i // 100) * 10, 2) for i in range(size))
    return kinds


def check(case, doc, dest, op):
    folder = dest / case
    folder.mkdir()
    src, native, out = [folder / p for p in ("source.dxf", "drawing.op", "roundtrip.dxf")]
    doc.saveas(src)
    row = {}
    for action, old, new in (("import", src, native), ("dxf", native, out)):
        start = time.perf_counter()
        result = subprocess.run([op, "cad", action, old, "--out", new], check=True, capture_output=True)
        row[action + "_ms"] = round((time.perf_counter() - start) * 1000, 1)
        row[action] = json.loads(result.stdout)
    row["checked"] = verify(case, out, row["import"])
    print(case, row["checked"], row["import_ms"], row["dxf_ms"], flush=True)
    return row


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("--out", type=Path, default=Path("target"))
    args.add_argument("--op", type=Path, default=Path("target/debug/op"))
    args.add_argument("--stress", action="store_true", help="also check grids of 1000 and 10000 circles")
    opts = args.parse_args()
    opts.out.mkdir(exist_ok=True, parents=True)
    dest = Path(tempfile.mkdtemp(prefix="cad-", dir=opts.out))
    print(dest, flush=True)
    results = {}
    for build in (mechanical, architecture, furniture, machining, partial):
        results[build.__name__] = check(build.__name__, build(), dest, opts.op)
    if opts.stress:
        for size in (1000, 10000):
            name = f"grid-{size}"
            results[name] = check(name, grid(size), dest, opts.op)
    (dest / "results.json").write_text(json.dumps(results, ensure_ascii=False, indent=2) + "\n")


if __name__ == "__main__":
    main()
