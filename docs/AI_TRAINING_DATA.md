# AI-training dataset downloads

The downloader places the three requested sources under `pipeline-data/ai-training/` using neutral folder names. It does not rename image files or convert their formats, and it does not bypass access restrictions. You must have permission to access each source and comply with its dataset card/license and any source-artist rights or opt-out conditions. A dataset being downloadable does not by itself grant training or redistribution rights.

## Prerequisites

- Git (and Git LFS if the Hugging Face dataset repository stores large files with LFS).
- Current Hugging Face Hub CLI for the bucket (`python -m pip install -U huggingface_hub`; sign in with `hf auth login` first if the bucket requires it).
- ModelScope CLI (`python -m pip install modelscope`; authenticate if the dataset requires it).

Run from the repository root:

```sh
python tools/download_ai_training.py
```

Optional: remove only the exact `danbooru` tag in comma-separated `.txt` sidecar files while preserving all other tags:

```sh
python tools/download_ai_training.py --clean-tags
```

The script does not change tags embedded in Parquet/JSON/CSV metadata, image pixels, or filenames. It refuses to overwrite a destination that already exists. If a download stops partway through, inspect/remove or move the incomplete source folder before retrying. Use `--output /path/to/ai-training` to select another destination.

## Sources and local folder names

- `curated-2026` — `aipracticecafe/curated-danbooru-2026` (Hugging Face dataset Git repository)
- `sfw-2024` — `deepghs/danbooru2024-sfw` (ModelScope dataset)
- `training-bucket` — `makelik/ai-trainingv1-bucket` (Hugging Face bucket)

The neutral local names are for organization only; keep source provenance and licenses with the downloaded files. The script does not publish the downloaded data to GitHub or upload it anywhere.
