#!/usr/bin/env python3
"""Check the inner frame, neutral reference, and armor hand-off bundle."""
import json, math, subprocess, sys, tempfile, xml.etree.ElementTree as ET, zipfile
from pathlib import Path

with tempfile.TemporaryDirectory() as directory:
    subprocess.run([sys.executable, str(Path(__file__).with_name('build_vesper_inner.py')), directory], check=True)
    with zipfile.ZipFile(Path(directory)/'Vesper-Inner-Frame.originproj') as z:
        assert z.testzip() is None
        robot=json.loads(z.read('workspace/state.json'))['components']['vesper']['robot'];links,joints=robot['links'],robot['joints']
        assert len(links)==65 and len(joints)==64
        assert {j['childLinkId'] for j in joints.values()}==set(links)-{'pelvis'}
        reached={'pelvis'}
        for _ in links: reached.update(j['childLinkId'] for j in joints.values() if j['parentLinkId'] in reached)
        assert reached==set(links)
        assert all(j['type']=='revolute' and j['limit']['lower']<=0<=j['limit']['upper'] for j in joints.values())
        assets=json.loads(z.read('assets/manifest.json'));packed={a['logicalPath']:a['archivePath'] for a in assets['packedFiles']}
        assert all(a in z.namelist() for a in packed.values())
        assert all(v['meshPath'] in packed for l in links.values() for v in [l['visual'],*l['visualBodies']] if v['type']=='mesh')
        content=json.loads(z.read('library/all-file-contents.json'));root=ET.fromstring(content['vesper_inner_frame.urdf'])
        assert len(root.findall('joint'))==64
        for side,sign in [('left',1),('right',-1)]:
            for digit in ('thumb','index','middle','ring','little'):
                for part in ('proximal','middle','distal'): assert f'{side}_{digit}_{part}_joint' in joints
            item=root.find(f"joint[@name='{side}_thumb_proximal_joint']/origin")
            assert math.isclose(float(item.attrib['rpy'].split()[0]),sign*.65)
        assert all(set(f['pose'])<=set(joints) for f in json.loads(content['origin/animation.json'])['frames'])
    with zipfile.ZipFile(Path(directory)/'Vesper-Modeling-Kit.zip') as z:
        assert z.testzip() is None
        assert {'Vesper-Inner-Frame.originproj','Vesper-Armor-Brief.md','Vesper-Inner-Reference.obj','Vesper-Inner-Reference.mtl','Vesper-Joint-Landmarks.json'}==set(z.namelist())
        data=json.loads(z.read('Vesper-Joint-Landmarks.json'));points={x['name']:x for x in data['joints']}
        assert len(points)==64 and points['left_hip_yaw_joint']['position_m']==[0,.105,-.06]
        assert len(z.read('Vesper-Inner-Reference.obj'))>100_000
        assert 'SIMULATION' in z.read('Vesper-Armor-Brief.md').decode().upper()
    print('Inner frame topology, pose, assets, URDF and hand-off kit passed.')
