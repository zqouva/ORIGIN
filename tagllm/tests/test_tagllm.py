"""Tests for tagllm. Pure stdlib `unittest`, no pytest needed.

The torch-dependent tests skip when torch is absent so `python -m unittest`
works on a bare box, which is where most of this code runs.
"""

from __future__ import annotations

import random
import unittest

import numpy as np

from tagllm import corpus
from tagllm.ablation import build_world, run_arm
from tagllm.algebra import ExpressionError, closure, compress, expand
from tagllm.evaluate import expression_validity, hidden_recall, set_scores
from tagllm.graph import TagGraph, SparsePrior
from tagllm.prtd import residual_weights

try:
    import torch

    HAVE_TORCH = True
except ImportError:  # pragma: no cover
    HAVE_TORCH = False


class TestAlgebra(unittest.TestCase):
    def test_expand_basic(self):
        s = expand("1girl & long_hair & !glasses")
        self.assertEqual(s.positive, {"1girl", "long_hair"})
        self.assertEqual(s.negative, {"glasses"})

    def test_expand_group(self):
        s = expand("1girl & (long_hair | twin_tails)")
        self.assertEqual(s.positive, {"1girl", "long_hair", "twin_tails"})

    def test_expand_rejects_garbage(self):
        with self.assertRaises(ExpressionError):
            expand("1girl & & long_hair")
        with self.assertRaises(ExpressionError):
            expand("(1girl & long_hair")

    def test_round_trip(self):
        tags = {"1girl", "long_hair", "blue_eyes", "smile", "night"}
        comp = compress(tags)
        self.assertEqual(set(expand(comp.text).positive), tags)

    def test_compression_drops_implied_and_closure_restores(self):
        entails = {"1girl": {"solo": 0.99, "eyelashes": 0.97}}
        tags = {"1girl", "solo", "eyelashes", "night"}
        comp = compress(tags, entails=entails, threshold=0.98)
        self.assertIn("solo", comp.derived)
        self.assertEqual(closure(expand(comp.text).positive, entails, 0.98), tags)

    def test_never_loses_a_tag(self):
        # A cycle must not let every member of it be dropped.
        entails = {"a": {"b": 0.999}, "b": {"a": 0.999}}
        comp = compress({"a", "b", "c"}, entails=entails, threshold=0.99)
        self.assertEqual(closure(expand(comp.text).positive, entails, 0.99), {"a", "b", "c"})

    def test_groups_render_as_alternatives(self):
        comp = compress({"1girl", "long_hair", "twin_tails"},
                        groups={"length": ["long_hair", "twin_tails", "short_hair"]})
        self.assertIn("(long_hair | twin_tails)", comp.text)

    def test_expression_validity_metric(self):
        m = expression_validity(["1girl", "smile", "night"])
        self.assertEqual(m["valid"], 1.0)


class TestGraph(unittest.TestCase):
    def setUp(self):
        self.names = ["1girl", "solo", "long_hair", "city", "night"]
        i = {n: k for k, n in enumerate(self.names)}
        docs = [[i["1girl"], i["solo"], i["long_hair"]] for _ in range(80)]
        docs += [[i["city"], i["night"]] for _ in range(20)]
        self.docs = docs
        self.graph = TagGraph.fit(docs, self.names)

    def test_marginal_and_prior(self):
        i = self.graph.index
        prior = self.graph.prior([i["1girl"]])
        # A tag that always comes with 1girl must beat one that never does.
        self.assertGreater(prior[i["solo"]], prior[i["city"]])

    def test_no_visible_is_just_the_marginal(self):
        prior = self.graph.prior([])
        np.testing.assert_allclose(prior, self.graph.base_logit, atol=1e-6)

    def test_residual_orders_documents(self):
        i = self.graph.index
        res = self.graph.residual([[i["1girl"], i["solo"], i["long_hair"]],
                                   [i["city"], i["night"], i["long_hair"]]])
        self.assertEqual(res.shape, (2,))
        self.assertGreater(res[1], -1.0)

    def test_sparse_prior_is_close_to_dense(self):
        dense = self.graph.prior([0])
        sp = self.graph.sparse(k=4)
        self.assertIsInstance(sp, SparsePrior)
        np.testing.assert_allclose(sp.prior([0]), dense, atol=0.75)


