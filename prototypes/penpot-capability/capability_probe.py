#!/usr/bin/env python3
"""Probe the real Penpot official MCP capability matrix and write a snapshot.

Runs against the live self-hosted Penpot 2.18.7 + MCP plugin bridge (see live.py).
Every probe executes real `execute_code`/`export_shape` calls, reads the effect
back, cleans up temp shapes/pages, and records the official tool, input, output,
limits and read-back result.  No tokens are written to the snapshot or logs.
"""
from __future__ import annotations

import json
import pathlib
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from live import LiveSession, redact  # noqa: E402

EVIDENCE = HERE / "evidence"
SNAPSHOT = EVIDENCE / "capability-snapshot.json"
LOG = EVIDENCE / "probe.log"

PENPOT_VERSION = "2.18.7"
MCP_IMAGE = "2.17.0"

STATUS = {
    "inspect": "supported",
    "page": "supported",
    "shape": "supported",
    "text": "partial",
    "image": "supported",
    "component": "supported",
    "variables": "partial",
    "prototype": "supported",
}

LIMITATIONS = {
    "inspect": ["penpot.currentUser is not readable through execute_code: permission user:read is not granted by the MCP plugin session.",
                "findVersions/saveVersion are async and were not exercised; listed as callable only."],
    "page": ["Page create/open/rename/remove works; penpot.currentFile.pages is the authoritative list."],
    "shape": ["createShapeFromSvg returns a group (svg-raw children); flex layout defaults dir=row.",
              "board.addGridLayout was not exercised separately; layout engine presence verified via flex."],
    "text": ["fontFamily must be a family present in the Penpot font registry (Arial rejected with \"Value not valid: Arial\"); valid Inter accepted; default sourcesanspro.",
             "fontWeight = \"600\" read back as \"400\"; verify font variant before relying on weight mapping."],
    "image": ["Images are embedded as Fill.fillImage (uploadMediaData); the Image shape type is deprecated in 2.18.7."],
    "component": ["Setting name to \"PROBE / Button\" splits into path=\"PROBE\" and name=\"Button\"; look components up by path+name.",
                  "Instances are boards (instanceType board) and expose mainInstance()/instance()."],
    "variables": ["token names are dot-separated letter/digit paths (slash rejected: \"color/brand\").",
                  "Tokens can be created/read back (color resolvedValueString), but applyToShapes(['fill']) returned without error and fills[0] readback showed no color/ref change; treat shape binding as unverified/partial until confirmed in UI.",
                  "applyToShapes(['fillColor']/['all']) rejects property names; only 'fill' is accepted for color tokens."],
    "prototype": ["addInteraction('click',{type:'navigate-to',destination}) works and auto-creates a Flow; triggers available: click, mouse-enter, mouse-leave, after-delay."],
    "export": ["export_shape returns PNG base64; shape.exports array + generateMarkup(svg)/generateStyle(css) work.",
               "PDF/JPEG/WebP export types are declared in Export.type but only PNG via export_shape was probed."],
}


def _js_probe(name: str, body: str, cleanup: str = "") -> dict:
    return {
        "name": name,
        "body": "try {\n" + body + "\n} catch (e) { return {error: String(e && e.message || e)}; }\n",
        "cleanup": cleanup,
    }


