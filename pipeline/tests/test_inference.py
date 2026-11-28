"""The live-reload contract: what the server does with a published checkpoint.

No weights are loaded here. These cases are about the decisions around loading:
a smoke checkpoint must be refused with a clear reason, a missing path must not
crash the server, and a model swap must be noticed from the publish file alone.
The diffusion paths themselves need diffusers and a checkpoint, neither of which
exists in this workspace.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from pipeline.config import Config
from pipeline.inference import ModelServer
from pipeline.tests.test_pipeline import temp_cfg


def server(tmp: Path) -> ModelServer:
    cfg = temp_cfg(tmp)
    cfg.ensure_dirs()
    return ModelServer(cfg, None)


def write_publish(cfg: Config, payload: dict) -> None:
    path = cfg.ckpt_dir / "publish.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload))


class LiveReloadTest(unittest.TestCase):
    def test_smoke_checkpoint_is_refused_with_a_reason(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            srv = server(Path(tmp))
            cfg = temp_cfg(Path(tmp))
            write_publish(cfg, {"backend": "dit", "step": 12, "synthetic": True,
                                "path": str(Path(tmp) / "dit-0000012.pt")})
            srv.refresh()
            self.assertEqual(srv.engine(), "none")
            self.assertIsNotNone(srv.error)
            self.assertIn("smoke", srv.error.lower())
            info = srv.model_info()
            self.assertEqual(info["step"], 12)
            self.assertTrue(info["synthetic"])

    def test_missing_checkpoint_does_not_raise(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            srv = server(Path(tmp))
            cfg = temp_cfg(Path(tmp))
            write_publish(cfg, {"backend": "dit", "step": 3, "synthetic": False,
                                "path": str(Path(tmp) / "nope.pt")})
            srv.refresh()  # must not raise
            self.assertEqual(srv.engine(), "none")
            self.assertIsNotNone(srv.error)

    def test_reload_is_detected_from_the_publish_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            srv = server(Path(tmp))
            cfg = temp_cfg(Path(tmp))
            write_publish(cfg, {"backend": "dit", "step": 5, "synthetic": True,
                                "path": str(Path(tmp) / "a.pt")})
            srv.refresh()
            self.assertEqual(srv.model_info()["step"], 5)
            write_publish(cfg, {"backend": "dit", "step": 9, "synthetic": True,
                                "path": str(Path(tmp) / "b.pt")})
            srv.refresh()
            self.assertEqual(srv.model_info()["step"], 9)

    def test_no_publish_file_reports_engine_none(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            srv = server(Path(tmp))
            srv.refresh()
            self.assertEqual(srv.model_info()["engine"], "none")


if __name__ == "__main__":
    unittest.main()
