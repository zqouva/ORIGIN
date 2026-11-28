"""The unattended trainer: one process, two JSON files, no socket.

The problem it solves is not training, it is *control*. A training job usually
needs a terminal on the machine holding the GPU, which is exactly the thing you
do not have when you want to start a run from a browser on another computer.

So the interface is files:

* `pipeline-data/train-control.json` — written by whoever wants to steer. The
  server writes it from a button; a shell can write it with `echo`. Actions are
  `start`, `stop` (pause after the current chunk) and `stop-now` (pause at the
  next five-step boundary).
* `pipeline-data/train-status.json` — written by this process, at least every
  few seconds while it trains. Contains step, loss, speed, checkpoint and any
  error, so a UI can show progress without inventing it.

Files instead of a queue and a daemon protocol, because a file survives a
restart of either side, needs no port, and can be inspected with `cat`. The cost
is polling, which for a training loop measured in minutes is not a cost.

The weights live in this process. Only the *published* checkpoint changes hands:
`dit.save()` writes `checkpoints/publish.json` and the inference server reloads
from it, so the server never waits on training and training never waits on the
server.
"""

from __future__ import annotations

import json
import os
import time
from pathlib import Path
from typing import Any, Callable

from .config import Config
from .store import Store, now


class TrainingDaemon:
    def __init__(self, cfg: Config, store: Store, log: Callable[[str], None] = lambda m: print(m, flush=True)):
        self.cfg = cfg
        self.store = store
        self.log = log
        self.root = cfg.root
        self.trainer = None
        self.started_at = time.time()
        self.cycles = 0
        self.state = "idle"
        self.error: str | None = None

    # ------------------------------------------------------------------ files
    @property
    def status_path(self) -> Path:
        return self.root / "train-status.json"

    @property
    def control_path(self) -> Path:
        return self.root / "train-control.json"

    def _atomic(self, path: Path, payload: dict[str, Any]) -> None:
        tmp = path.with_suffix(".tmp")
        tmp.parent.mkdir(parents=True, exist_ok=True)
        tmp.write_text(json.dumps(payload, indent=2) + "\n")
        os.replace(tmp, path)

    def control(self) -> dict[str, Any]:
        try:
            return json.loads(self.control_path.read_text())
        except (OSError, ValueError):
            return {}

    def status(self, **extra: Any) -> dict[str, Any]:
        published = self.store.kv_get("published_checkpoint") or {}
        counts = {}
        try:
            counts = self.store.counts()
        except Exception:
            pass
        payload = {
            "state": self.state,
            "backend": self.cfg.train.backend,
            "synthetic": bool(self.cfg.train.smoke),
            "step": getattr(self.trainer, "step", 0),
            "cycle": self.cycles,
            "samples_ready": counts.get("samples_ready", 0),
            "samples_stored": counts.get("posts_stored", 0),
            "checkpoint": published.get("path"),
            "published_step": published.get("step"),
            "published_at": published.get("iso"),
            "uptime_seconds": round(time.time() - self.started_at, 1),
            "updated_at": time.time(),
            "iso": now(),
            "error": self.error,
            "pid": os.getpid(),
        }
        payload.update(extra)
        self._atomic(self.status_path, payload)
        return payload

    # ------------------------------------------------------------------- loop
    def _make_trainer(self):
        if self.trainer is not None:
            return self.trainer
        if self.cfg.train.backend == "dit":
            from .dit import DiTTrainer

            self.trainer = DiTTrainer(self.cfg, self.store)
        else:
            from .trainer import Trainer

            self.trainer = Trainer(self.cfg, self.store)
        return self.trainer

    def run(self, cycles: int = 0, chunk_steps: int | None = None,
            idle_if_no_data: bool = True) -> None:
        """Loop forever (or `cycles` times), obeying the control file."""
        self.log(f"trainer daemon up: backend={self.cfg.train.backend} "
                 f"synthetic={self.cfg.train.smoke} status={self.status_path}")
        self.store.event("info", "daemon", "trainer daemon started")
        while True:
            control = self.control()
            action = str(control.get("action") or "").lower()
            if action in ("stop", "stop-now", "pause"):
                if self.state != "paused":
                    self.state = "paused"
                    self.status()
                    self.log("control: paused")
                    self.store.event("info", "daemon", "paused by control file")
                # Poll the control file every couple of seconds while paused: a
                # pause that takes the loop's 30-second poll to notice makes
                # "start" look broken from a browser.
                time.sleep(min(2.0, max(0.5, self.cfg.orchestrator.poll_seconds)))
                continue

            self.state = "running"
            # Write immediately: a UI that reads status while the first chunk is
            # still loading weights must see "running", not the previous pause.
            self.status()
            try:
                trainer = self._make_trainer()
                if self.cfg.train.backend == "dit":
                    result = trainer.train_chunk(
                        steps=chunk_steps or self.cfg.train.steps_per_chunk,
                        progress=lambda p: self.status(progress=p),
                    )
                    if not self.cfg.train.smoke:
                        self.store.kv_set(
                            "trained_version", self.store.kv_get("dataset_version", 0)
                        )
                else:
                    result = trainer.train_chunk(steps=chunk_steps or self.cfg.train.steps_per_chunk)
                self.cycles += 1
                self.status(last_loss=result.get("loss"), steps_per_sec=result.get("steps_per_sec"),
                            val_loss=result.get("val_loss"), chunk_seconds=result.get("seconds"))
                self.log(
                    f"chunk {self.cycles}: step={result.get('step')} "
                    f"loss={result.get('loss')} {result.get('steps_per_sec')} steps/s"
                )
            except Exception as exc:  # a failing chunk must not kill the daemon
                self.error = f"{type(exc).__name__}: {exc}"[:400]
                self.state = "error"
                self.status()
                self.store.event("error", "daemon", self.error)
                self.log(f"chunk failed: {self.error}")
                time.sleep(max(5.0, self.cfg.orchestrator.poll_seconds))

            if cycles and self.cycles >= cycles:
                self.state = "stopped"
                self.status()
                break
            if self.cfg.train.backend == "lora" and idle_if_no_data:
                time.sleep(max(1.0, self.cfg.orchestrator.poll_seconds))
            else:
                # Between chunks, stay responsive to a pause for the same reason.
                time.sleep(1.0)

        self.store.event("info", "daemon", f"trainer daemon stopped after {self.cycles} chunks")


def command_start(cfg: Config, action: str = "start") -> dict[str, Any]:
    """Write the control file the daemon polls. Used by the CLI and by the server."""
    root = cfg.root
    payload = {"action": action, "updated_at": time.time(), "iso": now()}
    tmp = root / "train-control.tmp"
    tmp.parent.mkdir(parents=True, exist_ok=True)
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, root / "train-control.json")
    return payload


def read_status(cfg: Config) -> dict[str, Any]:
    try:
        return json.loads((cfg.root / "train-status.json").read_text())
    except (OSError, ValueError):
        return {"state": "not-running", "backend": cfg.train.backend}
