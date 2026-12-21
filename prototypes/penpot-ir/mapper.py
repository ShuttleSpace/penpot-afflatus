#!/usr/bin/env python3
"""P0-05 IR → Penpot mapper for the mobile sample.

Maps pages/screens/nodes/tokens/components/interactions into real editable Penpot
shapes with engine markers, supports create and update modes, never overwrites
non-engine-managed user nodes, and provides readback + render-comparison checklist.
"""
from __future__ import annotations

import copy
import json
import pathlib
import re
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
EVIDENCE = HERE / "evidence"
sys.path.insert(0, str(HERE))
import jsonschema  # noqa: E402

SCHEMA = json.loads((HERE / "ir-schema.json").read_text())
SET_NAME = "DIW Sample tokens"
COMP_PATH = "DIW"
HEX_RE = re.compile(r"^#[0-9a-fA-F]{6}$")

LOSSES = [
    {"capability": "token-to-shape binding", "detail": "P0-03 found applyToShapes('fill') readback unverified; mapper resolves token values and writes concrete fill colors, so edits to token values do not propagate automatically."},
    {"capability": "font weight", "detail": "P0-03 found fontWeight='600' readback 400; mapper uses default weight and sets fontFamily/Inter + fontSize only."},
    {"capability": "rich text", "detail": "text nodes map to single-style editable text; multi-span rich text is not modelled in IR 0.1."},
    {"capability": "component variants", "detail": "IR 0.1 components have a single definition + instance label override; variant sets are not modelled."},
    {"capability": "prototype triggers", "detail": "mapper wires click/navigate-to interactions present in the sample; other trigger types exist in Penpot but are not emitted by this sample."},
    {"capability": "cross-page interactions", "detail": "Penpot 2.18.7 plugin addInteraction with a destination board on another page serialized destination id as empty in readback; sample interactions target boards on the same page. Cross-page navigation remains an open platform limitation."},
]


def validate_ir(ir: dict) -> list[str]:
    """JSON Schema validation + referential/unique-id checks. Returns error list."""
    errors: list[str] = []
    validator = jsonschema.Draft202012Validator(SCHEMA)
    for e in sorted(validator.iter_errors(ir), key=lambda e: list(e.absolute_path)):
        errors.append(f"schema: {'/'.join(str(p) for p in e.absolute_path)}: {e.message}")
    if errors:
        return errors
    ids: set[str] = set()
    token_names = {t["name"]: t for t in ir["tokens"]}
    color_tokens = {t["name"] for t in ir["tokens"] if t["type"] == "color"}
    comp_ids = {c["id"] for c in ir["components"]}
    screen_ids = {s["id"] for p in ir["pages"] for s in p["screens"]}

    def add_id(oid: str, what: str):
        if oid in ids:
            errors.append(f"duplicate id {oid!r} ({what})")
        ids.add(oid)

    for t in ir["tokens"]:
        add_id(t["name"], "token")
    for c in ir["components"]:
        add_id(c["id"], f"component {c['name']}")
        for n in c["nodes"]:
            add_id(n["id"], f"component node {n['name']}")
            if n.get("fill") and not HEX_RE.match(n["fill"]) and n["fill"] not in color_tokens:
                errors.append(f"unknown fill token {n['fill']!r} on {n['id']}")
    for p in ir["pages"]:
        add_id(p["id"], f"page {p['name']}")
        for s in p["screens"]:
            add_id(s["id"], f"screen {s['name']}")
            node_ids = {}
            for n in s["nodes"]:
                add_id(n["id"], f"node {n['name']}")
                node_ids[n["id"]] = n
                if n.get("fill") and not HEX_RE.match(n["fill"]) and n["fill"] not in color_tokens:
                    errors.append(f"unknown fill token {n['fill']!r} on {n['id']}")
                if n["type"] == "instance":
                    if n["component"] not in comp_ids:
                        errors.append(f"missing component {n['component']!r} on {n['id']}")
                    if "width" in n or "height" in n:
                        errors.append(f"instance {n['id']} must not set width/height (component-sized)")
            for inter in s["interactions"]:
                if inter["node"] not in node_ids:
                    errors.append(f"interaction node {inter['node']!r} not in screen {s['id']}")
                if inter["target"] not in screen_ids:
                    errors.append(f"interaction target {inter['target']!r} does not exist")
    if len(ir["pages"]) < 3:
        errors.append("IR must have at least 3 pages")
    return errors


