#!/usr/bin/env python3
"""Build a clearly labeled research starter from ORIGIN's existing G1 project."""
import json
import sys
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

source, destination = map(Path, sys.argv[1:3])
license_path = Path(__file__).resolve().parents[2] / 'licenses/unitree-ros/LICENSE'
name = 'Capoeira research starter — untrained G1'
notice = '''# Capoeira research starter — untrained, simulation only

This is the Unitree G1 29-DOF mode-13 model, not a newly designed capoeira robot.
It contains a hand-authored ginga-inspired animation for visual experimentation.
It is not trained on games or people, is not a verified capoeira technique, and
has not been evaluated for balance, contact, falls, motor torques, or safety.
Never send its poses to a physical robot. The simulation is approximate.

The G1 model and meshes come from unitreerobotics/unitree_ros at commit
37e8cf528f1e2bded0cd615b63b7b66b6881b3cc; see UNITREE-ROS-LICENSE.txt.
Training requires source-by-source permission/licensing (including performer,
video and game rights where applicable), appropriate data, compute, a controller,
and independent testing; none is provided here. Project-specific code and the
animation are editable through the ORIGIN Toolbox and saved in this archive.
'''
# Deliberately modest, hand-authored joint angles in radians; no claim of balance.
left = {'left_hip_pitch_joint': -0.25, 'right_hip_pitch_joint': 0.25,
        'left_knee_joint': 0.25, 'right_knee_joint': 0.45,
        'left_ankle_pitch_joint': -0.12, 'right_ankle_pitch_joint': -0.22,
        'waist_yaw_joint': 0.12, 'left_shoulder_pitch_joint': -0.32,
        'right_shoulder_pitch_joint': 0.2, 'left_elbow_joint': 0.55, 'right_elbow_joint': 0.55}
right = {'left_hip_pitch_joint': 0.25, 'right_hip_pitch_joint': -0.25,
         'left_knee_joint': 0.45, 'right_knee_joint': 0.25,
         'left_ankle_pitch_joint': -0.22, 'right_ankle_pitch_joint': -0.12,
         'waist_yaw_joint': -0.12, 'left_shoulder_pitch_joint': 0.2,
         'right_shoulder_pitch_joint': -0.32, 'left_elbow_joint': 0.55, 'right_elbow_joint': 0.55}
center = {key: (left[key] + right[key]) / 2 for key in left}
frames = [{'time': t, 'pose': pose} for t, pose in [(0,left),(0.5,center),(1,right),(1.5,center),(2,left)]]
with ZipFile(source) as src:
    workspace = json.loads(src.read('workspace/state.json'))
    robot = workspace['components']['g1']['robot']
    for frame in frames:
        for joint, value in frame['pose'].items():
            limits = robot['joints'][joint]['limit']
            if not limits['lower'] <= value <= limits['upper']:
                raise ValueError(f'{joint} value {value} outside model limits')
    workspace['name'] = name
    manifest = json.loads(src.read('manifest.json'))
    manifest['metadata']['name'] = name
    contents = json.loads(src.read('library/all-file-contents.json'))
    contents['origin/animation.json'] = json.dumps({'version': 1, 'frames': frames})
    code = json.loads(contents['origin/code.origincode'])
    for f in code['files']:
        if f['path'] == 'README.md':
            f['content'] = notice
    contents['origin/code.origincode'] = json.dumps(code, indent=2)
    overrides = {'workspace/state.json': json.dumps(workspace, indent=2),
                 'manifest.json': json.dumps(manifest, indent=2),
                 'library/all-file-contents.json': json.dumps(contents, indent=2)}
    with ZipFile(destination, 'w', ZIP_DEFLATED, compresslevel=6) as out:
        for item in src.infolist():
            out.writestr(item, overrides.get(item.filename, src.read(item.filename)))
        out.writestr('CAPOEIRA-RESEARCH-README.md', notice)
        out.writestr('UNITREE-ROS-LICENSE.txt', license_path.read_text())
print(f'Built {destination}')