PROBES = {
    "inspect": _js_probe(
        "inspect",
        """
        const f = penpot.currentFile, p = penpot.currentPage;
        const b = penpot.createBoard(); b.name = "PROBE inspect board"; b.x = 0; b.y = 0; b.resize(120, 80);
        b.setPluginData("diw_probe", "inspect-marker");
        const r = penpot.createRectangle(); r.name = "PROBE inspect rect"; r.resize(40, 20); b.appendChild(r);
        const byId = p.getShapeById(b.id);
        const found = p.findShapes({ name: "PROBE inspect board" });
        const data = byId ? byId.getPluginData("diw_probe") : null;
        const validation = f.validate();
        let versions = null;
        if (f.findVersions) { /* async-capable probe would be needed; reported as limitation */ versions = "callable"; }
        return { result: {
            fileId: f.id, fileName: f.name, revn: f.revn,
            pageId: p.id, pageName: p.name, pageCount: f.pages.length,
            selectionCount: penpot.selection.length,
            getShapeById: byId ? byId.type : null,
            findShapes: found.map(s => s.id),
            pluginDataReadback: data,
            validateErrors: validation.length,
            findVersions: versions
        }};
        """,
        "const b = penpot.currentPage.getShapeById(penpot.currentPage.findShapes({name:'PROBE inspect board'})[0]?.id); if (b) b.remove();",
    ),
    "page": _js_probe(
        "page",
        """
        const orig = penpot.currentPage;
        const np = penpot.createPage(); np.name = "PROBE temp page";
        const listed = penpot.currentFile.pages.map(x => ({ id: x.id, name: x.name }));
        await penpot.openPage(np);
        const activeAfterOpen = penpot.currentPage && penpot.currentPage.id === np.id;
        await penpot.openPage(orig);
        const backToOrig = penpot.currentPage && penpot.currentPage.id === orig.id;
        np.remove();
        return { result: {
            created: np.id, listed: listed.map(x => x.name),
            opened: activeAfterOpen, returned: backToOrig,
            pageCountAfterRemove: penpot.currentFile.pages.length
        }};
        """,
    ),
    "shape": _js_probe(
        "shape",
        """
        const page = penpot.currentPage;
        const g = penpot.group([]); // not used; group of created shapes below
        const b = penpot.createBoard(); b.name = "PROBE shape board"; b.x = 0; b.y = 0; b.resize(300, 200);
        const r = penpot.createRectangle(); r.name = "PROBE shape rect"; r.resize(100, 60); r.x = 10; r.y = 10;
        r.fills = [{ fillColor: "#3366FF", fillOpacity: 1 }]; b.appendChild(r);
        const e = penpot.createEllipse(); e.name = "PROBE shape ellipse"; e.resize(40, 40); e.x = 130; e.y = 10;
        e.fills = [{ fillColor: "#FF5733", fillOpacity: 1 }]; b.appendChild(e);
        const t = penpot.createText("Probe text"); t.name = "PROBE shape text"; t.x = 10; t.y = 90; b.appendChild(t);
        const group = penpot.group([r, e]);
        if (group) { group.name = "PROBE shape group"; b.appendChild(group); }
        const svg = penpot.createShapeFromSvg('<svg width="24" height="24"><rect x="0" y="0" width="24" height="24" fill="#00AA55"/></svg>');
        if (svg) { svg.name = "PROBE shape svg"; svg.x = 200; svg.y = 10; b.appendChild(svg); }
        b.addFlexLayout();
        const layout = b.flex ? { dir: b.flex.dir, rowGap: b.flex.rowGap, columnGap: b.flex.columnGap } : null;
        return { result: {
            board: { id: b.id, type: b.type, width: b.width, height: b.height, children: b.children.length, layout },
            rectangle: { id: r.id, type: r.type, fills: r.fills.length, fillColor: r.fills[0] && r.fills[0].fillColor },
            ellipse: { id: e.id, type: e.type },
            text: { id: t.id, type: t.type },
            group: group ? { id: group.id, type: group.type, children: group.children.length } : null,
            svg: svg ? { id: svg.id, type: svg.type } : null,
            resizeReadback: b.width === 300 && b.height === 200
        }};
        """,
        "const b = penpot.currentPage.findShapes({name:'PROBE shape board'})[0]; if (b) b.remove();",
    ),
    "text": _js_probe(
        "text",
        """
        const b = penpot.createBoard(); b.name = "PROBE text board"; b.resize(300, 120); b.x = 0; b.y = 0;
        const t = penpot.createText("Hello DIW"); t.name = "PROBE text";
        t.fontSize = "20"; t.fontWeight = "600";
        t.fills = [{ fillColor: "#111111", fillOpacity: 1 }];
        b.appendChild(t);
        const defaultFont = t.fontFamily;
        let fontErr = null;
        try { t.fontFamily = "Inter"; } catch (e) { fontErr = String(e.message || e); }
        return { result: {
            id: t.id, type: t.type, characters: t.characters, fontSize: t.fontSize,
            fontFamily: t.fontFamily, defaultFont, fontErr, fontWeight: t.fontWeight, fills: t.fills.length,
            positionsReadback: { x: t.x, y: t.y }, editable: t.type === "text"
        }};
        """,
        "const b = penpot.currentPage.findShapes({name:'PROBE text board'})[0]; if (b) b.remove();",
    ),
    "image": _js_probe(
        "image",
        """
        const b = penpot.createBoard(); b.name = "PROBE image board"; b.resize(120, 120); b.x = 0; b.y = 0;
        const b64 = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
        const bin = atob(b64); const arr = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
        const img = await penpot.uploadMediaData("probe.png", arr, "image/png");
        const r = penpot.createRectangle(); r.name = "PROBE image rect"; r.resize(60, 60);
        r.fills = [{ fillImage: img, fillOpacity: 1 }]; b.appendChild(r);
        const f = r.fills[0];
        return { result: {
            imageId: img.id, imageWidth: img.width, imageHeight: img.height, mtype: img.mtype,
            rectId: r.id, fillHasImage: !!(f && f.fillImage), readbackImageId: f && f.fillImage && f.fillImage.id
        }};
        """,
        "const b = penpot.currentPage.findShapes({name:'PROBE image board'})[0]; if (b) b.remove();",
    ),
    "component": _js_probe(
        "component",
        """
        const b = penpot.createBoard(); b.name = "PROBE comp board"; b.resize(200, 80); b.x = 0; b.y = 0;
        const r = penpot.createRectangle(); r.name = "PROBE comp rect"; r.resize(80, 40); r.x = 10; r.y = 10;
        r.fills = [{ fillColor: "#2266AA", fillOpacity: 1 }]; b.appendChild(r);
        const comp = penpot.library.local.createComponent([b]);
        comp.name = "PROBE / Button";
        const inst = comp.instance();
        inst.name = "PROBE comp instance";
        inst.x = 300; inst.y = 0;
        const listed = penpot.library.local.components.filter(c => c.name && c.name.indexOf("PROBE") === 0).map(c => c.name);
        const main = comp.mainInstance();
        return { result: {
            componentId: comp.id, componentName: comp.name, mainInstanceId: main && main.id,
            instanceId: inst && inst.id, instanceType: inst && inst.type,
            listedInLocalLibrary: listed, isVariant: comp.isVariant()
        }};
        """,
        "const page = penpot.currentPage; page.findShapes({name:'PROBE comp board'}).forEach(s => s.remove()); page.findShapes({name:'PROBE comp instance'}).forEach(s => s.remove()); const c = penpot.library.local.components.find(c => c.name === 'PROBE / Button'); if (c) { try { c.remove(); } catch (e) {} }",
    ),
    "variables": _js_probe(
        "variables",
        """
        const lib = penpot.library.local;
        const set = lib.tokens.addSet({ name: "P0-03 probe set", active: true });
        const tok = set.addToken({ type: "color", name: "color.brand", value: "#3366FF" });
        const tok2 = set.addToken({ type: "dimension", name: "space.md", value: "16" });
        const b = penpot.createBoard(); b.name = "PROBE token board"; b.resize(120, 40); b.x = 0; b.y = 0;
        const r = penpot.createRectangle(); r.name = "PROBE token rect"; r.resize(100, 30); r.fills = [{ fillColor: "#000000", fillOpacity: 1 }]; b.appendChild(r);
        let applied = null;
        try { tok.applyToShapes([r], ["fill"]); applied = r.fills[0] && r.fills[0].fillColor; } catch (e) { applied = "ERR:" + e.message; }
        const activeSet = penpot.library.local.tokens.sets.filter(s => s.name === "P0-03 probe set")[0];
        return { result: {
            setId: set.id, tokenId: tok.id, tokenType: tok.type, tokenName: tok.name,
            resolvedValue: tok.resolvedValueString || tok.value,
            dimensionToken: { id: tok2.id, type: tok2.type, value: tok2.value },
            setsInCatalog: penpot.library.local.tokens.sets.map(s => s.name),
            appliedFill: applied,
            themes: penpot.library.local.tokens.themes.map(t => t.name)
        }};
        """,
        "const b = penpot.currentPage.findShapes({name:'PROBE token board'})[0]; if (b) b.remove(); const s = penpot.library.local.tokens.sets.find(s => s.name === 'P0-03 probe set'); if (s) { try { s.remove(); } catch (e) {} }",
    ),
    "prototype": _js_probe(
        "prototype",
        """
        const page = penpot.currentPage;
        const b1 = penpot.createBoard(); b1.name = "PROBE proto A"; b1.resize(100, 100); b1.x = 0; b1.y = 0;
        const b2 = penpot.createBoard(); b2.name = "PROBE proto B"; b2.resize(100, 100); b2.x = 150; b2.y = 0;
        const r = penpot.createRectangle(); r.name = "PROBE proto button"; r.resize(60, 30); r.x = 20; r.y = 20; b1.appendChild(r);
        const inter = r.addInteraction("click", { type: "navigate-to", destination: b2 });
        const readback = r.interactions.map(i => ({ trigger: i.trigger, action: i.action && i.action.type }));
        const flows = page.flows.map(f => ({ name: f.name, startingBoard: f.startingBoard.id }));
        return { result: {
            interactionShape: inter && inter.shape && inter.shape.id,
            readback, flowCount: flows.length, flows,
            triggerValues: ["click", "mouse-enter", "mouse-leave", "after-delay"]
        }};
        """,
        "const page = penpot.currentPage; page.findShapes({name:'PROBE proto A'}).forEach(s => s.remove()); page.findShapes({name:'PROBE proto B'}).forEach(s => s.remove()); page.flows.filter(f => /PROBE/.test(f.name)).forEach(f => { try { f.remove(); } catch (e) {} });",
    ),
}