class TestCorpus(unittest.TestCase):
    def test_prompt_hides_most_tags(self):
        post = corpus.Post(tags=["1girl", "long_hair", "blue_eyes", "smile", "night",
                                 "rain", "city", "highres", "rating:s"])
        pair = corpus.build_pairs([post], reveal=0.3, seed=1)[0]
        self.assertNotIn("highres", pair.tags)
        # rating is a real target but never a prompt clause: the user does not
        # type it, so the model has to infer it from the scene.
        self.assertIn("rating:s", pair.tags)
        self.assertNotIn("rating:s", pair.revealed)
        self.assertNotIn("rating", pair.prompt)
        self.assertTrue(set(pair.revealed) < set(pair.tags))
        self.assertEqual(len(pair.hidden), len(pair.tags) - len(pair.revealed))
        self.assertNotIn("_", pair.prompt)

    def test_vocab_is_ordered_by_count(self):
        posts = [corpus.Post(tags=["a", "b"]), corpus.Post(tags=["a"])]
        self.assertEqual(corpus.build_vocab(posts, min_count=1)[0], "a")

    def test_encode_documents_dedupes(self):
        posts = [corpus.Post(tags=["a", "a", "b", "c"])]
        docs = corpus.encode_documents(posts, ["a", "b", "c"], min_tags=1)
        self.assertEqual(len(docs[0]), 3)

    def test_fixtures_parse(self):
        posts = list(corpus.read_tag_lines("pipeline/fixtures/fixture-00.txt"))
        self.assertGreater(len(posts[0].tags), 3)


class TestMetrics(unittest.TestCase):
    def test_set_scores(self):
        self.assertEqual(set_scores(["a", "b"], ["a", "b"])["f1"], 1.0)
        self.assertEqual(set_scores([], ["a"])["f1"], 0.0)

    def test_hidden_recall_ignores_revealed(self):
        m = hidden_recall(["a", "b"], ["a", "b", "c"], ["a"])
        self.assertEqual(m["hidden_n"], 2)
        self.assertEqual(m["hidden_recall"], 0.5)


class TestPRTD(unittest.TestCase):
    def test_weights_are_bounded_and_mean_preserving(self):
        p = np.array([0.0, 0.5, 0.95, 0.99])
        w = residual_weights(p, weight_scale=1.0)
        # Mean-preserving, and monotone: the tag the prior already expected
        # gets less weight than the one it did not.
        self.assertTrue(np.all(w > 0))
        self.assertAlmostEqual(float(w.mean()), 1.0, places=5)
        self.assertGreater(w[0], w[-1])
        self.assertLess(float(w.max() / w.min()), 3.0)

    def test_prior_gives_a_head_start(self):
        world = build_world(seed=0, n_docs=1500)
        without = run_arm(world, "bce", seed=0, steps=1, eval_every=1)
        with_prior = run_arm(world, "prior", seed=0, steps=1, eval_every=1)
        self.assertGreater(with_prior["best_f1"], without["best_f1"])


@unittest.skipUnless(HAVE_TORCH, "torch not installed")
class TestModel(unittest.TestCase):
    def test_forward_and_loss(self):
        from tagllm.model import ModelConfig, TagDecoder, hash_prompt, BOS, EOS

        cfg = ModelConfig(vocab_size=64, prompt_vocab=256, d_model=32, n_layer=2,
                          n_head=2, max_tags=8, dropout=0.0)
        model = TagDecoder(cfg)
        prompt = torch.as_tensor([hash_prompt("a girl in the rain", 256, 8)])
        tags = torch.as_tensor([[BOS, 5, 9, 11, EOS, 0, 0, 0]])
        prior = torch.zeros(1, 64)
        logits = model(prompt, tags[:, :-1], prior)
        self.assertEqual(tuple(logits.shape), (1, 7, 64))
        loss = torch.nn.functional.cross_entropy(
            logits.reshape(-1, 64), tags[:, 1:].reshape(-1), ignore_index=0)
        loss.backward()
        self.assertTrue(torch.isfinite(loss))

    def test_prior_moves_the_logits(self):
        from tagllm.model import ModelConfig, TagDecoder

        cfg = ModelConfig(vocab_size=32, prompt_vocab=64, d_model=16, n_layer=1,
                          n_head=2, max_tags=4, dropout=0.0)
        model = TagDecoder(cfg)
        prompt = torch.ones(1, 3, dtype=torch.long)
        tags = torch.ones(1, 2, dtype=torch.long)
        base = model(prompt, tags, None)
        biased = model(prompt, tags, torch.full((1, 32), 3.0))
        self.assertGreater(float((biased - base).abs().max()), 1.0)


if __name__ == "__main__":
    unittest.main()
