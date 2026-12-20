#!/usr/bin/env python3
"""Structural, asset, joint and archive checks for Vesper sculpt projects."""
import json, math, struct, subprocess, sys, tempfile, xml.etree.ElementTree as ET, zipfile
from pathlib import Path

with tempfile.TemporaryDirectory() as tmp:
    subprocess.run([sys.executable,str(Path(__file__).with_name('build_vesper_sculpt.py')),tmp],check=True)
    for variant in ('Original','Dual'):
        with zipfile.ZipFile(Path(tmp)/f'Vesper-{variant}-Sculpt.originproj') as z:
            assert z.testzip() is None
            robot=json.loads(z.read('workspace/state.json'))['components']['vesper']['robot']
            links,joints=robot['links'],robot['joints']
            assert len(links)==65 and len(joints)==64
            assert {j['childLinkId'] for j in joints.values()}==set(links)-{'pelvis'}
            reached={'pelvis'}
            for _ in links:reached.update(j['childLinkId'] for j in joints.values() if j['parentLinkId'] in reached)
            assert reached==set(links)
            assert all(j['parentLinkId'] in links and j['type']=='revolute' and j['limit']['lower']<=0<=j['limit']['upper'] for j in joints.values())
            assert all(l['inertial']['mass']>0 and all(l['inertial']['inertia'][k]>0 for k in ('ixx','iyy','izz')) for l in links.values())
            for side,sign in [('left',1),('right',-1)]:
                for digit in ('thumb','index','middle','ring','little'):
                    for part in ('proximal','middle','distal'):assert f'{side}_{digit}_{part}_joint' in joints
                assert f'{side}_toe_joint' in joints and f'{side}_wrist_yaw_joint' in joints
            assets=json.loads(z.read('assets/manifest.json'));meshes={a['logicalPath']:a['archivePath'] for a in assets['packedFiles']}
            assert all(a in z.namelist() for a in meshes.values())
            assert all(v['meshPath'] in meshes for l in links.values() for v in [l['visual'],*l['visualBodies']] if v['type']=='mesh')
            triangles=0
            for asset in meshes.values():
                data=z.read(asset);n=struct.unpack_from('<I',data,80)[0];assert len(data)==84+n*50 and n>0
                triangles+=n
            assert triangles>40000
            contents=json.loads(z.read('library/all-file-contents.json'));root=ET.fromstring(contents[assets['selectedFileName']]);assert len(root.findall('joint'))==64
            for side,sign in [('left',1),('right',-1)]:
                item=root.find(f"joint[@name='{side}_thumb_proximal_joint']/origin");assert math.isclose(float(item.get('rpy').split()[0]),sign*.65)
            assert all(set(f['pose'])<=set(joints) for f in json.loads(contents['origin/animation.json'])['frames'])
            print(variant, 'links, joints, URDF, assets and', triangles, 'triangles passed.')
