"""Phase 0 vision observation proof: real Apple Vision OCR + policy + separation + evaluation."""
from __future__ import annotations
import argparse, hashlib, json, uuid
from dataclasses import dataclass
from pathlib import Path
from jsonschema import validate

ROOT = Path(__file__).resolve().parents[2]
SCHEMA = json.loads((Path(__file__).parent / "observation.schema.json").read_text())
DEFAULT_POLICY = {
    "can_display": False, "can_analyze_transiently": False, "can_store_metadata": False,
    "can_persist_binary": False, "can_cache": False, "can_index_text": False,
    "can_store_derived_summary": False, "can_embed": False, "can_export": False,
}

class RightsError(PermissionError):
    pass

def require_right(policy: dict, right: str) -> None:
    """Default deny; derived metadata needs both analyze and store rights."""
    p = DEFAULT_POLICY | policy
    if not p.get(right, False):
        raise RightsError(f"right denied: {right}")
    if right != "can_analyze_transiently" and not p.get("can_analyze_transiently", False):
        raise RightsError("right denied: can_analyze_transiently required for derived data")

def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()

def vision_to_pixel(region: dict, width: int, height: int) -> dict:
    """Vision normalized bottom-left -> pixel top-left."""
    x, y, w, h = (float(region[k]) for k in ("x", "y", "w", "h"))
    if not all(0.0 <= v <= 1.0 for v in (x, y, w, h)) or x + w > 1.0000001 or y + h > 1.0000001:
        raise ValueError("normalized region out of bounds")
    if width <= 0 or height <= 0:
        raise ValueError("image dimensions must be positive")
    return {"x": round(x * width, 3), "y": round((1.0 - y - h) * height, 3),
            "w": round(w * width, 3), "h": round(h * height, 3)}

def to_crop(region: dict, crop: dict) -> dict | None:
    """Translate a pixel top-left region into a crop-local region; None if outside."""
    rx0, ry0 = region["x"], region["y"]
    rx1, ry1 = rx0 + region["w"], ry0 + region["h"]
    cx0, cy0 = crop["x"], crop["y"]
    cx1, cy1 = cx0 + crop["w"], cy0 + crop["h"]
    x0, y0, x1, y1 = max(rx0, cx0), max(ry0, cy0), min(rx1, cx1), min(ry1, cy1)
    if x1 <= x0 or y1 <= y0:
        return None
    return {"x": x0 - cx0, "y": y0 - cy0, "w": x1 - x0, "h": y1 - y0}

def make_observation(raw: dict, image_path: Path, size: tuple[int, int], policy: dict) -> dict:
    require_right(policy, "can_analyze_transiently")
    out = {
        "kind": "ExtractionObservation",
        "observation_id": "obs-" + uuid.uuid4().hex[:12],
        "image": raw["image"],
        "sha256": sha256_file(image_path),
        "model": raw["model"],
        "prompt_version": raw["prompt_version"],
        "coordinate_system": "pixel-top-left-origin",
        "confidence": round(float(raw["confidence"]), 4),
        "revision": int(raw["revision"]),
        "regions": [{"text": r["text"], "confidence": round(float(r["confidence"]), 4), **vision_to_pixel(r, *size)} for r in raw["regions"]],
        "policy": {k: bool((DEFAULT_POLICY | policy).get(k, False)) for k in ("can_analyze_transiently", "can_store_metadata")},
    }
    validate(out, SCHEMA)
    if not (DEFAULT_POLICY | policy).get("can_store_metadata"):
        raise RightsError("right denied: can_store_metadata")
    return out

@dataclass
class HumanVerificationEvent:
    event_id: str
    kind: str
    observation_id: str
    verifier_id: str
    decision: str
    note: str = ""

class ObservationStore:
    """Model path writes only ExtractionObservation; verification is a separate event."""
    def __init__(self):
        self.observations: list[dict] = []
        self.events: list[HumanVerificationEvent] = []

    def add_observation(self, obs: dict) -> None:
        if obs.get("kind") != "ExtractionObservation":
            raise ValueError("model path accepts only ExtractionObservation")
        if "verified" in obs or "verification" in obs:
            raise ValueError("model output must not claim verification")
        validate(obs, SCHEMA)
        self.observations.append(obs)

    def verify(self, observation_id: str, verifier_id: str, decision: str, note: str = "", actor_type: str = "human") -> HumanVerificationEvent:
        if actor_type != "human":
            raise PermissionError("only a human verifier may create HumanVerificationEvent")
        if decision not in ("accepted", "rejected", "needs_changes"):
            raise ValueError("invalid decision")
        if observation_id not in {o["observation_id"] for o in self.observations}:
            raise KeyError("unknown observation")
        ev = HumanVerificationEvent("evt-" + uuid.uuid4().hex[:12], "HumanVerificationEvent", observation_id, verifier_id, decision, note)
        self.events.append(ev)
        return ev