def load_and_validate(path: str | pathlib.Path) -> dict:
    ir = json.loads(pathlib.Path(path).read_text())
    errs = validate_ir(ir)
    if errs:
        raise ValueError("; ".join(errs))
    return ir


# ---------------------------------------------------------------- JS snippets
HELPERS = """
const page = penpot.currentPage;
const lib = penpot.library.local;
const pdGet = (s, k) => { try { return s.getPluginData(k) || ""; } catch (e) { return ""; } };
const managed = (s) => pdGet(s, "engine_managed") === "true";
const walk = (s, cb) => { cb(s); if (s.children) s.children.forEach(c => walk(c, cb)); };
const findOnPage = (engineId) => {
  let hit = null;
  (page.root.children || []).forEach(c => walk(c, s => { if (!hit && pdGet(s, "engine_id") === engineId) hit = s; }));
  return hit;
};
const findGlobal = (engineId) => {
  let hit = null;
  (penpot.currentFile.pages || []).forEach(p => {
    (p.root && p.root.children || []).forEach(c => walk(c, s => { if (!hit && pdGet(s, "engine_id") === engineId) hit = s; }));
  });
  return hit;
};
const resolveFill = (spec, colors) => {
  if (!spec) return null;
  if (spec.charAt(0) === "#") return spec;
  return colors[spec] || null;
};
"""

APPLY_SCREEN_JS = HELPERS + """
const spec = SPEC_JSON;
const colors = COLOR_MAP;
const conflicts = [];
let board = findOnPage(spec.id);
if (board && !managed(board)) {
  conflicts.push({code: "user_node_conflict", id: spec.id, detail: "existing non engine_managed shape has this engine_id; refusing to overwrite"});
  return { conflicts, boardId: board.id, nodeIds: [] };
}
const created = [];
if (!board) {
  board = penpot.createBoard();
  board.setPluginData("engine_managed", "true");
  board.setPluginData("engine_id", spec.id);
  board.setPluginData("engine_kind", "screen");
  board.setPluginData("engine_ir", spec.ir_id);
  created.push("screen");
}
board.name = spec.name;
board.resize(spec.width, spec.height);
board.x = spec.x; board.y = spec.y;
const boardFill = resolveFill(spec.fill, colors);
if (boardFill) board.fills = [{ fillColor: boardFill, fillOpacity: 1 }];

for (const node of spec.nodes) {
  let sh = findOnPage(node.id);
  if (sh && !managed(sh)) {
    conflicts.push({code: "user_node_conflict", id: node.id, detail: "existing non engine_managed shape has this engine_id; refusing to overwrite"});
    continue;
  }
  if (!sh) {
    if (node.type === "rect") sh = penpot.createRectangle();
    else if (node.type === "text") sh = penpot.createText(node.text || "");
    else if (node.type === "instance") {
      const comp = lib.components.find(c => c.path === node.component_path && c.name === node.component_name);
      if (!comp) { conflicts.push({code: "component_missing", id: node.id, detail: "component " + node.component_path + " / " + node.component_name + " found=" + JSON.stringify(lib.components.map(c => [c.path, c.name]))}); continue; }
      sh = comp.instance();
    } else { conflicts.push({code: "unsupported_node", id: node.id}); continue; }
    created.push(node.id);
    sh.setPluginData("engine_managed", "true");
    sh.setPluginData("engine_id", node.id);
    sh.setPluginData("engine_kind", node.type);
    sh.setPluginData("engine_ir", spec.ir_id);
  }
  sh.name = node.name;
  if (node.type === "rect") {
    if (node.width !== undefined && node.height !== undefined) sh.resize(node.width, node.height);
    sh.x = node.x; sh.y = node.y;
    const f = resolveFill(node.fill, colors);
    if (f) sh.fills = [{ fillColor: f, fillOpacity: 1 }];
  } else if (node.type === "text") {
    sh.characters = node.text || "";
    sh.x = node.x; sh.y = node.y;
    if (node.fontSize) sh.fontSize = String(node.fontSize);
    try { sh.fontFamily = "Inter"; } catch (e) {}
    const f = resolveFill(node.fill, colors);
    if (f) sh.fills = [{ fillColor: f, fillOpacity: 1 }];
  } else if (node.type === "instance") {
    sh.x = node.x; sh.y = node.y;
    if (node.label !== undefined && node.label !== null) {
      let labelNode = null;
      walk(sh, s => {
        if (!labelNode && s.type === "text") labelNode = s;
      });
      if (labelNode) labelNode.characters = node.label;
    }
  }
  if (sh.parent && sh.parent.id !== board.id) {
    try { board.appendChild(sh); } catch (e) {}
  }
}
const nodeIds = [];
walk(board, s => {
  const eid = pdGet(s, "engine_id");
  if (eid) nodeIds.push({ id: eid, type: s.type, name: s.name });
});
return { conflicts, boardId: board.id, created, nodeIds };
"""

