# This file is part of the Obvia ERP.
#
# Copyright (C) 2026 Albert D'Haen
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published
# by the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.

"""Generate the country-pack data of an annual-account model from the CBSO
taxonomy of the National Bank of Belgium.

Usage:
    python3 -I taxonomy.py <taxonomy.zip> <model> <out.json> [--no-arelle]
    python3 -I taxonomy.py <taxonomy.zip> --lists <out.json>
    e.g. python3 -I taxonomy.py ~/nbb-taxonomie/nbb-cbso-26.0.15.zip m87-f \
        backend/src/tenant/annual_accounts/packs/be/m87-f.json

The rubric codes (20/58, 9904, ...) are not in the facts of a filing but in
the tables of the taxonomy (labels with role .../rub). A cell of a table is
the merge of the aspects of its column (x), its row (y, with those of the
parent rows) and its sheet (z): a metric (met:am1 = a positive amount) and
explicit dimensions (dim:bas = bas:m26, dim:prd = prd:m1 this year or prd:m2
last year).

Not every crossing of a row and a column is a valid cell: the definition
linkbases decide, and Arelle applies them. The tool writes an instance with
every cell, runs it through the `obvia-arelle` container (see README.md) and
keeps the cells Arelle accepts. Only the standard library is used.
"""
import json
import os
import posixpath
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

NS = {
    "table": "http://xbrl.org/2014/table",
    "formula": "http://xbrl.org/2008/formula",
    "xlink": "http://www.w3.org/1999/xlink",
    "gen": "http://xbrl.org/2008/generic",
    "label": "http://xbrl.org/2008/label",
    "link": "http://www.xbrl.org/2003/linkbase",
}
XL = "{%s}" % NS["xlink"]
RUB = "http://www.nbb.be/fr/xbrl/rub"
LABEL = "http://www.xbrl.org/2008/role/label"
LANGS = ("nl", "fr", "en", "de")
TAXONOMY = "26.0.15"
NOTE = f"Derived from the CBSO taxonomy {TAXONOMY}, source: National Bank of Belgium"
# The framework version of the taxonomy: "26.0" for 26.0.15. The package
# also holds the models of earlier versions (fws/19.5, 23.0, 25.0).
FWS = ".".join(TAXONOMY.split(".")[:2])
SCHEMA_BASE = f"http://www.nbb.be/be/fr/cbso/fws/{FWS}/mod"
PREVIOUS = "prd:m2"


def read(z, path):
    return z.read(path).decode("utf-8")


def prefixes(text):
    return dict(re.findall(r'xmlns:([\w-]+)="([^"]+)"', text))


def aspects(node):
    concept = node.find("formula:concept/formula:qname", NS)
    dims = {
        d.get("dimension"): d.find("formula:member/formula:qname", NS).text.strip()
        for d in node.findall("formula:explicitDimension", NS)
    }
    return (concept.text.strip() if concept is not None else None), dims


def labels(z, path):
    """Node id -> {"rub": code, "nl": ..., "fr": ..., "en": ..., "de": ...}."""
    if path not in z.namelist():
        return {}
    root = ET.fromstring(read(z, path))
    loc = {
        l.get(XL + "label"): l.get(XL + "href").split("#")[1]
        for l in root.iter("{%s}loc" % NS["link"])
    }
    res = {l.get(XL + "label"): l for l in root.iter("{%s}label" % NS["label"])}
    out = {}
    for arc in root.iter("{%s}arc" % NS["gen"]):
        node, lab = loc.get(arc.get(XL + "from")), res.get(arc.get(XL + "to"))
        if node is None or lab is None:
            continue
        role = lab.get(XL + "role")
        lang = lab.get("{http://www.w3.org/XML/1998/namespace}lang")
        text = " ".join((lab.text or "").split())
        if role == RUB:
            out.setdefault(node, {})["rub"] = text
        elif role == LABEL and lang in LANGS:
            # The first label per language wins (en sometimes has two).
            out.setdefault(node, {}).setdefault(lang, text)
    return out


def tables(z, rend_path):
    text = read(z, rend_path)
    root = ET.fromstring(text)
    lab = labels(z, rend_path.replace("-rend.xml", "-lab.xml"))
    out = []
    for block in (el for el in root if el.get(XL + "type") == "extended"):
        out.extend(_tables_in_block(block, lab))
    return out, prefixes(text)


