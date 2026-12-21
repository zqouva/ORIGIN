#!/usr/bin/env python3
"""Build a simulation prototype from the user's original, self-contained Vesper GLB.

Requires numpy and Pillow. This partitions source triangles along existing edges;
no triangles are removed. The joints and inertial/collision shapes are inferred,
not measurements of a physical robot. Supply the original GLB as an argument.
"""
import io, json, struct, sys, hashlib
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import numpy as np
from PIL import Image
_argv=sys.argv
sys.argv=[sys.argv[0]]  # build_vesper initializes its own output directory on import
from build_vesper import Robot, vec, origin, make_urdf
sys.argv=_argv

SRC=Path(sys.argv[1]) if len(sys.argv)>1 else Path('google_drive/vesper.glb')
OUT=Path(sys.argv[2]) if len(sys.argv)>2 else Path('Vesper-GLB-Articulated.originproj')
PERFORMANCE = '--performance' in sys.argv[3:]
COLOR_SIZE, DETAIL_SIZE = (1024, 256) if PERFORMANCE else (2048, 512)
EXPECTED='33443b1bcbd1da0f996a6b509c9b7eca2df5c23468b09b630215eda946f4c654'
raw=SRC.read_bytes()
if hashlib.sha256(raw).hexdigest()!=EXPECTED: raise ValueError('Not the inspected Vesper GLB; refusing to apply its specific segmentation.')
magic,version,total=struct.unpack_from('<III',raw)
json_len,chunk=struct.unpack_from('<II',raw,12)
if (magic,version,total,chunk)!=(0x46546c67,2,len(raw),0x4e4f534a):raise ValueError('Invalid GLB')
d=json.loads(raw[20:20+json_len]); binstart=20+json_len+8
views=d['bufferViews']
def array(view,dtype,shape):
 v=views[view];return np.frombuffer(raw,dtype=dtype,count=int(np.prod(shape)),offset=binstart+v['byteOffset']).reshape(shape).copy()
pos=array(0,'<f4',(317502,3)); norm=array(1,'<f4',(317502,3));uv=array(2,'<f4',(317502,2));tri=array(3,'<u4',(499840,3))
# Source mesh + node rotation + Y-up-to-robot Z-up + turn to robot X-forward.
# The net mapping has determinant +1, preserving triangle winding and normals.
pos=np.column_stack((pos[:,1],pos[:,0],-pos[:,2])).astype('<f4')
norm=np.column_stack((norm[:,1],norm[:,0],-norm[:,2])).astype('<f4')
# Keep all three source textures. Resizing and JPEG recompression
# make separately embedded GLBs practical; the source UVs are unchanged.
images=[]
for image_index,view in enumerate(views[4:7]):
 data=raw[binstart+view['byteOffset']:binstart+view['byteOffset']+view['byteLength']]
 size=COLOR_SIZE if image_index==1 else DETAIL_SIZE
 im=Image.open(io.BytesIO(data)).convert('RGB').resize((size,size),Image.Resampling.LANCZOS)
 buf=io.BytesIO();im.save(buf,format='JPEG',quality=94,subsampling=0,optimize=True);images.append(buf.getvalue())

r=Robot('glb_articulated');world={}
def part(name,mass,p,size=(.03,.03,.03),center=(0,0,0),collision=False):
 r.link(name,mass,size,center,collision);world[name]=p
def joint(name,parent,child,axis,limits,effort):
 r.joint(name,parent,child,tuple(world[child][i]-world[parent][i] for i in range(3)),axis,limits,effort)
