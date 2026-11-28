"""The unattended loop.

    discover -> acquire -> preprocess -> queue -> train -> evaluate -> keep best

Two rules keep it from wasting a GPU:

* a training chunk only starts when there is new data to justify it
  (`min_new_samples`) or when no adapter exists yet,
* the model is loaded once and stays loaded; a chunk boundary pauses, it does
  not reload 6 GB of weights, and the next chunk continues from the last step.

Every failure is recorded and survived: a decoder that dies on one file, an API
that returns 503 for a minute, an OOM on a batch. The loop backs off and tries
again, because the point of the thing is to run without anyone watching.
"""

from __future__ import annotations

import time
from typing import Any

from . import acquire as acquire_mod
from . import evaluate as evaluate_mod
from . import preprocess as preprocess_mod
from .config import Config
from .danbooru import DanbooruClient
from .policy import LicensePolicy
from .store import Store
from .trainer import MissingDependency, Trainer


class Orchestrator:
    def __init__(self, cfg: Config, store: Store, client: DanbooruClient | None = None,
                 policy: LicensePolicy | None = None, verbose: bool = True,
                 source: str = "api"):
        self.cfg = cfg
        self.store = store
        self.client = client
        self.policy = policy or LicensePolicy(cfg.policy, cfg.licenses_path)
        self.verbose = verbose
        # `wds` reads the Hub copies (no request budget, one shard at a time),
        # `api` walks danbooru.donmai.us. The rest of the cycle is identical.
        self.source = source
        self.trainer = Trainer(cfg, store)
        self._dit = None
        self._last_acquire = 0.0

    def log(self, message: str) -> None:
        if self.verbose:
            print(message, flush=True)

    # ------------------------------------------------------------------ stages
    def stage_acquire(self) -> dict[str, Any]:
        if time.monotonic() - self._last_acquire < self.cfg.orchestrator.acquire_min_interval:
            return {"skipped": "interval"}
        self._last_acquire = time.monotonic()
        if self.source == "wds":
            return self.stage_shard()
        mode = "incremental" if self.store.kv_get("historical_done") else "historical"
        stats = acquire_mod.run(
            self.cfg, self.store, self.client, self.policy,
            max_pages=self.cfg.orchestrator.acquire_batch_pages,
            mode=mode,
        )
        if mode == "historical" and stats.pages and stats.seen == 0:
            self.store.kv_set("historical_done", True)
        self.log(
            f"  acquire [{mode}] pages={stats.pages} seen={stats.seen} "
            f"stored={stats.stored} dup={stats.duplicates} excluded={sum(stats.excluded.values())}"
        )
        return stats.as_dict()

    def tag_source(self):
        """Tags from the index if it exists, otherwise none — never the API.

        A per-id API lookup is capped at 1 request/second, which turns a 280-image
        shard from 3 seconds into 5 minutes. An unattended loop must not make
        that choice silently: it either has the tag index or it stores the image
        and says so, and `retag` fills the gap later at the API's own pace.
        """
        from . import hf_source

        if self.store.scalar("SELECT COUNT(*) FROM post_tags"):
            return hf_source.DbTags(self.store), "index"
        return hf_source.NoTags(), "none"

    def stage_shard(self) -> dict[str, Any]:
        """One Hub shard per cycle: streamed, gated, tagged, deduped by hash."""
        from . import wds_source

        tags, label = self.tag_source()
        if label == "none":
            self.log("  tags: none for this shard (run `hf --ingest-metadata` or `retag` to attach them)")
        else:
            self.log(f"  tags: {label}")
        stats = wds_source.run(self.cfg, self.store, self.policy, tags, max_shards=1)
        self.log(
            f"  shard members={stats.images} stored={stats.stored} "
            f"dup={stats.duplicates} excluded={stats.excluded} "
            f"{stats.bytes / 1e6:.1f} MB in {stats.seconds:.1f}s"
        )
        return stats.as_dict()

    def stage_prepare(self) -> dict[str, Any]:
        stats = preprocess_mod.run(self.cfg, self.store, limit=self.cfg.orchestrator.preprocess_batch)
        self.log(
            f"  prepare ready={stats.ready}/{stats.considered} failed={stats.failed}"
        )
        return stats.as_dict()

    def wants_training(self) -> tuple[bool, str]:
        counts = self.store.counts()
        ready = counts.get("samples_ready", 0)
        if ready < 8:
            return False, f"only {ready} samples"
        trained_version = int(self.store.kv_get("trained_version", 0))
        version = int(self.store.kv_get("dataset_version", 0))
        best = self.store.kv_get("best_checkpoint")
        done = int(self.store.kv_get("steps_done", 0))
        if self.cfg.train.backend == "dit":
            published = self.store.kv_get("published_checkpoint") or {}
            done = int(published.get("step") or 0)
            best = best or published or None
        if best is None and done == 0:
            return True, "no adapter yet"
        if version - trained_version >= self.cfg.train.min_new_samples:
            return True, f"{version - trained_version} new samples"
        return False, "waiting for enough new data"

    def stage_train(self) -> dict[str, Any]:
        if self.cfg.train.backend == "dit":
            from .dit import DiTTrainer

            # One trainer instance per orchestrator: the weights were loaded
            # once, and a chunk boundary pauses instead of reloading them.
            if self._dit is None:
                self._dit = DiTTrainer(self.cfg, self.store)
            chunk = self._dit.train_chunk(steps=self.cfg.train.steps_per_chunk)
            self.store.kv_set("trained_version", self.store.kv_get("dataset_version", 0))
            self.log(
                f"  dit step={chunk['step']} (+{chunk['steps_this_chunk']}) "
                f"{chunk['steps_per_sec']:.2f} steps/s val={chunk.get('val_loss')}"
            )
            return chunk

        result = self.trainer.train_chunk(steps=self.cfg.train.steps_per_chunk)
        lora = self.store.one(
            "SELECT path FROM checkpoints WHERE run_id=? AND step=?",
            (result["run_id"], result["step"]),
        )
        if lora:
            evaluate_mod.evaluate_checkpoint(
                self.cfg, self.store, result["run_id"], result["step"],
                path_from(lora), result.get("val_loss"), with_clip=False,
            )
        self.store.kv_set("trained_version", self.store.kv_get("dataset_version", 0))
        self.log(
            f"  train step={result['step']} (+{result['steps_this_chunk']}) "
            f"{result['steps_per_sec']:.2f} steps/s val={result.get('val_loss')}"
        )
        return result

    # -------------------------------------------------------------------- cycle
    def cycle(self) -> dict[str, Any]:
        started = time.time()
        out: dict[str, Any] = {}
        try:
            out["acquire"] = self.stage_acquire()
        except Exception as exc:
            self.store.event("error", "acquire", str(exc)[:300])
            self.log(f"  acquire failed: {exc}")
        try:
            out["prepare"] = self.stage_prepare()
        except Exception as exc:
            self.store.event("error", "prepare", str(exc)[:300])
            self.log(f"  prepare failed: {exc}")

        should, why = self.wants_training()
        if should:
            try:
                out["train"] = self.stage_train()
            except MissingDependency as exc:
                self.store.event("warn", "train", str(exc).splitlines()[0])
                self.store.kv_set("train_blocked", str(exc).splitlines()[0])
                self.log(f"  train blocked: {exc}".splitlines()[0])
            except RuntimeError as exc:
                self.store.event("error", "train", str(exc)[:300])
                self.store.kv_set("run_status", "failed")
                self.log(f"  train failed: {exc}")
        else:
            out["train"] = {"skipped": why}

        out["seconds"] = round(time.time() - started, 2)
        self.store.kv_set("last_cycle", out)
        return out

    def run(self, cycles: int = 0) -> None:
        self.store.event("info", "orchestrator", "loop started")
        n = 0
        while True:
            n += 1
            self.log(f"cycle {n}")
            self.cycle()
            if cycles and n >= cycles:
                break
            time.sleep(max(1.0, self.cfg.orchestrator.poll_seconds))
        self.store.event("info", "orchestrator", f"loop stopped after {n} cycles")


def path_from(row: Any):
    from pathlib import Path

    return Path(row["path"])