APPLY_TOKENS_JS = HELPERS + """
const specs = TOKEN_SPECS;
let set = lib.tokens.sets.find(s => s.name === SET_NAME_JSON);
if (!set) set = lib.tokens.addSet({ name: SET_NAME_JSON, active: true });
const existing = {};
(set.tokens || []).forEach(t => { existing[t.name] = t; });
for (const t of specs) {
  if (!existing[t.name]) set.addToken({ type: t.type, name: t.name, value: t.value });
}
return { setId: set.id, tokens: (set.tokens || []).map(t => ({ name: t.name, type: t.type, value: String(t.value), resolved: t.resolvedValueString || String(t.value) })) };
"""

APPLY_COMPONENT_JS = HELPERS + """
const spec = SPEC_JSON;
const colors = COLOR_MAP;
let comp = lib.components.find(c => c.path === COMP_PATH_JSON && c.name === spec.name);
if (comp) return { componentId: comp.id, name: comp.name, path: comp.path, existed: true, conflicts: [] };
const conflicts = [];
const board = penpot.createBoard();
board.name = spec.name;
board.setPluginData("engine_managed", "true");
board.setPluginData("engine_id", spec.id);
board.setPluginData("engine_kind", "component");
board.setPluginData("engine_ir", spec.ir_id);
board.resize(spec.width, spec.height);
board.x = 0; board.y = 0;
for (const node of spec.nodes) {
  let sh;
  if (node.type === "rect") {
    sh = penpot.createRectangle();
    sh.resize(node.width, node.height);
  } else if (node.type === "text") {
    sh = penpot.createText(node.text || "");
    if (node.fontSize) sh.fontSize = String(node.fontSize);
    try { sh.fontFamily = "Inter"; } catch (e) {}
  } else { continue; }
  sh.name = node.name; sh.x = node.x; sh.y = node.y;
  const f = resolveFill(node.fill, colors);
  if (f) sh.fills = [{ fillColor: f, fillOpacity: 1 }];
  board.appendChild(sh);
}
comp = lib.createComponent([board]);
comp.name = COMP_PATH_JSON + " / " + spec.name;
return { componentId: comp.id, name: comp.name, path: comp.path, existed: false, conflicts };
"""

APPLY_INTERACTIONS_JS = HELPERS + """
const specs = INTERACTIONS;
const conflicts = [];
let wired = 0;
for (const it of specs) {
  const src = findGlobal(it.node);
  const dst = findGlobal(it.target);
  if (!src || !dst) { conflicts.push({ code: "missing_interaction_endpoint", node: it.node, target: it.target }); continue; }
  const existing = (src.interactions || []).some(i =>
    i.trigger === it.trigger && i.action && i.action.type === "navigate-to" &&
    i.action.destination && i.action.destination.id === dst.id);
  if (!existing) {
    src.addInteraction(it.trigger, { type: "navigate-to", destination: dst });
    wired += 1;
  }
}
return { wired, conflicts };
"""

