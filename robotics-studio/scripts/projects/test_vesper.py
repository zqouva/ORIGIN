#!/usr/bin/env python3
"""Validate Vesper project structure without external dependencies."""
import json
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

with tempfile.TemporaryDirectory() as directory:
    subprocess.run([sys.executable, str(Path(__file__).with_name('build_vesper.py')), directory], check=True)
    for form in ('Original', 'Dual'):
        with zipfile.ZipFile(Path(directory) / f'Vesper-{form}.originproj') as project:
            assert project.testzip() is None
            workspace = json.loads(project.read('workspace/state.json'))
            robot = workspace['components']['vesper']['robot']
            links, joints = robot['links'], robot['joints']
            assert len(links) == 38 and len(joints) == 37
            assert {j['childLinkId'] for j in joints.values()} == set(links) - {'pelvis'}
            assert all(j['parentLinkId'] in links and j['childLinkId'] in links for j in joints.values())
            assert all(j['type'] == 'revolute' and j['limit']['lower'] <= 0 <= j['limit']['upper'] for j in joints.values())
            assert all(l['inertial']['mass'] > 0 and all(l['inertial']['inertia'][k] > 0 for k in ('ixx', 'iyy', 'izz')) for l in links.values())
            assets = json.loads(project.read('assets/manifest.json'))
            paths = {item['logicalPath'] for item in assets['packedFiles']}
            assert all(item['archivePath'] in project.namelist() for item in assets['packedFiles'])
            assert all(v['meshPath'] in paths for link in links.values() for v in [link['visual'], *link['visualBodies']] if v['type'] == 'mesh')
            contents = json.loads(project.read('library/all-file-contents.json'))
            assert assets['selectedFileName'] in contents
            assert 'library/files/' + assets['selectedFileName'] in project.namelist()
            assert len(json.loads(contents['origin/animation.json'])['frames']) == 3
            code = json.loads(contents['origin/code.origincode'])
            assert code['format'] == 'origincode' and code['entry'] in {f['path'] for f in code['files']}
            print(form, 'project structure passed')