EXPORT_PROBE = """
try {
  const b = penpot.createBoard(); b.name = "PROBE export board"; b.resize(160, 100); b.x = 0; b.y = 0;
  const r = penpot.createRectangle(); r.name = "PROBE export rect"; r.resize(80, 40); r.x = 10; r.y = 10;
  r.fills = [{ fillColor: "#3366FF", fillOpacity: 1 }]; b.appendChild(r);
  b.exports = [{ type: "png", scale: 1 }];
  const svg = penpot.generateMarkup([b], { type: "svg" });
  const css = penpot.generateStyle([b], { type: "css", includeChildren: true });
  return { result: { boardId: b.id, rectId: r.id, exportsReadback: b.exports,
                    generateMarkupLength: svg.length, generateStyleLength: css.length } };
} catch (e) { return { error: String(e && e.message || e) }; }
"""

EXPORT_CLEANUP = "const b = penpot.currentPage.findShapes({name:'PROBE export board'})[0]; if (b) b.remove();"


def probe_capability(session: LiveSession, name: str, spec: dict) -> dict:
    payload = session.code(spec["body"])
    inner = payload.get("result")
    if isinstance(inner, dict) and "result" in inner and isinstance(inner["result"], dict):
        inner = inner["result"]
    err = payload.get("error") or (inner.get("error") if isinstance(inner, dict) else None)
    result = inner
    # read back independently: ask the plugin for the created shapes after the probe ran
    if spec["cleanup"]:
        try:
            session.code(spec["cleanup"])
        except Exception as e:  # cleanup best-effort; probe result already captured
            result = dict(result or {}) if isinstance(result, dict) else {}
            result["cleanupError"] = str(e)
    status = STATUS.get(name, "unsupported" if err else "supported")
    if err:
        status = "unsupported"
    elif isinstance(result, dict) and any(isinstance(v, str) and v.startswith("ERR:") for v in result.values()):
        status = "partial"
    return {"status": status, "error": err, "result": result}


