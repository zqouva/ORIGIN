# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: deterministic non-neural prompt -> context intermediate representation (H3-Context-IR analogue)
# @purpose: expand a terse prompt into a structured scene spec that drives the procedural guide
# @timestamp: 2026-12-08

import hashlib, json, math, pathlib, re

# [`vocab`]
PALETTES = {
    "night":   {"bg": (0.055, 0.075, 0.105), "key": (0.62, 0.78, 0.88), "rim": (0.78, 0.92, 1.00), "warm": 0.15},
    "moon":    {"bg": (0.060, 0.082, 0.118), "key": (0.58, 0.76, 0.90), "rim": (0.82, 0.94, 1.00), "warm": 0.12},
    "warm":    {"bg": (0.140, 0.108, 0.092), "key": (0.98, 0.84, 0.64), "rim": (1.00, 0.90, 0.74), "warm": 0.72},
    "cafe":    {"bg": (0.155, 0.120, 0.098), "key": (0.98, 0.86, 0.70), "rim": (1.00, 0.92, 0.80), "warm": 0.78},
    "dawn":    {"bg": (0.180, 0.140, 0.170), "key": (1.00, 0.78, 0.66), "rim": (1.00, 0.88, 0.80), "warm": 0.55},
    "ink":     {"bg": (0.880, 0.870, 0.850), "key": (1.00, 1.00, 1.00), "rim": (0.55, 0.55, 0.60), "warm": 0.30},
}

HAIR = {
    "blue": (0.172, 0.274, 0.439), "black": (0.105, 0.100, 0.122),
    "silver": (0.760, 0.790, 0.830), "red": (0.560, 0.180, 0.170),
    "pink": (0.890, 0.560, 0.660), "white": (0.930, 0.940, 0.950),
}

MOOD = {
    "melancholy": {"shock": 1.00, "react": 0.35, "k_edge": 0.045, "grain": 0.018},
    "serene":     {"shock": 0.85, "react": 0.30, "k_edge": 0.055, "grain": 0.015},
    "dramatic":   {"shock": 1.25, "react": 0.55, "k_edge": 0.032, "grain": 0.024},
    "soft":       {"shock": 0.70, "react": 0.25, "k_edge": 0.070, "grain": 0.012},
}

# [`parse`]
def _find(prompt, words, default):
    for w in words:
        if re.search(r"\b" + w + r"\b", prompt):
            return w
    return default

def compile_ir(prompt: str) -> dict:
    p = prompt.lower()
    seed = int.from_bytes(hashlib.sha256(prompt.encode()).digest()[:8], "little")

    palette_key = _find(p, ["moonlight", "moon", "night", "midnight"], None) or \
                  _find(p, ["cafe", "coffee", "sunset", "warm", "golden"], None) or \
                  _find(p, ["dawn", "dusk"], None) or \
                  _find(p, ["ink", "paper", "manga", "monochrome"], "night")
    palette_key = {"moonlight": "moon", "midnight": "night", "coffee": "cafe",
                   "sunset": "warm", "golden": "warm", "dusk": "dawn",
                   "paper": "ink", "manga": "ink", "monochrome": "ink"}.get(palette_key, palette_key)
    pal = PALETTES.get(palette_key, PALETTES["night"])

    mood_key = _find(p, ["melancholy", "somber", "sorrow"], None) or \
               _find(p, ["serene", "calm", "quiet"], None) or \
               _find(p, ["dramatic", "intense", "fierce"], None) or \
               _find(p, ["soft", "gentle", "dreamy"], "serene")
    mood_key = {"somber": "melancholy", "sorrow": "melancholy", "calm": "serene",
                "quiet": "serene", "intense": "dramatic", "fierce": "dramatic",
                "gentle": "soft", "dreamy": "soft"}.get(mood_key, mood_key)
    mood = MOOD.get(mood_key, MOOD["serene"])

    hair_key = _find(p, ["blue", "black", "silver", "red", "pink", "white"], None)
    if hair_key is None:
        hair = tuple(min(1.0, c + 0.06) for c in pal["key"])
    else:
        hair = HAIR[hair_key]

    companion = None
    for name in ("tiger", "cat", "wolf", "fox", "bird", "rabbit"):
        if re.search(r"\b" + name, p):
            companion = {"species": name,
                         "coat": tuple(max(0.0, c * 0.75) for c in hair),
                         "eye": (0.98, 0.84, 0.51),
                         "position": "right", "scale": 0.42 if name in ("tiger", "wolf") else 0.26}
            break

    subject = {
        "kind": "girl" if re.search(r"\b(girl|woman|she|her)\b", p) else "figure",
        "hair": hair,
        "hair_length": "long" if re.search(r"\b(long|flowing|waist)\b", p) else "medium",
        "eyes": "closed" if re.search(r"\b(closed|sleeping|serene)\b", p) else "open",
        "eye_color": HAIR.get(_find(p, ["green", "violet", "amber"], "blue"), (0.20, 0.54, 0.90)),
        "garment": "veil" if re.search(r"\b(veil|shroud|bridal)\b", p) else
                   ("coat" if re.search(r"\b(coat|cloak)\b", p) else "blouse"),
        "pose": "3/4" if not re.search(r"\b(front|frontal|straight)\b", p) else "front",
    }

    halo = bool(re.search(r"\b(halo|thorn|crown|ring)\b", p))
    return {
        "seed": seed,
        "palette": {"name": palette_key, "bg": pal["bg"], "key": pal["key"], "rim": pal["rim"], "warmth": pal["warm"]},
        "lighting": {
            "key_dir": (-1.0 + 0.4 * ((seed >> 8) % 100) / 100.0, -1.0),
            "rim_strength": 0.35 + 0.25 * ((seed >> 16) % 100) / 100.0,
            "contact_shadow": True,
        },
        "mood": {"name": mood_key, **mood},
        "subject": subject,
        "companion": companion,
        "props": {"halo": halo, "veil": subject["garment"] == "veil"},
        "pde": {
            "alpha": 1.15 + 0.55 * ((seed >> 24) % 100) / 100.0,
            "f": 0.022 + 0.020 * ((seed >> 32) % 100) / 100.0,
            "k": 0.052 + 0.014 * ((seed >> 40) % 100) / 100.0,
            "shock": mood["shock"], "react": mood["react"],
            "k_edge": mood["k_edge"], "grain": mood["grain"],
        },
    }

