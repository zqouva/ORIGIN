"""Tests for the parts that do not need a GPU.

    ./.venv/bin/python -m unittest discover -s pipeline/tests -t . -v

The trainer is exercised through `build_plan` and the checkpoint pointer, which
is the half of it that decides what to run. The step loop needs torch and a
model and is not covered here; that is stated plainly rather than mocked into a
green tick.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from pipeline import acquire as acquire_mod
from pipeline import captions, config, policy, preprocess, trainer
from pipeline.local_source import import_tree
from pipeline.store import Store


def temp_cfg(tmp: Path) -> config.Config:
    cfg = config.Config()
    cfg.data_dir = str(tmp / "data")
    cfg.policy.licenses_file = str(tmp / "licenses.json")
    cfg.ensure_dirs()
    policy.write_default(cfg.licenses_path)
    return cfg


POST = {
    "id": 1,
    "md5": "abc",
    "rating": "general",
    "score": 10,
    "source": "https://example.test/x",
    "file_ext": "png",
    "file_size": 1024,
    "image_width": 900,
    "image_height": 700,
    "tag_string_general": "1girl solo smile",
    "tag_string_artist": "some_artist",
    "tag_string_character": "shiki",
    "tag_string_copyright": "tsukihime",
    "created_at": "2026-01-01",
    "updated_at": "2026-01-01",
    "is_deleted": 0,
    "is_banned": 0,
    "is_flagged": 0,
    "is_pending": 0,
    "file_url": "https://example.test/x.png",
}


class PolicyTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg = temp_cfg(Path(self.tmp.name))
        # These cases are about grants, so they run in the mode where a grant is
        # required. Open mode is covered in test_sources.py.
        self.cfg.policy.mode = "granted"
        self.policy = policy.LicensePolicy(self.cfg.policy, self.cfg.licenses_path)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_default_is_deny(self) -> None:
        decision = self.policy.evaluate(POST)
        self.assertFalse(decision.eligible)
        self.assertEqual(decision.reason, "no_licence_grant")

    def test_tag_grant_allows(self) -> None:
        post = dict(POST, tag_string_general="1girl public_domain")
        decision = self.policy.evaluate(post)
        self.assertTrue(decision.eligible, decision.reason)
        self.assertEqual(decision.license, "public-domain")

    def test_artist_grant_is_per_artist(self) -> None:
        self.policy.grants.append(
            policy.Grant(kind="artist", match="some_artist", license="cc-by-4.0",
                         evidence="https://artist.test/licence")
        )
        self.assertTrue(self.policy.evaluate(POST).eligible)
        other = dict(POST, tag_string_artist="someone_else")
        self.assertFalse(self.policy.evaluate(other).eligible)

    def test_rating_is_a_hard_block_even_with_a_grant(self) -> None:
        self.policy.grants.append(
            policy.Grant(kind="artist", match="some_artist", license="x", evidence="y")
        )
        for rating in ("explicit", "questionable"):
            decision = self.policy.evaluate(dict(POST, rating=rating))
            self.assertFalse(decision.eligible)
            self.assertTrue(decision.reason.startswith("rating:"))

    def test_blocked_tag_wins_over_grant(self) -> None:
        self.policy.grants.append(
            policy.Grant(kind="artist", match="some_artist", license="x", evidence="y")
        )
        post = dict(POST, tag_string_general="1girl watermark")
        self.assertEqual(self.policy.evaluate(post).reason, "blocked_tag:watermark")

    def test_deleted_and_small_are_refused(self) -> None:
        self.policy.grants.append(
            policy.Grant(kind="artist", match="some_artist", license="x", evidence="y")
        )
        self.assertEqual(self.policy.evaluate(dict(POST, is_deleted=1)).reason, "deleted")
        self.assertTrue(self.policy.evaluate(dict(POST, image_width=200)).reason.startswith("small:"))


class BucketTest(unittest.TestCase):
    def test_bucket_keeps_aspect_and_budget(self) -> None:
        cfg = config.Config()
        for w, h in [(900, 700), (1920, 1080), (800, 1200), (1024, 1024), (600, 600)]:
            bw, bh = cfg.bucket(w, h)
            self.assertLessEqual(bw * bh, cfg.preprocess.max_pixels)
            self.assertLessEqual(max(bw, bh), cfg.preprocess.max_side)
            self.assertEqual(bw % 64, 0)
            self.assertEqual(bh % 64, 0)
            self.assertAlmostEqual(bw / bh, w / h, delta=0.18)

    def test_bucket_is_stable(self) -> None:
        cfg = config.Config()
        self.assertEqual(cfg.bucket(1000, 800), cfg.bucket(1000, 800))


class CaptionTest(unittest.TestCase):
    def test_caption_shape(self) -> None:
        cfg = config.Config()
        caption = captions.build_caption(POST, cfg.preprocess)
        self.assertTrue(caption.startswith(cfg.preprocess.trigger))
        self.assertIn("1girl", caption)
        self.assertIn("by some artist", caption)
        self.assertIn("from tsukihime", caption)
        # tags are prose for the text encoder: underscores are gone, the trigger
        # token keeps its own name because the adapter is called by it
        self.assertNotIn("some_artist", caption)
        self.assertNotIn("tsukihime_", caption)

    def test_file_tags_are_dropped(self) -> None:
        cfg = config.Config()
        post = dict(POST, tag_string_general="1girl highres absurdres commentary")
        caption = captions.build_caption(post, cfg.preprocess)
        for junk in ("highres", "absurdres", "commentary"):
            self.assertNotIn(junk, caption)

    def test_hash_tracks_caption(self) -> None:
        cfg = config.Config()
        a = captions.caption_hash(captions.build_caption(POST, cfg.preprocess))
        b = captions.caption_hash(captions.build_caption(POST, cfg.preprocess))
        self.assertEqual(a, b)


class StoreTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg = temp_cfg(Path(self.tmp.name))
        self.store = Store(self.cfg.db_path)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_cursor_roundtrip(self) -> None:
        self.assertIsNone(self.store.cursor_get("posts_before"))
        self.store.cursor_set("posts_before", 1234)
        self.assertEqual(self.store.cursor_get("posts_before"), "1234")

    def test_upsert_is_idempotent_and_keeps_status(self) -> None:
        self.cfg.policy.mode = "granted"
        p = policy.LicensePolicy(self.cfg.policy, self.cfg.licenses_path)
        new, eligible = acquire_mod.upsert_posts(self.store, [POST], p)
        self.assertEqual((new, eligible), (1, 0))
        self.store.execute("UPDATE posts SET status='stored' WHERE id=1")
        new, _ = acquire_mod.upsert_posts(self.store, [POST], p)
        self.assertEqual(new, 0)
        self.assertEqual(self.store.one("SELECT status FROM posts WHERE id=1")["status"], "stored")


class FakeClient:
    """A Danbooru client that returns one page and one image."""

    def __init__(self, posts, payload=b"\x89PNG\r\n\x1a\n" + b"0" * 64):
        self.posts = posts
        self.payload = payload
        self.downloads = 0

    def iter_posts(self, cursor=None, direction="before", max_pages=0, tags=None, on_page=None):
        from pipeline.danbooru import Page

        ids = [p["id"] for p in self.posts]
        yield Page(posts=self.posts, oldest_id=min(ids), newest_id=max(ids),
                   rate_header=None, elapsed=0.0)

    def download(self, url, max_bytes):
        self.downloads += 1
        return self.payload


class AcquireTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg = temp_cfg(Path(self.tmp.name))
        self.store = Store(self.cfg.db_path)
        self.cfg.policy.mode = "granted"
        self.policy = policy.LicensePolicy(self.cfg.policy, self.cfg.licenses_path)
        self.policy.grants.append(
            policy.Grant(kind="artist", match="some_artist", license="cc-by-4.0",
                         evidence="https://artist.test/licence")
        )

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_downloads_only_eligible_and_dedupes(self) -> None:
        second = dict(POST, id=2, md5="def")
        excluded = dict(POST, id=3, tag_string_artist="other_artist")
        client = FakeClient([POST, second, excluded])
        stats = acquire_mod.run(self.cfg, self.store, client, self.policy, max_pages=1)
        self.assertEqual(stats.seen, 3)
        self.assertEqual(stats.stored, 1)
        self.assertEqual(stats.duplicates, 1)  # identical bytes -> one file
        self.assertEqual(stats.failed, 0)
        self.assertEqual(self.store.scalar("SELECT COUNT(*) FROM files"), 1)
        self.assertEqual(self.store.scalar("SELECT COUNT(*) FROM manifest"), 1)
        self.assertEqual(self.store.cursor_get("posts_before"), "1")

    def test_manifest_carries_the_grant(self) -> None:
        acquire_mod.run(self.cfg, self.store, FakeClient([POST]), self.policy, max_pages=1)
        row = self.store.one("SELECT * FROM manifest")
        self.assertEqual(row["license"], "cc-by-4.0")
        self.assertEqual(row["evidence"], "https://artist.test/licence")
        self.assertEqual(row["source_url"], "https://danbooru.donmai.us/posts/1")


class PreprocessTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.cfg = temp_cfg(Path(self.tmp.name))
        self.store = Store(self.cfg.db_path)
        self.fixtures = Path(self.tmp.name) / "fixtures"
        self.fixtures.mkdir()
        try:
            from PIL import Image, ImageDraw
        except ImportError:  # pragma: no cover
            raise unittest.SkipTest("Pillow not installed")
        img = Image.new("RGB", (800, 640), (30, 40, 60))
        draw = ImageDraw.Draw(img)
        for i in range(40):
            draw.rectangle([i * 18, 0, i * 18 + 9, 640], fill=(40 + i * 5, 90, 160 - i * 3))
        img.save(self.fixtures / "a.png")
        (self.fixtures / "a.txt").write_text("1girl solo smile\n")

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_import_prepare_and_idempotence(self) -> None:
        res = import_tree(self.cfg, self.store, self.fixtures, "test", "fixture")
        self.assertEqual(res["added"], 1)
        stats = preprocess.run(self.cfg, self.store)
        self.assertEqual(stats.ready, 1)
        again = preprocess.run(self.cfg, self.store)
        self.assertEqual(again.considered, 0)  # nothing is processed twice
        sample = self.store.one("SELECT * FROM samples")
        self.assertTrue(Path(sample["processed_path"]).exists())
        self.assertIn("1girl", sample["caption"])
        self.assertGreater(self.store.kv_get("dataset_version", 0), 0)

    def test_plan_works_without_torch(self) -> None:
        import_tree(self.cfg, self.store, self.fixtures, "test", "fixture")
        preprocess.run(self.cfg, self.store)
        plan = trainer.build_plan(self.cfg, self.store)
        self.assertEqual(plan.samples + plan.val_samples, 1)
        self.assertGreater(plan.vram_estimate_gb, 0)
        self.assertTrue(any("torch" in n or "GPU" in n for n in plan.notes))


class LocalSourceTest(unittest.TestCase):
    def test_duplicate_import_is_counted(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg = temp_cfg(Path(tmp))
            store = Store(cfg.db_path)
            folder = Path(tmp) / "art"
            folder.mkdir()
            try:
                from PIL import Image
            except ImportError:  # pragma: no cover
                self.skipTest("Pillow not installed")
            Image.new("RGB", (640, 640), (12, 200, 90)).save(folder / "x.png")
            self.assertEqual(import_tree(cfg, store, folder, "cc0")["added"], 1)
            self.assertEqual(import_tree(cfg, store, folder, "cc0")["duplicates"], 1)


class DashboardTest(unittest.TestCase):
    def test_state_shape(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cfg = temp_cfg(Path(tmp))
            store = Store(cfg.db_path)
            from pipeline.dashboard import Dashboard

            state = Dashboard(cfg, store).state()
            for key in ("counts", "checkpoints", "buckets", "events", "steps_done"):
                self.assertIn(key, state)
            json.dumps(state)  # must be JSON-serialisable for the browser


if __name__ == "__main__":
    unittest.main()