def _label(info):
    return {k: info[k] for k in LANGS if k in info}


def _tables_in_block(block, lab):
    res = {el.get(XL + "label"): el for el in block if el.get(XL + "type") == "resource"}
    children = {}
    for el in block:
        if el.get(XL + "type") == "arc":
            children.setdefault(el.get(XL + "from"), []).append(
                (float(el.get("order") or 0), el.get(XL + "to"), el.get("axis"))
            )
    for v in children.values():
        v.sort(key=lambda x: x[0])

    def walk(label, concept=None, dims=None, depth=0):
        el = res[label]
        dims = dict(dims or {})
        if el.tag == "{%s}ruleNode" % NS["table"]:
            c, d = aspects(el)
            concept, dims = c or concept, {**dims, **d}
            info = lab.get(el.get("id"), {})
            yield {
                "id": el.get("id"),
                "depth": depth,
                "abstract": el.get("abstract") == "true",
                "rub": info.get("rub"),
                "label": _label(info),
                "metric": concept,
                "dims": dims,
            }
            depth += 1
        elif el.tag == "{%s}aspectNode" % NS["table"]:
            dim = el.find("table:dimensionAspect", NS)
            yield {"id": el.get("id"), "open": dim.text.strip() if dim is not None else "?"}
        for _, to, _ in children.get(label, []):
            yield from walk(to, concept, dims, depth)

    out = []
    for tlabel, table in res.items():
        if table.tag != "{%s}table" % NS["table"]:
            continue
        axes = {}
        for _, to, axis in children.get(tlabel, []):
            axes.setdefault(axis, []).extend(walk(to))
        out.append(
            {"id": table.get("id"), "label": _label(lab.get(table.get("id"), {})), "axes": axes}
        )
    return out


def cells(table):
    def leaves(axis):
        nodes = [n for n in table["axes"].get(axis, []) if "open" in n or not n["abstract"]]
        return nodes or [{"dims": {}}]

    xs, ys, zs = leaves("x"), leaves("y"), leaves("z")
    for z in zs:
        for y in ys:
            for x in xs:
                if "open" in x or "open" in y or "open" in z:
                    continue
                code = y.get("rub") or x.get("rub") or z.get("rub")
                if not code:
                    continue
                dims = {**z.get("dims", {}), **x.get("dims", {}), **y.get("dims", {})}
                yield {
                    "code": code,
                    "row": y.get("id"),
                    "column": x.get("id"),
                    "metric": y.get("metric") or x.get("metric") or z.get("metric"),
                    "dims": dict(sorted(dims.items())),
                    "period": "previous" if dims.get("dim:prd") == PREVIOUS else "current",
                }


def extract(zip_path, model):
    z = zipfile.ZipFile(zip_path)
    wanted = f"/www.nbb.be/be/fr/cbso/fws/{FWS}/mod/{model.split('-')[0]}/{model}.xsd"
    matches = [n for n in z.namelist() if n.endswith(wanted)]
    if len(matches) != 1:
        sys.exit(f"{model}: expected one {wanted} in the package, found {len(matches)}")
    base = matches[0]
    sections = [
        posixpath.normpath(posixpath.join(posixpath.dirname(base), s))
        for s in re.findall(r'schemaLocation="(\.\./\.\./sect/s\.[^"]+\.xsd)"', read(z, base))
    ]
    out_tables, out_cells, ns = [], [], {}
    for section in sections:
        rend = section.replace(".xsd", "-rend.xml")
        if rend not in z.namelist():
            continue
        tabs, p = tables(z, rend)
        ns.update(p)
        name = posixpath.basename(section)[:-4]
        for t in tabs:
            found = [dict(c, section=name, table=t["id"]) for c in cells(t)]
            is_open = any("open" in n for nodes in t["axes"].values() for n in nodes)
            if not found:
                continue
            # Social-balance rows carry one code per column: "1001-1002-1003-1003P".
            columns = [n["id"] for n in t["axes"].get("x", []) if "open" not in n and not n["abstract"]]
            for c in found:
                parts = c["code"].split("-")
                if len(parts) > 1 and len(parts) == len(columns) and c["column"] in columns:
                    c["row_code"], c["code"] = c["code"], parts[columns.index(c["column"])]
            out_cells.extend(found)

            def axis(a):
                return [
                    {k: n[k] for k in ("id", "depth", "abstract", "rub", "label") if n.get(k) is not None}
                    for n in t["axes"].get(a, [])
                    if "open" not in n
                ]

            out_tables.append(
                {
                    "section": name,
                    "id": t["id"],
                    "label": t["label"],
                    "open": is_open,
                    "rows": axis("y"),
                    "columns": [c for c in axis("x") if not c.get("abstract")],
                }
            )
    return out_tables, out_cells, ns