READBACK_JS = """
const f = penpot.currentFile;
const lib = penpot.library.local;
const pd = (s, k) => { try { return s.getPluginData(k) || ""; } catch (e) { return ""; } };
const walk = (s, cb) => { cb(s); if (s.children) s.children.forEach(c => walk(c, cb)); };
const pages = f.pages.map(p => {
  const shapes = [];
  (p.root.children || []).forEach(c => walk(c, s => {
    let fill = null, hasImage = false, chars = null;
    try { fill = (s.fills && s.fills[0] && s.fills[0].fillColor) || null; } catch (e) {}
    try { hasImage = !!(s.fills && s.fills.some(x => x && x.fillImage)); } catch (e) {}
    try { chars = s.characters !== undefined ? s.characters : null; } catch (e) {}
    shapes.push({
      id: s.id, type: s.type, name: s.name, x: s.x, y: s.y, width: s.width, height: s.height,
      fillColor: fill, fillHasImage: hasImage, characters: chars, parent_id: s.parent ? s.parent.id : null,
      engine_managed: pd(s, "engine_managed"), engine_id: pd(s, "engine_id"),
      engine_kind: pd(s, "engine_kind"),
      interactions: (s.interactions || []).map(i => ({
        trigger: i.trigger, actionType: i.action && i.action.type,
        destinationId: i.action && i.action.destination ? i.action.destination.id : null
      }))
    });
  }));
  return { id: p.id, name: p.name, shapes };
});
const sets = lib.tokens.sets.filter(s => s.name === SET_NAME_JS).map(s => ({
  id: s.id, name: s.name,
  tokens: (s.tokens || []).map(t => ({ name: t.name, type: t.type, value: String(t.value), resolved: t.resolvedValueString || String(t.value) }))
}));
const components = lib.components.map(c => ({ id: c.id, name: c.name, path: c.path }));
return { revn: f.revn, pages, tokenSets: sets, components };
"""


