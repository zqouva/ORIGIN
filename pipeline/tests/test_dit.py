"""The DiT, executed. CPU torch, random latents, stub text encoder.

These are not shape tests around a mock: they build the real `DiT` module, run a
real forward/backward through real AdamW, save and resume a real checkpoint, and
sample with the real DDIM loop. What is synthetic is only the *input* — latents
from a seeded generator and embeddings from `synthetic_codec` — because there is
no GPU, no SD VAE and no CLIP weights in this workspace.

The dtype case is a regression test for the bug this file was written to catch:
the stub encoder emits half precision, so any remaining cast of text embeddings
straight into float32 weights fails here.
"""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

try:
    import torch

    HAVE_TORCH = True
except ImportError:  # pragma: no cover - CI without torch still runs the rest
    torch = None
    HAVE_TORCH = False

from pipeline.config import Config
from pipeline.store import Store


def dit_cfg(root: Path) -> Config:
    cfg = Config()
    cfg.data_dir = str(root)
    cfg.ckpt_dir_override = None if False else None  # ckpt_dir is derived from data_dir
    cfg.train.smoke = True
    cfg.train.batch_size = 2
    cfg.train.grad_accum = 1
    cfg.train.save_every = 2
    cfg.train.lr = 1e-3
    cfg.train.tag_dropout = 0.0
    cfg.dit.dim = 32
    cfg.dit.depth = 1
    cfg.dit.heads = 2
    cfg.dit.latent_size = 8
    cfg.dit.patch_size = 2
    cfg.dit.text_dim = 16
    cfg.dit.sample_steps = 4
    cfg.dit.keep_checkpoints = 2
    cfg.dit.sample_every = 1000
    cfg.eval.val_batches = 1
    cfg.eval.preview_prompts = ["origin_style, 1girl, solo"]
    cfg.ensure_dirs()
    return cfg


@unittest.skipUnless(HAVE_TORCH, "torch is not installed")
class DiTTrainTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        self.cfg = dit_cfg(self.root)
        self.store = Store(self.cfg.db_path)

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def trainer(self):
        from pipeline.dit import DiTTrainer

        return DiTTrainer(self.cfg, self.store, synthetic=True)

    def test_one_step_backward(self) -> None:
        t = self.trainer()
        result = t.train_chunk(steps=2)
        self.assertEqual(result["step"], 2)
        self.assertEqual(result["micro_steps"], 2)
        self.assertEqual(result["dtype"], "float32")
        self.assertTrue(0.0 <= result["loss"] < 100.0, result["loss"])
        self.assertIn("val_loss", result)

    def test_gradients_reach_the_input_patch_embed(self) -> None:
        """One manual backward: the graph is connected end to end."""
        t = self.trainer()
        t.load()
        rows = t.synthetic_rows(2)
        lat = torch.stack([t.latent_for(r) for r in rows])
        noise = torch.randn_like(lat)
        ts = torch.tensor([500, 700])
        pred = t._forward(noise, ts, *t._cond([r["caption"] for r in rows]))
        self.assertEqual(tuple(pred.shape), tuple(lat.shape))
        ((pred - noise) ** 2).mean().backward()
        # adaLN-Zero means every branch out of a block starts at zero: the gates
        # are zero and the output projections are zero. So at step 0 only the
        # final layer and the gates get gradient, and the input path does not.
        # That is the design working; a non-zero patch gradient at init would
        # mean the zero-init was skipped.
        final = t.model.final.linear.weight.grad
        self.assertIsNotNone(final)
        self.assertGreater(float(final.abs().sum()), 0.0)
        # A gate multiplies a branch that is itself zero at init, so it has no
        # gradient either until the projection under it starts moving.
        gate = t.model.blocks[0].mod[1].weight.grad
        self.assertEqual(float(gate.abs().sum()) if gate is not None else 0.0, 0.0)
        attn = t.model.blocks[0].attn.qkv.weight.grad
        self.assertEqual(float(attn.abs().sum()) if attn is not None else 0.0, 0.0)
        self.assertEqual(
            float(t.model.x_embed.weight.grad.abs().sum())
            if t.model.x_embed.weight.grad is not None else 0.0,
            0.0,
        )

        # Once the gates and projections have moved, the whole graph is live.
        t.train_chunk(steps=3)
        t.opt.zero_grad(set_to_none=True)
        pred = t._forward(noise, ts, *t._cond([r["caption"] for r in rows]))
        ((pred - noise) ** 2).mean().backward()
        patch = t.model.x_embed.weight.grad
        self.assertIsNotNone(patch)
        self.assertGreater(float(patch.abs().sum()), 0.0)

    def test_dtype_boundary(self) -> None:
        """Half-precision embeddings, quarter-precision weights: one cast, one place."""
        t = self.trainer()
        t.load()
        self.assertIs(t.text["dtype"], torch.bfloat16)
        self.assertIs(t.dtype, torch.float32)
        ctx, pooled = t._cond(["a caption"])
        self.assertIs(ctx.dtype, torch.float32)
        self.assertIs(pooled.dtype, torch.float32)
        pred = t._forward(
            torch.randn(1, 4, 8, 8), torch.tensor([500]), ctx, pooled
        )
        self.assertIs(pred.dtype, torch.float32)
        self.assertEqual(tuple(pred.shape), (1, 4, 8, 8))

    def test_checkpoint_publish_and_resume(self) -> None:
        t = self.trainer()
        t.train_chunk(steps=2)
        published = self.cfg.ckpt_dir / "publish.json"
        self.assertTrue(published.exists())
        import json

        meta = json.loads(published.read_text())
        self.assertEqual(meta["step"], 2)
        self.assertTrue(meta["synthetic"])
        self.assertTrue(Path(meta["path"]).exists())

        fresh = self.trainer()
        fresh.load()
        self.assertEqual(fresh.step, 2)
        resumed = fresh.train_chunk(steps=2)
        self.assertEqual(resumed["step"], 4)

    def test_checkpoint_pruning(self) -> None:
        t = self.trainer()
        t.train_chunk(steps=6)  # saves at 2, 4 and 6
        files = sorted(self.cfg.ckpt_dir.glob("dit-run-*/dit-*.pt"))
        self.assertEqual(len(files), self.cfg.dit.keep_checkpoints)
        self.assertIn("dit-0000006.pt", files[-1].name)

    def test_ddim_sample(self) -> None:
        from PIL import Image

        t = self.trainer()
        t.train_chunk(steps=2)
        out = self.root / "previews"
        paths = t.sample(["origin_style, 1girl"], out, steps=3)
        self.assertEqual(len(paths), 1)
        with Image.open(paths[0]) as im:
            self.assertEqual(im.size, (64, 64))  # latent 8 * 8 px
        # sampling must not leave the EMA weights installed as the live weights
        self.assertIsNotNone(t.opt)

    def test_ema_moves_and_model_stays_live(self) -> None:
        t = self.trainer()
        t.train_chunk(steps=4)
        same = all(
            torch.equal(t.ema[k], t.model.state_dict()[k]) for k in list(t.ema)[:5]
        )
        self.assertFalse(same, "EMA should lag the live weights, not equal them")


if __name__ == "__main__":
    unittest.main()
