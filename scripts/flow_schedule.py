# @author: zqouva/makellik/sacredludt/anthropophagomania
# @description: rectified-flow shifted timestep schedule (MiniMax-H3 scheduler shift semantics)
# @purpose: allocate pde iterations the way h3 allocates denoising steps
# @timestamp: 2026-12-08

# [`source`]
# Verified from MiniMax-AI/MiniMax-H3@scheduler/scheduler_config.json
#   {"_class_name": "MiniMaxH3Scheduler", "shift": 12.0}   -> visual
#   {"_class_name": "MiniMaxH3Scheduler", "shift": 3.0}    -> audio
# H3 ships config only; MiniMaxH3Scheduler source is not in the repo.

SHIFT_VISUAL = 12.0
SHIFT_AUDIO = 3.0

# [`shift_map`]
def shifted(t: float, shift: float) -> float:
    """Rectified-flow signal scaling. shift>1 concentrates resolution at high noise."""
    return (shift * t) / (1.0 + (shift - 1.0) * t)

def schedule(steps: int, shift: float = SHIFT_VISUAL, reverse: bool = True):
    """Uniform t in [0,1] -> shifted t. reverse=True runs high-noise first (t=1 -> t=0)."""
    ts = [i / max(steps - 1, 1) for i in range(steps)]
    out = [shifted(t, shift) for t in ts]
    if reverse:
        out = out[::-1]
    return out

def sigmas(steps: int, shift: float = SHIFT_VISUAL):
    """sigma_t anneal used by the pde score pull, sampled on the shifted grid."""
    return [1.0 - t for t in schedule(steps, shift)]

if __name__ == "__main__":
    for shift in (1.0, 3.0, 12.0):
        s = schedule(8, shift)
        print(f"shift={shift:5.1f}  t:", " ".join(f"{v:.3f}" for v in s))
    print()
    print("high-noise budget (t>0.5):")
    for shift in (1.0, 3.0, 12.0):
        s = schedule(100, shift)
        print(f"  shift={shift:5.1f} -> {sum(1 for v in s if v > 0.5)}/100 steps")