def norm(text: str) -> str:
    return " ".join(text.casefold().split())

def iou(a: dict, b: dict) -> float:
    ax0, ay0, ax1, ay1 = a["x"], a["y"], a["x"] + a["w"], a["y"] + a["h"]
    bx0, by0, bx1, by1 = b["x"], b["y"], b["x"] + b["w"], b["y"] + b["h"]
    ix0, iy0, ix1, iy1 = max(ax0, bx0), max(ay0, by0), min(ax1, bx1), min(ay1, by1)
    inter = max(0.0, ix1 - ix0) * max(0.0, iy1 - iy0)
    union = a["w"] * a["h"] + b["w"] * b["h"] - inter
    return inter / union if union > 0 else 0.0

def evaluate(obs: dict, annotations: list[dict]) -> dict:
    """Text-level precision/recall; each match also needs bbox IoU >= 0.05."""
    used = set(); tp = 0; details = []
    for ann in annotations:
        match = None
        for i, reg in enumerate(obs["regions"]):
            if i in used:
                continue
            if norm(reg["text"]) == norm(ann["text"]):
                score = iou(reg, ann["bbox"])
                if score >= 0.05:
                    match = (i, score); break
        if match:
            used.add(match[0]); tp += 1
            details.append({"expected": ann["text"], "matched": obs["regions"][match[0]]["text"], "iou": round(match[1], 3)})
        else:
            details.append({"expected": ann["text"], "matched": None})
    fp = len(obs["regions"]) - len(used)
    fn = len(annotations) - tp
    precision = tp / (tp + fp) if tp + fp else 0.0
    recall = tp / (tp + fn) if tp + fn else 0.0
    return {"tp": tp, "fp": fp, "fn": fn, "precision": round(precision, 4), "recall": round(recall, 4), "details": details}

def image_size(path: Path) -> tuple[int, int]:
    # PNG IHDR width/height at bytes 16..24 (fixtures are generated PNGs).
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    return int.from_bytes(data[16:20], "big"), int.from_bytes(data[20:24], "big")

def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dataset", default=str(ROOT / "tests/fixtures/vision/dataset.json"))
    ap.add_argument("--raw-dir", required=True, help="directory of raw OCR JSON files (one per image)")
    ap.add_argument("--out-dir", required=True)
    args = ap.parse_args()
    dataset = json.loads(Path(args.dataset).read_text())
    out = Path(args.out_dir); out.mkdir(parents=True, exist_ok=True)
    summary = {"dataset": "vision-ui-synthetic-v1", "dataset_version": dataset["dataset_version"], "samples": [], "totals": {"tp": 0, "fp": 0, "fn": 0}}
    for sample in dataset["samples"]:
        image = ROOT / sample["image"]
        if sha256_file(image) != sample["sha256"]:
            raise SystemExit(f"dataset hash mismatch: {sample['id']}")
        raw = json.loads((Path(args.raw_dir) / f"{sample['id']}.json").read_text())
        obs = make_observation(raw, image, image_size(image), sample["authorization"]["rights"])
        store = ObservationStore(); store.add_observation(obs)
        ev = store.verify(obs["observation_id"], "fixture-reviewer", "accepted", "self-authored synthetic fixture review")
        metrics = evaluate(obs, sample["annotations"])
        for k in summary["totals"]:
            summary["totals"][k] += metrics[k]
        summary["samples"].append({"id": sample["id"], "observation": obs, "metrics": metrics, "verification_event": ev.__dict__})
        (out / f"{sample['id']}.observation.json").write_text(json.dumps(obs, indent=2, sort_keys=True))
    t = summary["totals"]
    summary["precision"] = round(t["tp"] / (t["tp"] + t["fp"]), 4) if t["tp"] + t["fp"] else 0.0
    summary["recall"] = round(t["tp"] / (t["tp"] + t["fn"]), 4) if t["tp"] + t["fn"] else 0.0
    summary["sample_size"] = {"images": len(dataset["samples"]), "annotations": t["tp"] + t["fn"]}
    summary["limitations"] = ["Synthetic clean UI screenshots only; no real user data.", "Apple Vision on one macOS version; small sample; no cross-model comparison.", "Text-line exact match with loose bbox IoU; not a full OCR benchmark."]
    (out / "evaluation-summary.json").write_text(json.dumps(summary, indent=2, sort_keys=True, ensure_ascii=False))
    print(json.dumps({k: summary[k] for k in ("dataset_version", "precision", "recall", "sample_size", "totals", "limitations")}, ensure_ascii=False, indent=2))

if __name__ == "__main__":
    main()