def instance(model, cells_, ns):
    used = {p.split(":")[0] for c in cells_ for p in [c["metric"], *c["dims"], *c["dims"].values()]}
    decl = "".join(f' xmlns:{p}="{ns[p]}"' for p in sorted(used) if p in ns)
    lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<xbrli:xbrl xmlns:xbrli="http://www.xbrl.org/2003/instance"'
        ' xmlns:link="http://www.xbrl.org/2003/linkbase" xmlns:xlink="http://www.w3.org/1999/xlink"'
        ' xmlns:xbrldi="http://xbrl.org/2006/xbrldi" xmlns:iso4217="http://www.xbrl.org/2003/iso4217"'
        f"{decl}>",
        f'<link:schemaRef xlink:type="simple" xlink:href="{SCHEMA_BASE}/{model.split("-")[0]}/{model}.xsd"/>',
    ]
    for i, c in enumerate(cells_):
        members = "".join(
            f'<xbrldi:explicitMember dimension="{k}">{v}</xbrldi:explicitMember>'
            for k, v in c["dims"].items()
        )
        lines.append(
            f'<xbrli:context id="K{i}"><xbrli:entity><xbrli:identifier scheme="https://economie.fgov.be">'
            f"0123456749</xbrli:identifier></xbrli:entity><xbrli:period><xbrli:instant>2025-12-31"
            f"</xbrli:instant></xbrli:period><xbrli:scenario>{members}</xbrli:scenario></xbrli:context>"
        )
        metric = c["metric"]
        if metric.startswith("met:am"):
            unit, value = "EUR", "-1" if metric == "met:am3" else "1"
            lines.append(f'<{metric} contextRef="K{i}" unitRef="{unit}" decimals="INF">{value}</{metric}>')
        elif metric.startswith(("met:int", "met:dec", "met:pct")):
            unit = "shares" if metric in ("met:int1", "met:int2") else "pure"
            lines.append(f'<{metric} contextRef="K{i}" unitRef="{unit}" decimals="INF">1</{metric}>')
        elif metric.startswith("met:dte"):
            lines.append(f'<{metric} contextRef="K{i}">2025-12-31</{metric}>')
        elif metric.startswith("met:bln"):
            lines.append(f'<{metric} contextRef="K{i}">true</{metric}>')
        elif metric.startswith("met:bsb"):
            lines.append(f'<{metric} contextRef="K{i}">eA==</{metric}>')
        else:
            lines.append(f'<{metric} contextRef="K{i}">x</{metric}>')
    lines += [
        '<xbrli:unit id="EUR"><xbrli:measure>iso4217:EUR</xbrli:measure></xbrli:unit>',
        '<xbrli:unit id="pure"><xbrli:measure>xbrli:pure</xbrli:measure></xbrli:unit>',
        '<xbrli:unit id="shares"><xbrli:measure>xbrli:shares</xbrli:measure></xbrli:unit>',
        "</xbrli:xbrl>",
    ]
    return "\n".join(lines) + "\n"


