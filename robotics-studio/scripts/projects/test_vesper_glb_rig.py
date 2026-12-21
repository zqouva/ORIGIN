#!/usr/bin/env python3
"""Structural, fidelity, fixed-base joint and floating-base MuJoCo checks.

Requires numpy, mujoco and studio npm dependencies. Native MuJoCo tests use
only authored collision primitives; visual GLBs are non-colliding and stripped.
"""
import json, math, struct, subprocess, sys, tempfile, xml.etree.ElementTree as ET
from pathlib import Path
from zipfile import ZipFile
import mujoco
import numpy as np
ROOT=Path(__file__).resolve().parents[3]; STUDIO=ROOT/'robotics-studio'
PROJECT=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else ROOT/'Vesper-GLB-Articulated.originproj'; SRC=ROOT/'google_drive/vesper.glb'

def parseglb(data):
 magic,version,size=struct.unpack_from('<III',data); n,tag=struct.unpack_from('<II',data,12)
 assert magic==0x46546c67 and version==2 and size==len(data) and tag==0x4e4f534a
 doc=json.loads(data[20:20+n]); b=20+n+8
 def arr(i):
  a=doc['accessors'][i];v=doc['bufferViews'][a['bufferView']]; width={'VEC2':2,'VEC3':3,'SCALAR':1}[a['type']]; dtype={5126:'<f4',5125:'<u4'}[a['componentType']]
  return np.frombuffer(data,dtype=dtype,count=a['count']*width,offset=b+v.get('byteOffset',0)+a.get('byteOffset',0)).reshape(-1,width)
 return doc,arr

with ZipFile(PROJECT) as z:
 state=json.loads(z.read('workspace/state.json')); robot=state['components']['vesper']['robot']; links=robot['links']; joints=robot['joints']
 assets=json.loads(z.read('assets/manifest.json'))['packedFiles'];assert len(assets)==15 and len(links)==32 and len(joints)==31
 assert {j['childLinkId'] for j in joints.values()}==set(links)-{robot['rootLinkId']}
 assert all(j['type']=='revolute' and j['limit']['effort']>0 and j['limit']['lower']<j['limit']['upper'] for j in joints.values())
 origins={robot['rootLinkId']:np.array([0.,0.,.65])}
 while len(origins)<len(links):
  prior=len(origins)
  for j in joints.values():
   if j['parentLinkId'] in origins:
    p=j['origin']['xyz'];origins[j['childLinkId']]=origins[j['parentLinkId']]+np.array([p['x'],p['y'],p['z']])
  assert len(origins)>prior
 out_uv=[];out_pos=[];triangle_count=0
 for entry in assets:
  path=entry['logicalPath'];linkname=path.removeprefix('meshes/vesper_').removesuffix('.glb');data=z.read(entry['archivePath']);doc,arr=parseglb(data)
  assert len(doc['images'])==3 and all(i['mimeType']=='image/jpeg' for i in doc['images'])
  idx=arr(3).reshape(-1);triangle_count+=len(idx)//3
  out_uv.append(arr(2)[idx].reshape(-1,6));out_pos.append((arr(0)[idx].reshape(-1,3,3)+origins[linkname]).reshape(-1,9))
 assert triangle_count==499840
 if SRC.exists():
  doc,arr=parseglb(SRC.read_bytes()); idx=arr(3).reshape(-1);source=arr(0)[idx];source_pos=np.column_stack((source[:,1],source[:,0],-source[:,2])).reshape(-1,9);source_uv=arr(2)[idx].reshape(-1,6)
  a=np.concatenate(out_uv);b=np.concatenate(out_pos)
  def order(x):return np.lexsort(tuple(x[:,i] for i in reversed(range(x.shape[1]))))
  i=order(a);j=order(source_uv);assert np.array_equal(a[i],source_uv[j]);assert np.max(np.abs(b[i]-source_pos[j]))<1e-6
  print('All original triangles, UVs and rest-pose positions match (within 1 µm).')
 with tempfile.TemporaryDirectory(prefix='vesper-glb-test-') as temp:
  tmp=Path(temp);(tmp/'robot.json').write_text(json.dumps(robot));subprocess.run([str(STUDIO/'node_modules/.bin/tsx'),str(STUDIO/'scripts/projects/export_mujoco_probe.ts'),str(tmp/'robot.json'),str(tmp/'robot.xml')],cwd=STUDIO,check=True)
  tree=ET.parse(tmp/'robot.xml');root=tree.getroot()
  for parent in root.iter():
   for child in list(parent):
    if (child.tag=='geom' and child.get('group')=='1') or (child.tag=='mesh' and child.get('file','').endswith('.glb')):parent.remove(child)
  path=str(tmp/'collision-only.xml');tree.write(path);model=mujoco.MjModel.from_xml_path(path);data=mujoco.MjData(model)
  # Ground the neutral model at the same 2 mm clearance as the browser preview.
  data.qpos[2]+=.647;mujoco.mj_forward(model,data)
  contacts=[]
  for c in data.contact[:data.ncon]:
   a,b=(int(model.geom_bodyid[c.geom1]),int(model.geom_bodyid[c.geom2]))
   if a and b and c.dist< -1e-6:contacts.append((mujoco.mj_id2name(model,mujoco.mjtObj.mjOBJ_BODY,a),mujoco.mj_id2name(model,mujoco.mjtObj.mjOBJ_BODY,b),round(float(c.dist),6)))
  print('Initial self penetrations:',contacts)
  assert not contacts
  for mode in ('passive','neutral_pd'):
   data=mujoco.MjData(model);data.qpos[2]+=.647;mujoco.mj_forward(model,data);fall=None
   ids=list(range(1,model.njnt));qa=model.jnt_qposadr[ids];va=model.jnt_dofadr[ids];effort=np.array([joints[mujoco.mj_id2name(model,mujoco.mjtObj.mjOBJ_JOINT,k)]['limit']['effort'] for k in ids])
   body=mujoco.mj_name2id(model,mujoco.mjtObj.mjOBJ_BODY,'pelvis')
   for _ in range(round(4/model.opt.timestep)):
    if mode=='neutral_pd':data.qfrc_applied[va]=np.clip(-100*data.qpos[qa]-10*data.qvel[va],-effort,effort)
    mujoco.mj_step(model,data);up=float(data.xmat[body].reshape(3,3)[2,2])
    if fall is None and (data.qpos[2]<.35 or up<math.cos(math.radians(45))):fall=float(data.time)
   assert np.isfinite(data.qpos).all() and np.isfinite(data.qvel).all()
   print(mode,'first fall',fall,'final root z',round(float(data.qpos[2]),3),'upright cosine',round(up,3))
  # A fixed-base, gravity-free impulse confirms every hinge actually affects
  # the dynamics. This is not a balance or gait test.
  body=root.find('./worldbody/body');body.remove(body.find('freejoint'));ET.SubElement(root,'option',{'gravity':'0 0 0'});tree.write(path)
  model=mujoco.MjModel.from_xml_path(path);failed=[]
  for k in range(model.njnt):
   data=mujoco.MjData(model);adr=int(model.jnt_dofadr[k]);q=int(model.jnt_qposadr[k]);data.qfrc_applied[adr]=.25
   for step in range(20):mujoco.mj_step(model,data)
   if not np.isfinite(data.qpos).all() or abs(data.qpos[q])<1e-5:failed.append(mujoco.mj_id2name(model,mujoco.mjtObj.mjOBJ_JOINT,k))
  print('Fixed-base hinges tested:',model.njnt,'failed:',failed);assert not failed
