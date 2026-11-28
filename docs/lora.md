# Importing LoRAs

## What a LoRA is

A LoRA file (`.safetensors`) contains low-rank weight deltas for a specific base
model: pairs of small matrices (`lora_unet_…lora_down.weight` /
`lora_up.weight`) plus scaling metadata. It has no image in it, no palette, and
no meaning on its own — it only changes output when it is multiplied into the
weights of the base model it was trained against (SDXL, SD 1.5, Flux, Pony, …).

## What this server does with one

`POST /api/lora` with `{"name": "...", "data": "<base64 of the file>"}`:

1. Reads the safetensors header (8-byte little-endian length, then JSON).
2. Counts tensors and reads `__metadata__`:
   `ss_network_dim` (rank), `ss_network_alpha`, `ss_base_model_version`,
   `ss_tag_frequency` (the training tags, a JSON string inside a string).
3. Hashes the whole file with SHA-256 and derives a six-colour palette from the
   digest, so the card is stable across reloads.
4. Publishes a **style card** into the feed, authored by your account, carrying
   the rank, base model, top tags and that palette.

Response includes `executes_weights: false`.

## What it does not do, and why

**It does not apply the LoRA to your images.** That would require the base
model's tensors and a tensor runtime. ORIGIN has neither: no weights, no neural
network, no gradient anything — by design. A LoRA applied to a raymarched scene
would be multiplying matrices that are not there.

Anything claiming otherwise would be theatre: the file would be "loaded", a
number would change, and the picture would be unaffected by the LoRA's actual
effect.

So the import is honest about its two jobs: it *indexes* the file (so you can
see what it is: rank, base model, training tags) and it *publishes a style card*
whose colours come from the file's own bytes. The card is a way to remember and
share which LoRA you meant, not a claim that the weights ran.

## If you want LoRA output

That needs a diffusion runtime — `diffusers`, ComfyUI, or a hosted API — with
the base model the LoRA was trained for. It is a different engine with different
guarantees: gigabytes of weights, GPU time, and output that varies by seed and
sampler. It would sit beside this one, never inside it.

## Rejected files

* Not safetensors (bad header length, non-JSON header): `422`.
* No tensors: `422`.
* Over 96 MB: `413`.
* Not base64: `400`.

`.ckpt` and `.pt` files are pickled PyTorch checkpoints, which execute code on
load. They are refused by the header check above; do not convert untrusted
files with tools you have not read.
