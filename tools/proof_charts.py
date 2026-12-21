"""Rebuild graph data from public run 50811843739 (0f82fed), Python 3.12 + networkx 3.7.

gh run download 50811843739 -n proof-graph -D target/graph
gh api --allow-escape-sequences repos/valmatik/valmatik/actions/jobs/156811694917/logs > target/kani-proof.log
python tools/proof_charts.py
cd web && node proof-images.mjs
"""

from pathlib import Path
from html import escape
import collections
import json
import math
import random
import re

import networkx as nx
from math import sin, cos, pi

base = Path(__file__).resolve().parents[1]


def render(name, caption, footer, points, edges, labels, hot, colors, seed=9):
    rng = random.Random(seed)
    svg = [
        f"""<svg xmlns="http://www.w3.org/2000/svg" width="1080" height="1180" viewBox="0 0 1080 1180" role="img" aria-labelledby="t d">
<title id="t">{name} · {caption}</title><desc id="d">{footer}</desc>
<style>text{{font:18px Consolas,monospace;fill:#dfdcec}} .title{{font:600 38px 'Segoe UI',Arial,sans-serif;letter-spacing:-1px;fill:white}}.dim{{fill:#a4a0ba;font-size:17px}} .label{{font-size:15px;paint-order:stroke;stroke:#090912;stroke-width:5;stroke-linejoin:round}} path{{fill:none;stroke-linecap:round}}</style>
<defs><radialGradient id="fog"><stop stop-color="{colors[0]}" stop-opacity=".17"/><stop offset="1" stop-color="{colors[0]}" stop-opacity="0"/></radialGradient><filter id="glow" x="-100%" y="-100%" width="300%" height="300%"><feGaussianBlur stdDeviation="6"/></filter></defs>
<rect width="1080" height="1180" rx="28" fill="#080911"/><ellipse cx="540" cy="590" rx="515" ry="530" fill="url(#fog)"/>
<text x="38" y="55" style="letter-spacing:3px;fill:{colors[2]}">VALMATIK  /  {name.upper()}</text><text x="1042" y="55" text-anchor="end" class="dim">RUST   →   {name.upper()}</text>
<text x="38" y="106" class="title">{caption}</text>"""
    ]
    deg = collections.Counter(u for e in edges for u in e)
    buckets = collections.defaultdict(list)
    for u, v in edges:
        x, y = points[u]
        a, b = points[v]
        wobble = rng.uniform(-33, 33)
        key = (
            3
            if u in hot or v in hot
            else (2 if min(deg[u], deg[v]) > 8 else 1 if max(deg[u], deg[v]) > 8 else 0)
        )
        c = 0.60 if abs(y - b) < 135 else 0.24
        buckets[key].append(
            f"M{x:.1f} {y:.1f}C{x+(540-x)*c+wobble:.1f} {y*.90+b*.10+wobble:.1f} {a+(540-a)*c-wobble:.1f} {y*.10+b*.90-wobble:.1f} {a:.1f} {b:.1f}"
        )
    for key, paths in sorted(buckets.items()):
        color = colors[min(2, key)] if name == "Kani" or key != 2 else "#ac48f6"
        opacity = (
            [0.4, 0.38, 0.43, 0.87] if name == "Kani" else [0.14, 0.11, 0.016, 0.70]
        )[key]
        width = [0.8, 1, 1.15, 1.65][key]
        # Group paths in small batches, so crossing bundles remain luminous.
        for start in range(0, len(paths), 9):
            svg.append(
                f'<path stroke="{color}" stroke-opacity="{opacity}" stroke-width="{width}" d="{"".join(paths[start:start+9])}"/>'
            )
    for u, (x, y) in sorted(points.items(), key=lambda row: deg[row[0]]):
        radius = 5 if u in hot else min(3, 0.68 + math.sqrt(deg[u]) * 0.20)
        color = "#fff1fc" if u in hot else colors[2] if deg[u] > 8 else colors[1]
        if u in hot or deg[u] > 70:
            svg.append(
                f'<circle cx="{x:.1f}" cy="{y:.1f}" r="12" fill="{colors[2]}" filter="url(#glow)"/>'
            )
        svg.append(
            f'<circle cx="{x:.1f}" cy="{y:.1f}" r="{radius:.1f}" fill="{color}"><title>{escape(str(u))}</title></circle>'
        )
    for side, rows in enumerate(labels):
        rows.sort(key=lambda pair: points[pair[0]][1])
        for j, (node, title) in enumerate(rows):
            x, y = points[node]
            a = 1040 if side else 40
            b = 180 + j * 850 / max(1, len(rows) - 1)
            svg.append(
                f'<path d="M{a} {b} L{a+(-98 if side else 98)} {b} L{x:.1f} {y:.1f}" stroke="{colors[1]}" stroke-opacity=".46"/><text class="label" x="{a}" y="{b-7:.1f}" text-anchor="{"end" if side else "start"}">{escape(title)}</text>'
            )
    svg.append(
        f'<path d="M38 1096H1042" stroke="#333245"/><text class="dim" x="38" y="1142">{footer}</text></svg>'
    )
    out = base / "target" / f"{name.lower()}-verification.svg"
    out.write_text("\n".join(svg), encoding="utf8")
    ids = {node: i for i, node in enumerate(points)}
    data = dict(
        nodes=[[node, round(x, 1), round(y, 1)] for node, (x, y) in points.items()],
        links=[[ids[u], ids[v]] for u, v in edges],
        roots=sorted(ids[u] for u in hot),
    )
    (base / "assets/charts" / f"{name.lower()}-graph.json").write_text(
        json.dumps(data, separators=(",", ":")) + "\n", encoding="utf8"
    )
    print(name, len(points), len(edges), out.stat().st_size)