part('pelvis',5.0,(0,0,.65),(.105,.135,.075),(0,0,-.005),True)
part('waist_yaw',.25,(0,0,.725));joint('waist_yaw_joint','pelvis','waist_yaw',(0,0,1),(-.65,.65),45)
part('waist_roll',.20,(0,0,.725));joint('waist_roll_joint','waist_yaw','waist_roll',(1,0,0),(-.3,.3),45)
part('torso',8.0,(0,0,.725),(.10,.14,.14),(0,0,.08),True);joint('waist_pitch_joint','waist_roll','torso',(0,1,0),(-.45,.5),50)
part('neck_yaw',.12,(0,0,.935));joint('neck_yaw_joint','torso','neck_yaw',(0,0,1),(-.9,.9),8)
part('head',1.2,(0,0,.935),(.085,.10,.12),(0,0,.07),True);joint('neck_pitch_joint','neck_yaw','head',(0,1,0),(-.45,.45),8)
for side,sign in [('left',1),('right',-1)]:
 def name(s):return f'{side}_{s}'
 def P(n,m,p,size=(.03,.03,.03),center=(0,0,0),collision=False):part(name(n),m,p,size,center,collision)
 def J(n,a,b,axis,limits,effort):joint(name(n), name(a) if a not in ('pelvis','torso') else a,name(b),axis,limits,effort)
 hip=(0,sign*.08,.64);knee=(0,sign*.091,.425);ankle=(0,sign*.10,.115)
 P('hip_pitch',.20,hip);J('hip_pitch_joint','pelvis','hip_pitch',(0,1,0),(-1.5,1),90)
 P('hip_roll',.20,hip);J('hip_roll_joint','hip_pitch','hip_roll',(1,0,0),(-.55,.55),90)
 P('thigh',3.0,hip,(.075,.07,.17),(0,0,-.12),True);J('hip_yaw_joint','hip_roll','thigh',(0,0,1),(-.7,.7),70)
 P('shin',2.3,knee,(.065,.065,.27),(0,0,-.145),True);J('knee_joint','thigh','shin',(0,1,0),(-.05,2.1),100)
 P('ankle',.2,ankle);J('ankle_pitch_joint','shin','ankle',(0,1,0),(-.6,.6),50)
 P('foot',.9,ankle,(.13,.075,.09),(.01,0,-.065),True);J('ankle_roll_joint','ankle','foot',(1,0,0),(-.4,.4),50)
 shoulder=(0,sign*.13,.85);elbow=(0,sign*.245,.85);wrist=(0,sign*.365,.85)
 P('shoulder_pitch',.15,shoulder);J('shoulder_pitch_joint','torso','shoulder_pitch',(0,1,0),(-2,2),25)
 P('shoulder_roll',.15,shoulder);J('shoulder_roll_joint','shoulder_pitch','shoulder_roll',(1,0,0),(-1.6,1.6),25)
 P('upper_arm',.9,shoulder,(.055,.085,.055),(0,sign*.055,0),True);J('shoulder_yaw_joint','shoulder_roll','upper_arm',(0,0,1),(-1.5,1.5),20)
 P('forearm',.65,elbow,(.05,.09,.05),(0,sign*.06,0),True);J('elbow_joint','upper_arm','forearm',(1,0,0),(-1.8,1.8),20)
 P('wrist_roll',.08,wrist);J('wrist_roll_joint','forearm','wrist_roll',(0,1,0),(-1.2,1.2),6)
 P('wrist_pitch',.08,wrist);J('wrist_pitch_joint','wrist_roll','wrist_pitch',(1,0,0),(-.7,.7),6)
 P('hand',.25,wrist,(.035,.055,.035),(0,sign*.03,0),False);J('wrist_yaw_joint','wrist_pitch','hand',(0,0,1),(-.8,.8),6)

# Source triangles remain whole: this yields identical rest-pose geometry and
# follows existing edges. Region boundaries and pivots are manually estimated.
center=pos[tri].mean(axis=1);side=np.where(center[:,1]>=0,'left','right');lat=np.abs(center[:,1]);height=center[:,2]
names=np.full(len(tri),'pelvis',dtype='<U24')
head=(height>=.925)&(lat<.14);names[head]='head'
torso=(height>=.725)&~head;names[torso]='torso'
arm=(height>.77)&(lat>.085)&~head
for i,(s,lo,hi,link) in enumerate([('left',.085,.245,'upper_arm'),('left',.245,.365,'forearm'),('left',.365,9,'hand'),('right',.085,.245,'upper_arm'),('right',.245,.365,'forearm'),('right',.365,9,'hand')]):
 names[arm&(side==s)&(lat>=lo)&(lat<hi)]=s+'_'+link
leg=(height<.65)|((height<.725)&(lat>.105))
for s in ('left','right'):
 for lo,hi,link in [(0,.115,'foot'),(.115,.425,'shin'),(.425,2,'thigh')]:
  names[leg&(side==s)&(height>=lo)&(height<hi)]=s+'_'+link

