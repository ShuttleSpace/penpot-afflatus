from __future__ import annotations
import copy, json, unittest
from pathlib import Path
from jsonschema import ValidationError
from vision_proto import (DEFAULT_POLICY, HumanVerificationEvent, ObservationStore, RightsError, evaluate,
                          iou, make_observation, require_right, to_crop, vision_to_pixel)

FIX = Path(__file__).resolve().parents[2] / "tests/fixtures/vision"

class T(unittest.TestCase):
    def raw(self):
        return {"image":"ui-sample-01.png","model":"apple-vision-test","prompt_version":"none","coordinate_system":"vision-normalized-bottom-left","confidence":0.9,"revision":3,"regions":[{"text":"Design Intelligence","confidence":0.95,"x":0.05,"y":0.88,"w":0.4,"h":0.06}]}

    def test_schema_validation(self):
        ds = json.loads((FIX/"dataset.json").read_text())
        self.assertEqual(ds["dataset_version"], "v1")
        self.assertEqual(len(ds["samples"]), 3)
        obs = make_observation(self.raw(), FIX/"images/ui-sample-01.png", (800,600), {"can_analyze_transiently":True,"can_store_metadata":True})
        self.assertEqual(obs["kind"], "ExtractionObservation")
        bad = copy.deepcopy(obs); bad["kind"] = "HumanVerificationEvent"
        store = ObservationStore()
        with self.assertRaises(ValueError): store.add_observation(bad)
        bad2 = copy.deepcopy(obs); bad2["regions"][0]["confidence"] = 2
        with self.assertRaises(ValidationError): ObservationStore().add_observation(bad2)

    def test_coordinate_conversion(self):
        p = vision_to_pixel({"x":0.1,"y":0.2,"w":0.3,"h":0.4}, 1000, 500)
        self.assertEqual(p, {"x":100.0,"y":200.0,"w":300.0,"h":200.0})
        with self.assertRaises(ValueError): vision_to_pixel({"x":0.9,"y":0,"w":0.2,"h":0.1}, 10, 10)
        with self.assertRaises(ValueError): vision_to_pixel({"x":0,"y":0,"w":1,"h":1}, 0, 10)
        crop = {"x":150,"y":250,"w":200,"h":100}
        self.assertEqual(to_crop(p, crop), {"x":0,"y":0,"w":200,"h":100})
        self.assertIsNone(to_crop({"x":0,"y":0,"w":10,"h":10}, crop))

    def test_annotated_evaluation(self):
        ds = json.loads((FIX/"dataset.json").read_text())
        s = ds["samples"][0]
        anns = s["annotations"]
        obs = {"regions": [{"text": a["text"], "x": a["bbox"]["x"], "y": a["bbox"]["y"], "w": a["bbox"]["w"], "h": a["bbox"]["h"], "confidence": .9} for a in anns]}
        m = evaluate(obs, anns)
        self.assertEqual((m["tp"], m["fp"], m["fn"]), (len(anns), 0, 0))
        self.assertGreater(iou(anns[0]["bbox"], anns[0]["bbox"]), 0.99)
        m2 = evaluate({"regions": obs["regions"][:-1]}, anns)
        self.assertEqual(m2["fn"], 1); self.assertLess(m2["recall"], 1)

    def test_rights_policy_and_separation(self):
        with self.assertRaises(RightsError): require_right({}, "can_analyze_transiently")
        with self.assertRaises(RightsError): require_right({"can_analyze_transiently":True}, "can_store_metadata")
        with self.assertRaises(RightsError): require_right({"can_store_metadata":True}, "can_store_metadata")
        obs = make_observation(self.raw(), FIX/"images/ui-sample-01.png", (800,600), {"can_analyze_transiently":True,"can_store_metadata":True})
        store = ObservationStore(); store.add_observation(obs)
        with self.assertRaises(PermissionError): store.verify(obs["observation_id"], "model", "accepted", actor_type="model")
        ev = store.verify(obs["observation_id"], "human-1", "accepted", "checked")
        self.assertIsInstance(ev, HumanVerificationEvent)
        self.assertEqual(obs["kind"], "ExtractionObservation")
        self.assertNotIn("verified", obs)

if __name__ == "__main__": unittest.main(verbosity=2)