def arelle(zip_path, text):
    """Run the instance through the obvia-arelle container; return the log."""
    with tempfile.TemporaryDirectory() as work, tempfile.TemporaryDirectory() as cache:
        with open(os.path.join(work, "all.xbrl"), "w", encoding="utf-8") as f:
            f.write(text)
        zip_dir, zip_name = os.path.split(os.path.abspath(zip_path))
        subprocess.run(
            [
                "docker", "run", "--rm",
                "-v", f"{cache}:/root/.config/arelle/cache",
                "-v", f"{zip_dir}:/tax:ro",
                "-v", f"{work}:/data",
                "obvia-arelle",
                "--internetConnectivity", "offline",
                "--packages", f"/tax/{zip_name}",
                "--file", "/data/all.xbrl",
                "--validate",
                "--logFile", "/data/all.log",
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        with open(os.path.join(work, "all.log"), encoding="utf-8") as f:
            return f.read()


def main(zip_path, model, out_path, *flags):
    out_tables, all_cells, ns = extract(zip_path, model)
    checked = "no"
    if "--no-arelle" not in flags:
        log = arelle(zip_path, instance(model, all_cells, ns))
        invalid = {int(i) for i in re.findall(r"context K(\d+) dimensionally not valid", log)}
        other = re.findall(
            r"^\[(?!info|message|\])(?!xbrldie:PrimaryItemDimensionallyInvalidError)[^\]]*\].*", log, re.M
        )
        if other:
            sys.exit("unexpected Arelle errors, look first:\n" + "\n".join(other[:5]))
        all_cells = [c for i, c in enumerate(all_cells) if i not in invalid]
        checked = "Arelle (dimensional validation)"
    keep = {(c["section"], c["table"]) for c in all_cells}
    out_tables = [t for t in out_tables if (t["section"], t["id"]) in keep]
    used = {p.split(":")[0] for c in all_cells for p in [c["metric"], *c["dims"], *c["dims"].values()]}
    data = {
        "note": NOTE,
        "model": model,
        "taxonomy": posixpath.basename(zip_path),
        "schema_ref": f"{SCHEMA_BASE}/{model.split('-')[0]}/{model}.xsd",
        "checked": checked,
        "namespaces": {p: ns[p] for p in sorted(used) if p in ns},
        "tables": out_tables,
        "cells": [{k: c[k] for k in ("code", "section", "table", "row", "column", "metric", "period", "dims")} for c in all_cells],
    }
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False, indent=1)
        f.write("\n")
    print(f"{model}: {len(out_tables)} tables, {len(all_cells)} cells -> {out_path}")


# The enumerations Obvia needs for the identification part: legal forms,
# courts (register of legal persons), functions of directors, countries and
# Belgian postcodes. (domain, list role) -> output key.
LISTS = {
    "legal_forms": ("lgf", "list2"),
    "courts": ("cct", "list1"),
    "functions": ("fct", "list1"),
    "countries": ("cty", "list1"),
    "postcodes": ("pcd", "list1"),
}


def domain_labels(z, root_dir, dom):
    path = f"{root_dir}/dict/dom/{dom}-label.xml"
    root = ET.fromstring(read(z, path))
    loc = {
        l.get(XL + "label"): l.get(XL + "href").split("#")[1].split("_", 1)[1]
        for l in root.iter("{%s}loc" % NS["link"])
    }
    labs = {}
    for l in root.iter("{%s}label" % NS["link"]):
        if l.get(XL + "role") != "http://www.xbrl.org/2003/role/label":
            continue
        lang = l.get("{http://www.w3.org/XML/1998/namespace}lang")
        if lang in LANGS:
            labs.setdefault(l.get(XL + "label"), {})[lang] = " ".join((l.text or "").split())
    out = {}
    for arc in root.iter("{%s}labelArc" % NS["link"]):
        member = loc.get(arc.get(XL + "from"))
        for lang, text in labs.get(arc.get(XL + "to"), {}).items():
            out.setdefault(member, {}).setdefault(lang, text)
    return out


def lists(zip_path, out_path):
    z = zipfile.ZipFile(zip_path)
    base = next(n for n in z.namelist() if n.endswith(f"/fws/{FWS}/enum/lgf-enum.xsd"))
    root_dir = base.split("/fws/")[0]
    out = {"note": NOTE}
    for key, (dom, lst) in LISTS.items():
        text = read(z, f"{root_dir}/fws/{FWS}/enum/{dom}-enum-definition.xml")
        root = ET.fromstring(text)
        role = f"http://www.nbb.be/be/fr/cbso/dict/dom/{dom}/{lst}"
        link = next(l for l in root if l.get(XL + "role") == role)
        members = [
            l.get(XL + "href").split("#")[1].split("_", 1)[1]
            for l in link.iter("{%s}loc" % NS["link"])
        ]
        members = [m for m in members if re.fullmatch(r"m\w+", m)]
        if key == "postcodes":
            out[key] = [m[1:] for m in members]
            continue
        labels_ = domain_labels(z, root_dir, dom)
        out[key] = [{"code": m, "label": labels_.get(m, {})} for m in members]
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
        f.write("\n")
    print(", ".join(f"{k}: {len(out[k])}" for k in LISTS), "->", out_path)


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[2] == "--lists":
        lists(sys.argv[1], sys.argv[3])
    else:
        main(*sys.argv[1:])
