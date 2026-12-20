#!/usr/bin/env python3
"""Reproduce ORIGIN's floating-base preview and probe passive/PD standing.

Requires the studio's npm dependencies and Python packages mujoco and numpy.
This is a simulation-only diagnostic, not a walking or hardware safety test.
"""
import argparse
import json
import math
import subprocess
import tempfile
from pathlib import Path, PurePosixPath
from zipfile import ZipFile

import mujoco
import numpy as np

STUDIO = Path(__file__).resolve().parents[2]
EXPORTER = Path(__file__).with_name('export_mujoco_probe.ts')


def probe(project: Path, seconds: float):
    with tempfile.TemporaryDirectory(prefix='vesper-sim-') as tmp:
        root = Path(tmp)
        with ZipFile(project) as archive:
            state = json.loads(archive.read('workspace/state.json'))
            components = state['components']
            if len(components) != 1:
                raise ValueError('Expected one robot component')
            robot = next(iter(components.values()))['robot']
            assets = json.loads(archive.read('assets/manifest.json'))['packedFiles']
            for asset in assets:
                p = PurePosixPath(asset['logicalPath'])
                if p.is_absolute() or '..' in p.parts or not p.parts or p.parts[0] != 'meshes':
                    raise ValueError(f'Unsupported asset path: {p}')
                dst = root.joinpath(*p.parts)
                dst.parent.mkdir(parents=True, exist_ok=True)
                dst.write_bytes(archive.read(asset['archivePath']))
        (root/'robot.json').write_text(json.dumps(robot))
        subprocess.run([str(STUDIO/'node_modules/.bin/tsx'), str(EXPORTER), str(root/'robot.json'), str(root/'robot.xml')], cwd=STUDIO, check=True)
        model = mujoco.MjModel.from_xml_path(str(root/'robot.xml'))
        if model.njnt == 0 or model.jnt_type[0] != mujoco.mjtJoint.mjJNT_FREE:
            raise ValueError('Expected free-base model')
        root_link = robot['links'][robot['rootLinkId']]['name']
        root_body = mujoco.mj_name2id(model, mujoco.mjtObj.mjOBJ_BODY, root_link)
        if root_body < 1:
            raise ValueError(f'Root body not found: {root_link}')
        ids = list(range(1, model.njnt))
        if any(model.jnt_type[j] != mujoco.mjtJoint.mjJNT_HINGE for j in ids):
            raise ValueError('Probe currently supports scalar hinge joints only')
        names = [mujoco.mj_id2name(model, mujoco.mjtObj.mjOBJ_JOINT, j) for j in ids]
        if any(name not in robot['joints'] for name in names):
            raise ValueError('Joint name missing from project')
        qadr = model.jnt_qposadr[ids]
        vadr = model.jnt_dofadr[ids]
        effort = np.array([robot['joints'][name]['limit']['effort'] for name in names])
        initial = mujoco.MjData(model)
        initial.qpos[2] += 1
        mujoco.mj_forward(model, initial)
        initial_self_contacts = []
        for contact in initial.contact[:initial.ncon]:
            b1, b2 = (int(model.geom_bodyid[contact.geom1]), int(model.geom_bodyid[contact.geom2]))
            if b1 and b2 and contact.dist < -1e-6:
                initial_self_contacts.append({
                    'body1': mujoco.mj_id2name(model, mujoco.mjtObj.mjOBJ_BODY, b1),
                    'body2': mujoco.mj_id2name(model, mujoco.mjtObj.mjOBJ_BODY, b2),
                    'penetration_m': round(float(-contact.dist), 6),
                })
        results = {}
        for mode in ('passive', 'neutral_pd'):
            data = mujoco.MjData(model)
            # This is the same one-metre root offset used in the preview.
            data.qpos[2] += 1
            mujoco.mj_forward(model, data)
            first_fall = None
            for _ in range(math.ceil(seconds/model.opt.timestep)):
                if mode == 'neutral_pd':
                    # Illustrative torque-limited posture hold, NOT balancing.
                    data.qfrc_applied[vadr] = np.clip(-100*data.qpos[qadr]-10*data.qvel[vadr], -effort, effort)
                mujoco.mj_step(model, data)
                upright = float(data.xmat[root_body].reshape(3, 3)[2, 2])
                if first_fall is None and (data.qpos[2] < .45 or upright < math.cos(math.radians(45))):
                    first_fall = float(data.time)
            results[mode] = {'first_fall_seconds': first_fall, 'final_height_m': round(float(data.qpos[2]), 4),
                             'final_upright_cosine': round(upright, 4), 'contacts': int(data.ncon),
                             'finite': bool(np.isfinite(data.qpos).all() and np.isfinite(data.qvel).all())}
        return {'model': project.name, 'duration_seconds': seconds, 'mass_kg': round(float(sum(model.body_mass)), 3),
                'joints_including_free_base': int(model.njnt), 'mjcf_actuators': int(model.nu),
                'preview_initial_root_height_m': 1, 'initial_self_penetrations': initial_self_contacts, 'results': results}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('project', type=Path)
    p.add_argument('--seconds', type=float, default=2.)
    args = p.parse_args()
    if not math.isfinite(args.seconds) or not 0 < args.seconds <= 60:
        p.error('seconds must be finite and between 0 and 60')
    print(json.dumps(probe(args.project.resolve(), args.seconds), indent=2))


if __name__ == '__main__':
    main()
