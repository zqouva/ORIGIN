"""Create a native MuJoCo reference for the pinned DIAL Go2 scene.

Usage: python native_reference.py /path/to/unitree_go2 > /tmp/go2.json
Requires the Python package mujoco==4.2.0 and NumPy.
"""
import json
import pathlib
import sys
import mujoco
import numpy as np

root = pathlib.Path(sys.argv[1])
if mujoco.__version__ != '4.2.0':
    raise SystemExit('This reference requires MuJoCo 4.2.0.')
m = mujoco.MjModel.from_xml_path(str(root / 'mjx_scene_force.xml'))
d = mujoco.MjData(m)
mujoco.mj_resetDataKeyframe(m, d, 0)
d.qvel[:] = np.linspace(-0.2, 0.2, m.nv)
mujoco.mj_forward(m, d)
mass = np.empty((m.nv, m.nv))
mujoco.mj_fullM(m, d, mass)
js, ds = [], []
for name in ['FR_foot', 'FL_foot', 'RR_foot', 'RL_foot']:
    site = mujoco.mj_name2id(m, mujoco.mjtObj.mjOBJ_SITE, name)
    jac = np.empty((3, m.nv)); rot = np.empty_like(jac); dot = np.empty_like(jac)
    mujoco.mj_jacSite(m, d, jac, rot, site)
    mujoco.mj_jacDot(m, d, dot, rot, d.site_xpos[site], m.site_bodyid[site])
    js.append(jac); ds.append(dot)
out = dict(qpos=d.qpos.tolist(), qvel=d.qvel.tolist(), mass=mass.ravel().tolist(), bias=d.qfrc_bias.tolist(), passive=d.qfrc_passive.tolist(), jacobian=np.array(js).ravel().tolist(), jacobianDot=np.array(ds).ravel().tolist())
d.ctrl[:] = np.linspace(-2, 2, m.nu)
for _ in range(100): mujoco.mj_step(m, d)
out.update(finalQpos=d.qpos.tolist(), finalQvel=d.qvel.tolist(), contacts=d.ncon)
print(json.dumps(out))