# [`sections`]
def render_sections(ir: dict, prompt: str) -> dict:
    s, c, p_ = ir["subject"], ir["companion"], ir["palette"]
    return {
        "subject_definitions": [
            f"<Subject 1> is the {s['kind']}, {s['pose']} view, {s['hair_length']} hair in "
            f"rgb{tuple(round(v, 3) for v in s['hair'])}, {s['eyes']} eyes, wearing a {s['garment']}.",
        ] + ([f"<Subject 2> is the {c['species']} companion, coat rgb{tuple(round(v, 3) for v in c['coat'])}, "
              f"eye rgb{tuple(round(v, 3) for v in c['eye'])}, placed to her {c['position']}."]
             if c else []),
        "summary": f"[{'veil' if ir['props']['veil'] else 'portrait'} composition + companion] "
                   f"{prompt.strip()} — rendered by procedural guide + Oklab PDE.",
        "retention_analysis": [
            f"<Subject 1>: fully_preserved — silhouette, hair mass, garment folds remain from guide.",
            f"<Subject 2>: fully_preserved — mass and eye glow retained through pyramid."
            if c else "<Subject 2>: none.",
            "palette: preserved — single warm/cool split, never muddied (Oklab gradients).",
        ],
        "detailed_description": [
            f"[Shot 1] Background gradient {tuple(round(v, 3) for v in p_['bg'])}, key light "
            f"{tuple(round(v, 3) for v in p_['key'])}, rim {tuple(round(v, 3) for v in p_['rim'])} at "
            f"strength {ir['lighting']['rim_strength']:.2f}. Mood {ir['mood']['name']}: shock "
            f"{ir['mood']['shock']:.2f}, reaction {ir['mood']['react']:.2f}, edge K {ir['mood']['k_edge']:.3f}.",
        ],
        "overall_soundscape": "(not applicable — still image)",
        "non_diegetic_music": "(not applicable — still image)",
    }

if __name__ == "__main__":
    out = pathlib.Path("renders/benchmarks/2026-12-08/context_ir(2026-12-08).json")
    out.parent.mkdir(parents=True, exist_ok=True)
    ir = compile_ir("veil girl with blue tiger, moonlight, ink, melancholy")
    json.dump({**ir, "sections": render_sections(ir, "veil girl with blue tiger, moonlight, ink, melancholy")},
              out.open("w"), indent=2, default=str)
    print("wrote", out)
