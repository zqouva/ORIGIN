#!/usr/bin/env python3
"""Optional native MuJoCo smoke/regression test; requires mujoco and numpy."""
from pathlib import Path
from vesper_sim_probe import probe

result = probe(Path(__file__).resolve().parents[3]/'Vesper-Front-Reference.originproj', 0.25)
assert not result['initial_self_penetrations'], result['initial_self_penetrations']
assert all(run['finite'] for run in result['results'].values())
print('Floating-base model has no initial self-penetration and remains finite for 0.25 s.')
print('This does not test balance or walking.')