class PenpotIRMapper:
    def __init__(self, session):
        self.s = session

    # ------------------------------------------------------------ low-level helpers
    def _code(self, js: str) -> dict:
        r = self.s.code(js)
        return r.get("result") if isinstance(r.get("result"), dict) else r

    def _ensure_pages(self, page_names: list[str]) -> dict:
        js = f"""
        const names = {json.dumps(page_names)};
        const f = penpot.currentFile;
        const out = {{}};
        for (const name of names) {{
          let p = f.pages.find(p => p.name === name);
          if (!p) {{ p = penpot.createPage(); p.name = name; out[name] = {{ id: p.id, created: true }}; }}
          else out[name] = {{ id: p.id, created: false }};
        }}
        return out;
        """
        return self._code(js)

    def _open_page(self, name: str) -> None:
        self.s.code(f"""
        const p = penpot.currentFile.pages.find(p => p.name === {json.dumps(name)});
        if (!p) throw new Error("page missing: {name}");
        await penpot.openPage(p);
        return {{ opened: p.name }};
        """)

    def _page_order(self, ir: dict) -> tuple[list[str], str]:
        page_names = [p["name"] for p in ir["pages"]]
        comp_page = ir["name"] + " Components"
        return page_names, comp_page

    # ------------------------------------------------------------ apply
    def apply(self, ir: dict, report_path: str | pathlib.Path | None = None) -> dict:
        errs = validate_ir(ir)
        if errs:
            raise ValueError("; ".join(errs))
        colors = {t["name"]: t["value"] for t in ir["tokens"] if t["type"] == "color"}
        comp_by_id = {c["id"]: c for c in ir["components"]}
        page_names, comp_page = self._page_order(ir)
        pages_info = self._ensure_pages(page_names + [comp_page])
        conflicts = []
        created_pages = [n for n, v in pages_info.items() if v.get("created")]

        # tokens
        tok_res = self._code(APPLY_TOKENS_JS.replace("SET_NAME_JSON", json.dumps(SET_NAME))
                             .replace("TOKEN_SPECS", json.dumps([{"name": t["name"], "type": t["type"], "value": t["value"]} for t in ir["tokens"]])))
        set_id = tok_res.get("setId")
        token_names = sorted(t["name"] for t in ir["tokens"])
        token_values = {t["name"]: str(t["value"]) for t in ir["tokens"]}

        # components (on helper page)
        self._open_page(comp_page)
        comp_report = []
        for comp in ir["components"]:
            spec = {"id": comp["id"], "name": comp["name"], "width": comp["width"],
                    "height": comp["height"], "nodes": comp["nodes"], "ir_id": ir["id"]}
            js = (APPLY_COMPONENT_JS.replace("SPEC_JSON", json.dumps(spec))
                  .replace("COLOR_MAP", json.dumps(colors))
                  .replace("COMP_PATH_JSON", json.dumps(COMP_PATH)))
            res = self._code(js)
            if res.get("conflicts"):
                conflicts.extend(res["conflicts"])
            if res.get("error"):
                conflicts.append({"code": "component_error", "id": comp["id"], "detail": res["error"]})
            comp_report.append({"id": comp["id"], "name": res.get("name", comp["name"]),
                                "path": res.get("path", COMP_PATH), "componentId": res.get("componentId")})

        # screens per page
        comp_info = {
            "cmp-button-primary": {"name": comp_report[0]["name"], "path": comp_report[0]["path"]},
            "cmp-card": {"name": comp_report[1]["name"], "path": comp_report[1]["path"]},
        }
        screens_report = []
        for page in ir["pages"]:
            self._open_page(page["name"])
            x_cursor = 0
            for screen in page["screens"]:
                nodes_spec = []
                for n in screen["nodes"]:
                    nd = dict(n)
                    if nd["type"] == "instance":
                        comp = comp_info[nd["component"]]
                        nd["component_name"] = comp["name"]
                        nd["component_path"] = comp["path"]
                    nodes_spec.append(nd)
                spec = {"ir_id": ir["id"], "id": screen["id"], "name": screen["name"],
                        "width": screen["width"], "height": screen["height"],
                        "fill": screen.get("fill"), "x": x_cursor, "y": 0,
                        "nodes": nodes_spec}
                js = (APPLY_SCREEN_JS.replace("SPEC_JSON", json.dumps(spec))
                      .replace("COLOR_MAP", json.dumps(colors))
                      .replace("COMP_PATH_JSON", json.dumps(COMP_PATH)))
                res = self._code(js)
                if res.get("conflicts"):
                    conflicts.extend(res["conflicts"])
                if res.get("error"):
                    conflicts.append({"code": "screen_error", "id": screen["id"], "detail": res["error"]})
                screens_report.append({"id": screen["id"], "name": screen["name"], "page": page["name"],
                                       "boardId": res.get("boardId"), "nodeIds": res.get("nodeIds", []),
                                       "created": res.get("created", [])})
                x_cursor += screen["width"] + 40

        # interactions after all screens exist (global lookup supports cross-page targets)
        all_inters = []
        for page in ir["pages"]:
            for screen in page["screens"]:
                for it in screen["interactions"]:
                    all_inters.append(dict(it, screen=screen["id"]))
        inter_res = self._code(APPLY_INTERACTIONS_JS.replace("INTERACTIONS", json.dumps(all_inters))) if all_inters else {"wired": 0, "conflicts": []}
        if inter_res.get("conflicts"):
            conflicts.extend(inter_res["conflicts"])

        report = {
            "schema_version": "1.0",
            "ir_id": ir["id"],
            "applied_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "pages": [{"name": n, "created": bool(pages_info[n].get("created"))} for n in page_names + [comp_page]],
            "screens": screens_report,
            "components": comp_report,
            "tokens": {"setName": SET_NAME, "setId": set_id, "names": token_names, "values": token_values},
            "interactions": {"total": len(all_inters), "newlyWired": inter_res.get("wired", 0)},
            "conflicts": conflicts,
            "unmapped": [],
            "losses": LOSSES,
            "createdPages": created_pages,
        }
        if report_path:
            pathlib.Path(report_path).parent.mkdir(parents=True, exist_ok=True)
            pathlib.Path(report_path).write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        return report

    # ------------------------------------------------------------ readback
    def readback(self, ir: dict) -> dict:
        raw = self._code(READBACK_JS.replace("SET_NAME_JS", json.dumps(SET_NAME)))
        board_id_to_engine: dict[str, str] = {}
        for page in raw.get("pages", []):
            for sh in page.get("shapes", []):
                if sh.get("engine_id"):
                    board_id_to_engine[sh["id"]] = sh["engine_id"]
        pages_by_name = {p["name"]: p for p in raw.get("pages", [])}
        rb_pages = []
        for ir_page in ir["pages"]:
            actual = pages_by_name.get(ir_page["name"])
            rb_screens = []
            if actual:
                by_engine = {s["engine_id"]: s for s in actual["shapes"] if s.get("engine_id")}
                by_id = {s["id"]: s for s in actual["shapes"]}
                for ir_screen in ir_page["screens"]:
                    b = by_engine.get(ir_screen["id"])
                    if not b:
                        rb_screens.append({"id": ir_screen["id"], "found": False})
                        continue
                    # descendants by parent_id chain
                    desc = []
                    frontier = [b["id"]]
                    while frontier:
                        pid = frontier.pop(0)
                        for sh in actual["shapes"]:
                            if sh.get("parent_id") == pid:
                                desc.append(sh)
                                frontier.append(sh["id"])
                    # instance internal children (component definition copies) are not IR nodes:
                    # skip everything below an instance board and collect only screen-level nodes
                    by_id_all = {sh["id"]: sh for sh in actual["shapes"]}
                    instance_node_ids = {n["id"] for n in ir_screen["nodes"] if n["type"] == "instance"}
                    instance_shape_ids = {sh["id"] for sh in desc
                                          if sh.get("engine_id") in instance_node_ids}
                    def _under_instance(sh):
                        pid = sh.get("parent_id")
                        while pid:
                            if pid in instance_shape_ids:
                                return True
                            parent = by_id_all.get(pid)
                            pid = parent.get("parent_id") if parent else None
                        return False
                    desc = [sh for sh in desc if not _under_instance(sh)]
                    nodes = []
                    for sh in desc:
                        eid = sh.get("engine_id")
                        if not eid:
                            continue
                        nodes.append({
                            "id": eid, "shapeId": sh["id"], "type": sh["type"], "name": sh["name"],
                            "x": sh["x"], "y": sh["y"], "width": sh["width"], "height": sh["height"],
                            "fill": (sh.get("fillColor") or "").lower() or None,
                            "text": sh.get("characters"), "fillHasImage": bool(sh.get("fillHasImage")),
                            "managed": sh.get("engine_managed") == "true",
                            "engineKind": sh.get("engine_kind"),
                        })
                    inters = []
                    for sh in [b] + desc:
                        for it in sh.get("interactions", []) or []:
                            inters.append({
                                "node": sh.get("engine_id"), "trigger": it.get("trigger"),
                                "action": it.get("actionType"),
                                "destinationShapeId": it.get("destinationId"),
                                "target": board_id_to_engine.get(it.get("destinationId")),
                            })
                    rb_screens.append({
                        "id": ir_screen["id"], "found": True, "boardId": b["id"],
                        "type": b["type"], "name": b["name"], "width": b["width"], "height": b["height"],
                        "fill": (b.get("fillColor") or "").lower() or None,
                        "nodes": nodes, "interactions": inters,
                        "childCount": len(desc),
                        "unmanagedChildren": sum(1 for sh in desc if sh.get("engine_managed") != "true"),
                    })
            rb_pages.append({"name": ir_page["name"], "found": actual is not None, "screens": rb_screens})
        sets = raw.get("tokenSets", [])
        tokens = []
        if sets:
            tokens = [{"name": t["name"], "type": t["type"], "value": t["value"], "resolved": t.get("resolved")} for t in sets[0].get("tokens", [])]
        comps = [c for c in raw.get("components", []) if (c.get("path") or "").startswith(COMP_PATH)]
        return {
            "revn": raw.get("revn"),
            "pages": rb_pages,
            "tokens": tokens,
            "components": comps,
            "allPages": [p["name"] for p in raw.get("pages", [])],
        }

    # ------------------------------------------------------------ render comparison
    def render_compare(self, ir: dict, rb: dict, out_dir: str | pathlib.Path | None = None) -> dict:
        out_dir = pathlib.Path(out_dir or EVIDENCE / "renders")
        out_dir.mkdir(parents=True, exist_ok=True)
        colors = {t["name"]: t["value"].lower() for t in ir["tokens"] if t["type"] == "color"}
        expected_tokens = {t["name"]: str(t["value"]).lower() for t in ir["tokens"]}

        def resolve(fill):
            if not fill:
                return None
            return fill.lower() if fill.startswith("#") else colors.get(fill)

        rb_pages = {p["name"]: p for p in rb["pages"]}
        checklist = []
        for page in ir["pages"]:
            rb_page = rb_pages.get(page["name"], {"screens": []})
            rb_screens = {s["id"]: s for s in rb_page["screens"]}
            for screen in page["screens"]:
                rb_s = rb_screens.get(screen["id"], {"found": False})
                checks = {}
                checks["readback_board_exists"] = bool(rb_s.get("found"))
                checks["board_is_editable_board"] = rb_s.get("type") == "board"
                if rb_s.get("found"):
                    png = self.s.export_png(rb_s["boardId"])
                    png_path = out_dir / f"{screen['id']}.png"
                    png_path.write_bytes(png)
                    width = int.from_bytes(png[16:20], "big")
                    height = int.from_bytes(png[20:24], "big")
                    png_ok = png[:8] == b"\x89PNG\r\n\x1a\n" and len(png) > 100
                    dims_ok = abs(width - screen["width"]) <= 1 and abs(height - screen["height"]) <= 1
                    rb_nodes = {n["id"]: n for n in rb_s.get("nodes", [])}
                    ir_nodes = {n["id"]: n for n in screen["nodes"]}
                    hierarchy_ok = set(rb_nodes) == set(ir_nodes) and len(rb_nodes) == len(ir_nodes)
                    geometry_ok = True
                    for n in screen["nodes"]:
                        got = rb_nodes.get(n["id"])
                        if not got:
                            geometry_ok = False
                            continue
                        if abs(got["x"] - n["x"]) > 1 or abs(got["y"] - n["y"]) > 1:
                            geometry_ok = False
                        if n["type"] == "rect":
                            if got["type"] != "rectangle" or abs(got["width"] - n["width"]) > 1 or abs(got["height"] - n["height"]) > 1:
                                geometry_ok = False
                            if got["fill"] != resolve(n.get("fill")):
                                geometry_ok = False
                        elif n["type"] == "text":
                            if got["type"] != "text" or got["text"] != n["text"] or got["fill"] != resolve(n.get("fill")):
                                geometry_ok = False
                        elif n["type"] == "instance":
                            if got["type"] != "board" or got.get("fillHasImage"):
                                geometry_ok = False
                    checks["hierarchy_matches_ir"] = hierarchy_ok
                    checks["geometry_style_matches_ir"] = geometry_ok
                    text_nodes = [n for n in screen["nodes"] if n["type"] == "text"]
                    checks["text_nodes_editable"] = all(
                        rb_nodes.get(n["id"], {}).get("type") == "text" and rb_nodes[n["id"]].get("text") == n["text"]
                        for n in text_nodes)
                    inst_nodes = [n for n in screen["nodes"] if n["type"] == "instance"]
                    checks["component_instances_real"] = all(
                        rb_nodes.get(n["id"], {}).get("type") == "board" and rb_nodes[n["id"]].get("width", 0) > 0
                        for n in inst_nodes)
                    checks["no_bitmap_screens"] = not any(n.get("fillHasImage") for n in rb_s.get("nodes", []))
                    checks["interactions_match_ir"] = all(
                        any(it["node"] == inter["node"] and it["trigger"] == inter["trigger"]
                            and it["action"] == inter["action"] and it["target"] == inter["target"]
                            for it in rb_s.get("interactions", []))
                        for inter in screen["interactions"]
                    )
                    checks["no_extra_engine_nodes"] = len(rb_nodes) == len(ir_nodes)
                    checklist.append({
                        "screenId": screen["id"], "screenName": screen["name"], "page": page["name"],
                        "png": f"prototypes/penpot-ir/evidence/renders/{screen['id']}.png",
                        "pngBytes": len(png), "pngWidth": width, "pngHeight": height,
                        "expectedWidth": screen["width"], "expectedHeight": screen["height"],
                        "checks": {"png_exported": png_ok, "png_dimensions": dims_ok, **checks},
                        "manual_review": [
                            "compare exported PNG typography/alignment/spacing against approved design intent",
                            "confirm component instance label overrides read naturally in the rendered PNG",
                        ],
                    })
                else:
                    checklist.append({"screenId": screen["id"], "screenName": screen["name"], "page": page["name"],
                                      "checks": checks, "manual_review": []})
        checks_global = {
            "at_least_3_ir_pages_present": sum(1 for p in ir["pages"] if rb_pages.get(p["name"], {}).get("found")) >= 3,
            "all_screens_found": all(s.get("found") for p in rb["pages"] for s in p["screens"]),
            "tokens_resolved_match_ir": all(
                any(t["name"] == name and str(t["value"]).lower() == val for t in rb["tokens"])
                for name, val in expected_tokens.items()) and len(rb["tokens"]) >= len(expected_tokens),
            "components_present": all(
                any(c["name"] == comp["name"] for c in rb["components"])
                for comp in ir["components"]),
        }
        automated_ok = all(checks_global.values()) and all(
            all(v for v in row["checks"].values()) for row in checklist)
        report = {
            "schema_version": "1.0",
            "ir_id": ir["id"],
            "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "global_checks": checks_global,
            "screens": checklist,
            "automated_checks_passed": automated_ok,
            "manual_review_note": "Automated checklist verifies structure/geometry/tokens/interactions/PNG dimensions; visual polish (typography, spacing, composition) still requires human review of exported PNGs.",
        }
        EVIDENCE.mkdir(parents=True, exist_ok=True)
        (EVIDENCE / "render-comparison.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n")
        return report


def cleanup(ir: dict, session) -> dict:
    """Removes only mapper-created pages/components/token set on the dedicated probe file."""
    page_names, comp_page = [p["name"] for p in ir["pages"]], ir["name"] + " Components"
    js = f"""
    const lib = penpot.library.local;
    const names = {json.dumps(page_names + [comp_page])};
    lib.components.filter(c => (c.path || "") === {json.dumps(COMP_PATH)} || (c.path || "").indexOf({json.dumps(COMP_PATH)}) === 0).forEach(c => {{ try {{ c.remove(); }} catch (e) {{}} }});
    const set = lib.tokens.sets.find(s => s.name === {json.dumps(SET_NAME)});
    if (set) {{ try {{ set.remove(); }} catch (e) {{}} }}
    names.forEach(n => {{
      const p = penpot.currentFile.pages.find(p => p.name === n);
      if (p) p.remove();
    }});
    const orig = penpot.currentFile.pages.find(p => p.name === "Page 1") || penpot.currentFile.pages[0];
    if (orig) await penpot.openPage(orig);
    return {{ pages: penpot.currentFile.pages.map(p => p.name) }};
    """
    return session.code(js).get("result")
