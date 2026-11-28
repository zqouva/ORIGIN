"""Tests for the Hub/webdataset source, ratings, and the audit report.

The live repos are not touched: a shard is built locally in the tar layout the
Hub mirrors use (`####/<id>.<ext>`), and a webdataset sample dict is passed
straight to the parser. What that leaves untested is the HTTP/pipe layer, which
needs the network and, for the gated repo, a token.
"""

from __future__ import annotations

import io
import json
import tarfile
import tempfile
import unittest
from pathlib import Path

from pipeline import hf_source, policy, wds_source
from pipeline.config import Config
from pipeline.policy import LicensePolicy
from pipeline.store import Store
from pipeline.tests.test_pipeline import temp_cfg


def make_shard(path: Path, entries: list[tuple[str, bytes]]) -> Path:
    with tarfile.open(path, "w") as tar:
        for name, data in entries:
            info = tarfile.TarInfo(name)
            info.size = len(data)
            tar.addfile(info, io.BytesIO(data))
    return path


class RatingTest(unittest.TestCase):
    def test_one_letter_codes_normalise(self) -> None:
        self.assertEqual(policy.normalize_rating("g"), "general")
        self.assertEqual(policy.normalize_rating("S"), "sensitive")
        self.assertEqual(policy.normalize_rating("e"), "explicit")
        self.assertEqual(policy.normalize_rating("general"), "general")
        self.assertEqual(policy.normalize_rating(None), "")

    def test_general_post_is_eligible_in_open_mode(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg = temp_cfg(Path(tmp))
            pol = LicensePolicy(cfg.policy, cfg.licenses_path)
            post = {"id": 1, "rating": "g", "file_ext": "webp", "file_size": 100,
                    "image_width": 900, "image_height": 900, "score": 5,
                    "tag_string_general": "1girl solo"}
            decision = pol.evaluate(post)
            self.assertTrue(decision.eligible, decision.reason)
            self.assertEqual(decision.license, "operator-declared")

    def test_questionable_and_explicit_stay_blocked(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg = temp_cfg(Path(tmp))
            pol = LicensePolicy(cfg.policy, cfg.licenses_path)
            for rating in ("q", "e"):
                post = {"id": 1, "rating": rating, "file_ext": "webp", "file_size": 100,
                        "image_width": 900, "image_height": 900}
                self.assertFalse(pol.evaluate(post).eligible)

    def test_granted_mode_ignores_open(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg = temp_cfg(Path(tmp))
            cfg.policy.mode = "granted"
            pol = LicensePolicy(cfg.policy, cfg.licenses_path)
            post = {"id": 1, "rating": "g", "file_ext": "webp", "file_size": 100,
                    "image_width": 900, "image_height": 900}
            self.assertFalse(pol.evaluate(post).eligible)


class MemberParseTest(unittest.TestCase):
    def test_shard_layout_names(self) -> None:
        self.assertEqual(hf_source.parse_member("0123/456789.webp"), (456789, "webp"))
        self.assertEqual(hf_source.parse_member("0007/12.jpg"), (12, "jpg"))
        self.assertIsNone(hf_source.parse_member("0123/456789.json"))
        self.assertIsNone(hf_source.parse_member("README.md"))
        self.assertIsNone(hf_source.parse_member("weird.webp"))


class TarIngestTest(unittest.TestCase):
    def test_ingest_stores_only_eligible_members(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cfg = temp_cfg(root)
            store = Store(cfg.db_path)
            pol = LicensePolicy(cfg.policy, cfg.licenses_path)
            shard = make_shard(
                root / "data-0000.tar",
                [
                    ("0000/1.webp", b"safe-bytes"),
                    ("0000/2.webp", b"explicit-bytes"),
                    ("0000/3.webp", b"deleted-bytes"),
                ],
            )
            hub = hf_source.Hub(cfg.hf)

            class Tags(hf_source.TagSource):
                def get(self, ids):
                    return {
                        1: {"rating": "g", "tag_string_general": "1girl solo", "score": 9},
                        2: {"rating": "e", "tag_string_general": "explicit"},
                        3: {"rating": "g", "is_deleted": 1},
                    }

            stats = hf_source.IngestStats()
            hf_source.ingest_shard(cfg, store, pol, shard, hub, Tags(), stats)
            self.assertEqual(stats.images, 3)
            self.assertEqual(stats.stored, 1)
            stored = store.one("SELECT * FROM posts WHERE status='stored'")
            self.assertEqual(int(stored["id"]), 1)
            self.assertEqual(stored["rating"], "general")
            self.assertEqual(stored["tag_general"], "1girl solo")
            manifest = store.one("SELECT * FROM manifest")
            self.assertIn(cfg.hf.repo, manifest["evidence"])
            self.assertEqual(store.scalar("SELECT COUNT(*) FROM files"), 1)


class SampleParseTest(unittest.TestCase):
    def test_sidecar_and_key(self) -> None:
        sample = {"__key__": "0042/6930001", "webp": b"img",
                  "json": json.dumps({"tags": ["1girl", "solo"], "score": 12, "rating": "s"}).encode()}
        meta = wds_source.sample_meta(sample)
        self.assertEqual(wds_source.sample_id(sample, meta), 6930001)
        data, ext = wds_source.sample_image(sample)
        self.assertEqual((data, ext), (b"img", "webp"))
        row = wds_source.row_from_meta(6930001, ext, len(data), meta, None)
        self.assertEqual(row["tag_string_general"], "1girl solo")
        self.assertEqual(row["rating"], "sensitive")
        self.assertEqual(row["score"], 12)
        self.assertEqual(row["tag_count"], 2)

    def test_key_fallback_without_meta(self) -> None:
        sample = {"__key__": "0099/4567", "jpg": b"x"}
        self.assertEqual(wds_source.sample_id(sample, {}), 4567)
        self.assertEqual(wds_source.sample_image(sample)[1], "jpeg")

    def test_missing_image_is_ignored(self) -> None:
        self.assertIsNone(wds_source.sample_image({"__key__": "1/2", "json": b"{}"}))


class AuditTest(unittest.TestCase):
    def test_report_shape(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg = temp_cfg(Path(tmp))
            store = Store(cfg.db_path)
            from pipeline import audit

            report = audit.run(cfg, store)
            self.assertIn("dataset", report)
            self.assertIn("training", report)
            self.assertGreater(report["training"]["dit"]["params_m"], 1)
            text = audit.render(report)
            self.assertIn("DATASET", text)
            self.assertIn("DiT", text)
            json.dumps(report)

    def test_dit_plan_scales_with_depth(self) -> None:
        from pipeline.dit import model_plan

        cfg = Config()
        shallow = model_plan(cfg)
        cfg.dit.depth *= 2
        deeper = model_plan(cfg)
        self.assertGreater(deeper["params"], shallow["params"])


if __name__ == "__main__":
    unittest.main()
