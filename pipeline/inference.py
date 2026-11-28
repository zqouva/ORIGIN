"""Inference server: serves whatever the trainer last published, live.

    GET  /health    engine, loaded checkpoint, step, load error
    POST /generate  {prompt, negative, width, height, steps, guidance, seed}
                    -> {ok, png (base64), meta}

Two engines, chosen by what is on disk:

* **dit** — `checkpoints/publish.json` names a `.pt` checkpoint. The trainer
  writes that file after every save, so this server picks up new weights with no
  restart, no signal and no coordination: it compares the file's identity on
  each request and swaps the model when it changes.
* **lora** — no publish file: the SDXL/SD1.5 base model with the adapter from
  `checkpoints/best.safetensors`, as before.

The swap is the whole live-update mechanism. Training writes a file; serving
reads it; the gap between them is one request. A smoke checkpoint (random
latents, stub text encoder) is refused explicitly instead of being decoded into
noise that looks like a model failure.

Import-safe without torch: models are built on first use.
"""

from __future__ import annotations

import base64
import io
import json
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

from .config import Config
from .store import Store


class ModelServer:
    def __init__(self, cfg: Config, store: Store | None = None):
        self.cfg = cfg
        self.store = store
        self.pipe = None            # lora engine
        self.dit = None             # dit engine
        self.lock = threading.Lock()
        self.loaded_at = 0.0
        self.adapter: str | None = None
        self.error: str | None = None
        self.publish: dict[str, Any] | None = None
        self._publish_sig: tuple[float, int] | None = None

    # ---------------------------------------------------------------- publish
    def publish_path(self) -> Path:
        return self.cfg.ckpt_dir / "publish.json"

    def refresh(self) -> None:
        """Pick up a newly published checkpoint. Cheap when nothing changed."""
        path = self.publish_path()
        try:
            mtime = path.stat().st_mtime
        except OSError:
            if self.pipe is None and self.dit is None:
                try:
                    self.load_lora()
                except Exception as exc:
                    self.error = f"{type(exc).__name__}: {exc}"[:400]
            return
        meta = json.loads(path.read_text())
        sig = (mtime, int(meta.get("step") or 0))
        if sig == self._publish_sig:
            return
        self._publish_sig = sig
        self.publish = meta
        if str(meta.get("backend")) != "dit":
            try:
                self.load_lora()
            except Exception as exc:
                self.error = f"{type(exc).__name__}: {exc}"[:400]
            return
        if meta.get("synthetic"):
            self.dit = None
            self.error = (
                "published checkpoint is a smoke run (random latents, stub text "
                "encoder): it trains the pipeline, it cannot generate images"
            )
            self.loaded_at = time.time()
            return
        try:
            from .dit import DiTInference

            self.dit = DiTInference(self.cfg, meta["path"])
            self.adapter = str(meta["path"])
            self.error = None
            self.loaded_at = time.time()
        except Exception as exc:  # missing diffusers, bad checkpoint, OOM
            self.dit = None
            self.error = f"{type(exc).__name__}: {exc}"[:400]

    def engine(self) -> str:
        if self.dit is not None:
            return "dit"
        if self.pipe is not None:
            return "lora"
        return "none"

    def model_info(self) -> dict[str, Any]:
        return {
            "engine": self.engine(),
            "step": (self.publish or {}).get("step"),
            "checkpoint": (self.publish or {}).get("path"),
            "synthetic": (self.publish or {}).get("synthetic"),
            "published_at": (self.publish or {}).get("iso"),
            "loaded_at": self.loaded_at,
            "error": self.error,
        }

    # ----------------------------------------------------------------- lora
    def adapter_path(self) -> Path | None:
        best = self.cfg.ckpt_dir / "best.safetensors"
        if best.exists():
            return best
        pointer = None
        if self.store is not None:
            pointer = self.store.kv_get("best_checkpoint")
        if pointer and Path(pointer.get("source", "")).exists():
            return Path(pointer["source"])
        candidates = sorted(self.cfg.ckpt_dir.glob("run-*/ckpt-*.safetensors"))
        return candidates[-1] if candidates else None

    def load_lora(self) -> None:
        if self.pipe is not None:
            return
        import torch
        from diffusers import StableDiffusionPipeline, StableDiffusionXLPipeline

        tcfg = self.cfg.train
        dtype = torch.float16 if torch.cuda.is_available() else torch.float32
        try:
            if "xl" in tcfg.base_model.lower():
                pipe = StableDiffusionXLPipeline.from_pretrained(
                    tcfg.base_model, torch_dtype=dtype, variant="fp16"
                )
            else:
                pipe = StableDiffusionPipeline.from_pretrained(tcfg.base_model, torch_dtype=dtype)
        except OSError:
            pipe = (
                StableDiffusionXLPipeline.from_pretrained(tcfg.base_model, torch_dtype=dtype)
                if "xl" in tcfg.base_model.lower()
                else StableDiffusionPipeline.from_pretrained(tcfg.base_model, torch_dtype=dtype)
            )
        pipe.set_progress_bar_config(disable=True)
        pipe.to("cuda" if torch.cuda.is_available() else "cpu")
        if hasattr(pipe, "enable_vae_slicing"):
            pipe.enable_vae_slicing()
        adapter = self.adapter_path()
        if adapter:
            pipe.load_lora_weights(str(adapter))
            self.adapter = str(adapter)
        self.pipe = pipe
        self.loaded_at = time.time()

    # --------------------------------------------------------------- generate
    def generate(self, req: dict[str, Any]) -> dict[str, Any]:
        with self.lock:
            self.refresh()
            prompt = str(req.get("prompt") or "").strip()
            if not prompt:
                raise ValueError("prompt is empty")
            seed = int(req.get("seed") or 0)
            steps = int(req.get("steps") or self.cfg.inference.steps)
            started = time.time()

            if self.dit is not None:
                image = self.dit.generate(prompt, steps=steps, seed=seed)
                return self._finish(image, started, {
                    "engine": "dit",
                    "step": self.dit.step,
                    "checkpoint": str(self.dit.path),
                    "steps": steps,
                    "seed": seed,
                })

            if self.pipe is None:
                try:
                    self.load_lora()
                except Exception as exc:
                    self.error = f"{type(exc).__name__}: {exc}"[:400]
                    raise
            import torch

            width = int(req.get("width") or self.cfg.eval.preview_size)
            height = int(req.get("height") or width)
            width = max(256, min(1536, width - width % 64))
            height = max(256, min(1536, height - height % 64))
            guidance = float(req.get("guidance") or self.cfg.inference.guidance)
            negative = str(req.get("negative") or self.cfg.inference.negative)
            gen = torch.Generator(device=self.pipe.device).manual_seed(seed)
            image = self.pipe(
                prompt=prompt,
                negative_prompt=negative,
                width=width,
                height=height,
                num_inference_steps=steps,
                guidance_scale=guidance,
                generator=gen,
            ).images[0]
            return self._finish(image, started, {
                "engine": "lora",
                "base_model": self.cfg.train.base_model,
                "adapter": self.adapter,
                "width": width,
                "height": height,
                "steps": steps,
                "guidance": guidance,
                "seed": seed,
            })

    def _finish(self, image, started: float, meta: dict[str, Any]) -> dict[str, Any]:
        buf = io.BytesIO()
        image.save(buf, format="PNG")
        elapsed = time.time() - started
        if self.store is not None:
            self.store.metric("infer_seconds", elapsed)
        meta = {**meta, "seconds": round(elapsed, 2)}
        return {"png": base64.b64encode(buf.getvalue()).decode(), "meta": meta}