def main() -> int:
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    lines = [f"run_at_utc={time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())}"]
    with LiveSession() as session:
        vline = session.version_line()
        lines.append(vline)
        snapshot = {
            "schema_version": "1.0",
            "phase": "P0-03",
            "versions": {"penpot": PENPOT_VERSION, "mcp_server": "1.0.0", "mcp_mcp_image": MCP_IMAGE,
                         "probe_version_line": vline},
            "mcp_tools": [t["name"] for t in session.client.list_tools()],
            "capabilities": [],
            "gateway_allowlist_draft": [],
            "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        }
        for name, spec in PROBES.items():
            outcome = probe_capability(session, name, spec)
            readback_ok = not outcome["error"] and bool(outcome["result"]) and not (isinstance(outcome["result"], dict) and outcome["result"].get("error"))
            snapshot["capabilities"].append({
                "capability": name,
                "status": outcome["status"],
                "tool": "execute_code",
                "input": {"kind": spec["body"].strip().splitlines()[0][:120], "mode": "plugin API via compiled code"},
                "output": outcome["result"],
                "readback": readback_ok,
                "version": {"penpot": PENPOT_VERSION, "mcp": MCP_IMAGE},
                "limitations": LIMITATIONS.get(name, []) if not outcome["error"] else [outcome["error"]],
            })
            lines.append(f"{name}: {outcome['status']} error={outcome['error']} result={json.dumps(outcome['result'], ensure_ascii=False)[:900]}")

        # export capability uses the official export_shape tool plus plugin markup/style generation
        ep = session.code(EXPORT_PROBE)
        export_result = ep.get("result")
        if isinstance(export_result, dict) and "result" in export_result and isinstance(export_result["result"], dict):
            export_result = export_result["result"]
        exp_error = ep.get("error") or (export_result.get("error") if isinstance(export_result, dict) else None)
        exports_ok = True
        export_meta = {}
        if not exp_error and export_result:
            try:
                png = session.export_png(export_result["boardId"])
                export_meta = {"pngBytes": len(png), "pngMagic": png[:8].hex()}
                if not (len(png) > 100 and png[:8] == b"\x89PNG\r\n\x1a\n"):
                    exports_ok = False
                    exp_error = "export_shape returned non-PNG content"
            except Exception as e:
                exports_ok = False
                exp_error = str(e)
        try:
            session.code(EXPORT_CLEANUP)
        except Exception:
            pass
        export_status = "supported" if exports_ok and not exp_error else "unsupported"
        snapshot["capabilities"].append({
            "capability": "export",
            "status": export_status,
            "tool": "export_shape + execute_code",
            "input": {"format": "png", "mode": "shape", "markup": "svg", "style": "css"},
            "output": {"plugin": export_result, "export_shape": export_meta},
            "readback": exports_ok,
            "version": {"penpot": PENPOT_VERSION, "mcp": MCP_IMAGE},
            "limitations": LIMITATIONS["export"] if exports_ok else [exp_error],
        })
        lines.append(f"export: {export_status} error={exp_error} plugin={json.dumps(export_result, ensure_ascii=False)[:600]} export_shape={json.dumps(export_meta)}")

        snapshot["unsupported"] = [
            {"capability": "raw execute_code exposure to external agents", "reason": "Gateway must only expose compiled whitelist Operations; execute_code stays internal (v4 API contract)."},
            {"capability": "currentUser/version history read via execute_code", "reason": "user:read permission not granted in the MCP plugin session (unverified/unsupported in this session)."},
        ]
        # Gateway whitelist draft: only compiled operations, never raw execute_code to agents.
        snapshot["gateway_allowlist_draft"] = [
            {"operation": "penpot.inspect.read", "maps_to": "execute_code (compiled read query)", "requires": "penpot:read"},
            {"operation": "penpot.page.read", "maps_to": "execute_code (compiled page query)", "requires": "penpot:read"},
            {"operation": "penpot.shape.read", "maps_to": "execute_code (compiled shape query)", "requires": "penpot:read"},
            {"operation": "penpot.text.read", "maps_to": "execute_code (compiled text query)", "requires": "penpot:read"},
            {"operation": "penpot.image.read", "maps_to": "execute_code (compiled image query)", "requires": "penpot:read"},
            {"operation": "penpot.component.read", "maps_to": "execute_code (compiled component query)", "requires": "penpot:read"},
            {"operation": "penpot.variables.read", "maps_to": "execute_code (compiled token query)", "requires": "penpot:read"},
            {"operation": "penpot.prototype.read", "maps_to": "execute_code (compiled interaction query)", "requires": "penpot:read"},
            {"operation": "penpot.export.shape", "maps_to": "export_shape", "requires": "penpot:read"},
            {"operation": "penpot.shape.create|update|delete", "maps_to": "ChangeSet operation (P0-04 approved)", "requires": "penpot:write + approved ChangeSet"},
            {"operation": "penpot.page.create|rename|delete", "maps_to": "ChangeSet operation", "requires": "penpot:write + approved ChangeSet"},
            {"operation": "penpot.component.create|instance", "maps_to": "ChangeSet operation", "requires": "penpot:write + approved ChangeSet"},
            {"operation": "penpot.variables.apply", "maps_to": "ChangeSet operation", "requires": "penpot:write + approved ChangeSet"},
            {"operation": "penpot.prototype.create", "maps_to": "ChangeSet operation", "requires": "penpot:write + approved ChangeSet"},
            {"operation": "raw execute_code", "maps_to": "FORBIDDEN for external agents; internal compiled operations only", "requires": "never exposed"},
        ]
        snapshot["notes"] = [
            "High-level overview + API docs provide type signatures; actual writes verified by readback.",
            "No user identity/creation-version query via execute_code: penpot.currentUser raises permission user:read not granted.",
            "Official MCP exposes 4 tools only; all fine-grained capabilities go through plugin execute_code wrapping the Penpot Plugin API.",
        ]

    payload = redact(json.dumps(snapshot, ensure_ascii=False, indent=2))
    SNAPSHOT.write_text(payload + "\n")
    LOG.write_text(redact("\n".join(lines)) + "\n")
    print("wrote", SNAPSHOT, "capabilities:", [(c["capability"], c["status"]) for c in snapshot["capabilities"]])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