# A valid independent GLB per link. Shared textures are embedded per piece so
# ORIGIN projects remain self-contained with no remote or external dependencies.
def glb_for(indices,offset):
 ids,inv=np.unique(indices.ravel(),return_inverse=True); p=(pos[ids]-np.asarray(offset,dtype=np.float32)).astype('<f4');n=norm[ids];t=uv[ids];ix=inv.astype('<u4')
 binary=bytearray();bv=[]
 def add(data,target=None):
  while len(binary)%4:binary.append(0)
  out={'buffer':0,'byteOffset':len(binary),'byteLength':len(data)}
  if target:out['target']=target
  binary.extend(data);bv.append(out);return len(bv)-1
 for a in (p,n,t):add(a.tobytes(),34962)
 add(ix.tobytes(),34963)
 for im in images:add(im)
 access=[{'bufferView':0,'componentType':5126,'count':len(p),'type':'VEC3','min':p.min(axis=0).astype(float).tolist(),'max':p.max(axis=0).astype(float).tolist()},
         {'bufferView':1,'componentType':5126,'count':len(n),'type':'VEC3'}, {'bufferView':2,'componentType':5126,'count':len(t),'type':'VEC2'}, {'bufferView':3,'componentType':5125,'count':len(ix),'type':'SCALAR'}]
 material=d['materials'][0].copy();material.pop('extensions',None)
 doc={'asset':{'version':'2.0','generator':'ORIGIN Vesper GLB rig'},'scene':0,'scenes':[{'nodes':[0]}], 'nodes':[{'mesh':0}],
      'meshes':[{'primitives':[{'attributes':{'POSITION':0,'NORMAL':1,'TEXCOORD_0':2},'indices':3,'material':0}]}],
      'materials':[material],'textures':d['textures'],'images':[{'bufferView':i+4,'mimeType':'image/jpeg'} for i in range(3)],'samplers':d['samplers'],
      'accessors':access,'bufferViews':bv,'buffers':[{'byteLength':len(binary)}]}
 while len(binary)%4:binary.append(0)
 js=json.dumps(doc,separators=(',',':')).encode();js+=b' '*((-len(js))%4)
 return struct.pack('<III',0x46546c67,2,12+8+len(js)+8+len(binary))+struct.pack('<II',len(js),0x4e4f534a)+js+struct.pack('<II',len(binary),0x004e4942)+binary
assets={}
for name in sorted(set(names)):
 triangles=tri[names==name];path=f'meshes/vesper_{name}.glb';assets[path]=glb_for(triangles,world[name]);
 r.links[name]['visual']={'type':'mesh','dimensions':vec((1,1,1)),'color':'#ffffff','origin':origin(),'meshPath':path}
 print(name,len(triangles),'triangles')
assert sum(np.count_nonzero(names==name) for name in set(names))==len(tri)
robot={'name':'vesper_glb_articulated','links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
name='vesper_glb_articulated.urdf';title='Vesper — GLB Articulated' + (' Performance' if PERFORMANCE else '')
workspace={'name':title,'transform':transform,'components':{'vesper':{'id':'vesper','name':robot['name'],'sourceFile':name,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
manifest={'version':'3.0','metadata':{'name':title,'lastModified':'2026-12-06T00:00:00.000Z'},'entries':{'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}}
assets_manifest={'availableFiles':[{'name':name,'format':'urdf'}],'selectedFileName':name,'packedFiles':[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]}
# Do not insert a white URDF material over the GLB's embedded textures.
urdf=make_urdf(r).replace('    <material name="ffffff"><color rgba="1.0 1.0 1.0 1"/></material>\n','')
animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':{'left_elbow_joint':.45,'right_elbow_joint':-.45,'left_knee_joint':.25,'right_knee_joint':.25}},{'time':2,'pose':{}}]}
notice=f'''# {title}\n\nUses the supplied Vesper GLB, partitioned into {len(assets)} textured rigid visual sections. All {len(tri):,} source triangles are retained in the rest pose. The base-color texture was resized from 4096 to {COLOR_SIZE} pixels; normal and metallic/roughness textures were resized to {DETAIL_SIZE} pixels, and all were recompressed. Joints are an independently built G1-inspired articulated tree; source has no skeleton. Pivots and partitions are inferred, not ground truth. Fingers are rigid with each hand.\n\nSIMULATION PROTOTYPE ONLY: collision boxes, masses, inertias, limits and effort values are estimates; armor is visual-only and can intersect during movement. MuJoCo physics uses simplified convex hulls; the viewer overlays the textured visual parts when they load. The model is not a tested hardware design. No stable balance or walking is claimed.\n'''
code={'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print("Simulation prototype only; no hardware commands.")\n'},{'path':'README.md','content':notice}],'entry':'main.py','buildSources':[],'includeDirs':[]}
contents={name:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps(code)}
with ZipFile(OUT,'w',ZIP_DEFLATED,compresslevel=6) as z:
 for p,obj in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',assets_manifest),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(obj,indent=2))
 z.writestr('README.md',notice);z.writestr('library/files/'+name,urdf)
 for p,b in assets.items():z.writestr('assets/files/'+p,b)
print(OUT,'size',OUT.stat().st_size,'links',len(r.links),'joints',len(r.joints),'mass',round(sum(v['inertial']['mass'] for v in r.links.values()),2),'meshes',len(assets))