def serve(cfg: Config, store: Store | None = None) -> None:
    model = ModelServer(cfg, store)

    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt: str, *args: Any) -> None:
            print(f"[inference] {fmt % args}", flush=True)

        def _json(self, code: int, payload: dict[str, Any]) -> None:
            body = json.dumps(payload).encode()
            self.send_response(code)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self) -> None:  # noqa: N802
            if self.path == "/health":
                with model.lock:
                    model.refresh()
                    info = model.model_info()
                self._json(
                    200,
                    {
                        "ok": True,
                        "engine": info["engine"],
                        "loaded": info["engine"] != "none",
                        "adapter": model.adapter,
                        "base_model": cfg.train.base_model,
                        "loaded_at": model.loaded_at,
                        "error": model.error,
                        "model": info,
                        "publish_file": str(model.publish_path()),
                    },
                )
            else:
                self._json(404, {"ok": False, "error": "not found"})

        def do_POST(self) -> None:  # noqa: N802
            if self.path != "/generate":
                self._json(404, {"ok": False, "error": "not found"})
                return
            length = int(self.headers.get("Content-Length") or 0)
            if length <= 0 or length > 1_000_000:
                self._json(400, {"ok": False, "error": "bad body"})
                return
            try:
                req = json.loads(self.rfile.read(length))
            except ValueError:
                self._json(400, {"ok": False, "error": "body is not JSON"})
                return
            try:
                out = model.generate(req)
            except ValueError as exc:
                self._json(422, {"ok": False, "error": str(exc)})
                return
            except Exception as exc:  # model load, CUDA or decode failure
                self._json(500, {"ok": False, "error": f"{type(exc).__name__}: {exc}"})
                return
            self._json(200, {"ok": True, **out})

    host, port = cfg.inference.host, cfg.inference.port
    server = ThreadingHTTPServer((host, port), Handler)
    print(
        f"inference on http://{host}:{port} "
        f"(publish: {model.publish_path()}, adapter: {model.adapter_path() or 'none yet'})",
        flush=True,
    )
    server.serve_forever()