def kani():
    log = (base / "target/kani-proof.log").read_text(encoding="utf-8-sig")
    groups = collections.defaultdict(list)
    for line in log.splitlines():
        if "Checking harness " in line:
            root = line.split("Checking harness ")[1].split("...")[0]
        m = re.search(r"Check (\d+): (.*)", line)
        if m:
            check = (int(m[1]), m[2])
        if " - Status: " in line:
            groups[root].append((*check, line.split("Status: ")[1]))
    assert collections.Counter(
        status for rows in groups.values() for _, _, status in rows
    ) == {"SUCCESS": 549, "UNREACHABLE": 5}
    rng = random.Random(9)
    pos = {}
    edges = []
    labels = [[], []]
    hot = set()
    kinds = collections.defaultdict(list)
    for root, values in groups.items():
        for ix, prop, status in values:
            kind = prop.rsplit(".", 2)[-2]
            node = f"{root} / {ix} / {prop} / {status}"
            kinds[kind].append(node)
            edges.extend([(root, node), (node, kind)])
    for i, (root, values) in enumerate(
        sorted(groups.items(), key=lambda row: -len(row[1]))
    ):
        side = [1, -1, 1, -1, 1][i]
        y = [505, 785, 237, 975, 158][i]
        x = [720, 365, 620, 446, 325][i]
        pos[root] = (x, y)
        hot.add(root)
        labels[side > 0].append((root, root.split("::")[-1]))
        for j, (ix, prop, status) in enumerate(values):
            u = f"{root} / {ix} / {prop} / {status}"
            angle = 2 * pi * j / len(values) + 0.3
            radius = (0.33 + 0.67 * rng.random() ** 0.5) * [252, 173, 92, 51, 32][i]
            pos[u] = (x + radius * cos(angle), y + radius * sin(angle))
    for i, (k, rows) in enumerate(sorted(kinds.items(), key=lambda row: -len(row[1]))):
        a = (i + 0.5) / len(kinds)
        pos[k] = (480 + 67 * sin(a * 12), 180 + 850 * a)
        if i < 10:
            labels[i % 2].append((k, k))
    render(
        "Kani",
        "Five bounded Rust checks",
        "554 properties   /   549 passed   /   5 unreachable (0 in crates)   /   0 failed",
        pos,
        edges,
        labels,
        hot,
        ["#7256fd", "#9e85ff", "#73f8db"],
    )


kani()


def lean():
    edges = json.loads((base / "target/graph/graph.json").read_bytes())
    g = nx.DiGraph(edges)
    roots = [
        "kernels.round_scaled_error",
        "kernels.rounding_error",
        "kernels.add_units_exact",
    ]
    assert len(g) > 0 and len(edges) > 0
    assert all(r in g for r in roots)
    rng = random.Random(52)
    pos = {}
    labels = [[], []]
    hot = set(roots)
    # Group declarations by connected community, then arrange each community
    # around its high-degree nodes to keep library fan-out readable.
    groups = sorted(
        nx.community.louvain_communities(g.to_undirected(), seed=12, resolution=2.2),
        key=len,
        reverse=True,
    )
    groups = groups[::2] + groups[1::2][::-1]
    budget = sum(len(group) ** 0.62 for group in groups)
    y = 166
    for i, group in enumerate(groups):
        height = 865 * len(group) ** 0.62 / budget
        mid = y + height / 2
        y += height
        members = sorted(group, key=lambda n: (-g.degree(n), n))
        cx = 540 + 76 * sin(mid / 97)
        for idx, n in enumerate(members):
            side = 1 if rng.random() > 0.5 else -1
            deg = g.degree(n)
            radius = 50 + 320 / (1 + math.pow(deg / 25, 0.98))
            x = cx + side * radius * rng.uniform(0.51, 1.13)
            v = (
                mid
                + sin((x - cx) / 74 + i) * min(height * 0.40, 75)
                + rng.gauss(0, min(46, height * 0.22 + 4))
            )
            pos[n] = (x, abs(v - 150) + 150 if v < 150 else 1060 - abs(1060 - v))
        if len(labels[i % 2]) < 12 and len(group) > 20:
            node = next(
                (
                    n
                    for n in members
                    if not n.startswith(("_", "inst"))
                    and len(n) < 28
                    and not "proof" in n
                ),
                members[0],
            )
            labels[i % 2].append(
                (node, node.split(".")[-1] if len(node) > 28 else node)
            )
    pos[roots[0]] = (380, 205)
    pos[roots[1]] = (660, 205)
    pos[roots[2]] = (540, 962)
    labels[0].append((roots[0], "round_scaled_error"))
    labels[1].append((roots[1], "rounding_error"))
    labels[1].append((roots[2], "add_units_exact"))
    render(
        "Lean",
        "Three theorems, shared dependencies",
        f"{len(g):,} declarations   /   {len(edges):,} references   /   10 levels from three Rust proofs",
        pos,
        edges,
        labels,
        hot,
        ["#9052c5", "#ba60f4", "#ffb0fc"],
    )


lean()
