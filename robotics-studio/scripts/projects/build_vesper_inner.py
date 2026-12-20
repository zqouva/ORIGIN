#!/usr/bin/env python3
"""Build Vesper's editable *concept* inner rig and neutral-pose fit reference.
This deliberately does not claim engineering, manufacturing or hardware safety.
"""
import json, math, sys
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from build_vesper import vec, origin, none, make_urdf, PALETTE
from build_vesper_detailed import Detailed

OUT=Path(sys.argv[1] if len(sys.argv)>1 else '.')
OUT.mkdir(parents=True,exist_ok=True)

BRIEF='''# Vesper: art shells + articulated inner frame

## The division
The ORIGIN project is a **simulation-only fitting rig**, not a manufactured
or hardware-validated drivetrain. The geometry represents the envelope of a
possible inner frame. The small circular details are visual placeholders,
not engineered hole patterns. Masses, inertia, joint limits, effort values,
collision shapes and link dimensions are provisional estimates.

Tencent's model should produce the exterior sculpt only. It should not be
expected to generate an armature, real motors, mechanisms, mounting interfaces,
accurate clearances or working joints. The generated mesh must be reviewed,
segmented and fitted to the inner rig; simply importing an unmodified full-body
mesh will not make the armor move with the joints.

## Main prompt — original black / white / crimson Vesper
Use the supplied original Vesper character sheet as the primary visual reference.
Create a detailed 3D exterior armor sculpt for Vesper, a humanoid combat-sport
robot. Match the reference's long athletic silhouette, sharply layered black and
white armor, deep crimson accents, pointed asymmetrical plate edges, angular
helmet with a narrow white faceplate and crimson facial mark, prominent shoulder
plates with small red crosses, layered waist skirt, large angular forearm armor,
long tapered armored shins, and mechanical-looking fingers. Put a restrained
ORIGIN wordmark on the chest if readable; it can be added after generation.

The result is **exterior art only**, not an engineering model: no internal
skeleton, motors, shafts, rig, real fasteners or simulated joints. Neutral
standing pose with both feet flat, looking forward, straight arms hanging close
to the body with a small gap at the sides, and hands open. Keep the left and right hands, arms and legs distinguishable.
Leave visible separation at the neck, waist, shoulders, elbows, wrists, hips,
knees, ankles and fingers; do not sculpt a continuous solid body across those
joint lines. The stylized plates should visually cover the inner structure without
filling the spaces reserved for it. Preserve thickness visually but do not add
unverifiable interior hardware. Clean textured 3D model, not a drawing, base,
background, floor, extra characters or text panels. No halo, no blue, no wings.

## Dual-form variation
Use the second reference instead: split crimson/blue facial mask and asymmetrical
crimson/blue accents, the delicate ring above the head, and longer trailing skirt
armor. Keep the exact same neutral pose, body proportions, exterior segment
boundaries and inner-frame fit as the original so both forms can be fitted to one
rig. Generate the halo as a separate visual object if the tool supports it.

## Negative prompt (if supported)
Solid fused joints, fused fingers, one-piece solid infill, invented motors,
weapons, extra limbs, extra people, scenic base, clothing fabric, smooth rounded
cartoon proportions, replacement logo, blue accents or halo in the original form.

## What to send back
Export GLB / GLTF with textures if available, otherwise OBJ + MTL + textures in
a ZIP. Keep each visible shell separate when the tool allows it. If it outputs a
single mesh that is fine: send the original file and we will need to segment,
repair and refit it before attaching it to links. Do not rely on generated object
names, pivot placement, real-world scale or automatic joint clearance being right.
Confirm that you have rights to use the reference and generated output under the
model service's terms before publication.

## Fitting reference in this kit
`Vesper-Inner-Frame.originproj` is an articulated 64-joint ORIGIN rig.
`Vesper-Inner-Reference.obj` / `.mtl` is a static neutral-pose frame reference,
not a rig or an actuator design. `Vesper-Joint-Landmarks.json` contains the
rig's joint topology, neutral pivots and axes. Coordinates are in meters,
right-handed: X forward, Y left, Z up, pelvis origin (0, 0, 0). Neutral feet
sit approximately 0.85 m below the pelvis. OBJ local link groups correspond to
ORIGIN link names. The reference's neutral frame is upright with arms down;
AI-generated output must be aligned or re-posed during fitting.

The pivot and motor positions are preliminary; do not manufacture parts from
these files. After receiving the armor, align its scale/pose, segment it by link,
assign a pivot from the landmarks, and check joint motion and mesh intersections.
Rendering-only shells are not collision or inertial geometry. Decide separately
which collision shapes are needed, then validate ranges, clearances, masses,
stability, actuator sizing, electrical/thermal systems and all safety features.
'''

def make_inner():
 r=Detailed('original').detail()
 r.mesh.clear()
 for l in r.links.values():l['visual']=none();l['visualBodies']=[]
 B=r.box;C=r.cylinder;S=r.sphere;W=r.wire
 # Core assemblies are intentionally compact so separate armor can cover them.
 B('pelvis','shadow',(0,0,0),(.11,.19,.105))
 C('pelvis','gmetal',(-.01,-.105,-.045),(-.01,.105,-.045),.046)
 for y in (-.075,.075):
  B('pelvis','steel',(-.015,y,.01),(.12,.018,.08))
  C('pelvis','silver',(.04,y,.045),(.055,y,.045),.008)
 C('waist_yaw_link','gmetal',(0,0,-.025),(0,0,.04),.052)
 C('waist_roll_link','steel',(-.045,0,0),(.045,0,0),.036)
 # Two vertical frame spars and cross braces; not sized for structural loads.
 for y in (-.095,.095):
  W('torso','gmetal',[(-.02,y,.035),(-.025,y,.30),(-.02,y,.34)],.013)
  for z in (.07,.18,.29):C('torso','silver',(-.05,y,z),(.05,y,z),.007)
 for z in (.055,.16,.29):C('torso','steel',(-.02,-.10,z),(-.02,.10,z),.012)
 B('torso','shadow',(-.025,0,.18),(.07,.13,.20))
 C('neck_yaw','gmetal',(0,0,-.035),(0,0,.032),.028)
 C('neck_roll','steel',(-.035,0,0),(.035,0,0),.025)
 B('head','shadow',(-.02,0,.11),(.08,.09,.13))
 C('head','gmetal',(-.035,-.045,.10),(-.035,.045,.10),.025)
 for side,sgn in [('left',1),('right',-1)]:
  hip=f'{side}_hip_yaw';roll=f'{side}_hip_roll';thigh=f'{side}_thigh';shin=f'{side}_shin';ankle=f'{side}_ankle';foot=f'{side}_foot';toe=f'{side}_toe'
  sy=f'{side}_shoulder_pitch';sr=f'{side}_shoulder_roll';upper=f'{side}_upper_arm';fore=f'{side}_forearm';wr=f'{side}_wrist';hand=f'{side}_hand'
  # Compact joint housings on the simulated articulation axes.
  for link,axis,radius in [(hip,'z',.042),(roll,'x',.04),(thigh,'y',.046),(shin,'y',.045),(ankle,'y',.035),(sy,'y',.034),(sr,'x',.033),(upper,'z',.033),(fore,'y',.034),(wr,'z',.025),(f'{side}_wrist_yaw','z',.024)]:
   ends={'x':((-.033,0,0),(.033,0,0)),'y':((0,-.033,0),(0,.033,0)),'z':((0,0,-.033),(0,0,.033))}[axis]
   C(link,'gmetal',*ends,radius)
   # Ring/cover is only a visual stand-in, not a spec for a motor.
   S(link,'shadow',(0,0,0),(.028,.028,.028),24,16)
  for link,length in [(thigh,.35),(shin,.35),(upper,.26),(fore,.25)]:
   for y in (-.028,.028):
    C(link,'steel',(-.012,y,-.025),(-.012,y,-length+.025),.010)
   C(link,'shadow',(-.012,0,-.055),(-.012,0,-length+.055),.021)
   for z in (-.07,-length+.07):C(link,'silver',(-.012,-.038,z),(-.012,.038,z),.007)
  B(foot,'shadow',(.04,0,-.04),(.19,.075,.045));B(toe,'steel',(.03,0,-.055),(.06,.075,.035))
  B(hand,'shadow',(0,0,-.045),(.052,.074,.09))
  for name in ('thumb','index','middle','ring','little'):
   lengths=(.033,.028,.023) if name=='thumb' else (.042,.034,.025)
   for part,length in zip(('proximal','middle','distal'),lengths):
    link=f'{side}_{name}_{part}'
    C(link,'steel',(0,0,-.004),(0,0,-length+.004),.006,sides=16)
    C(link,'gmetal',(0,-.008,0),(0,.008,0),.008,sides=16)
 return r

def mm(A,B):return [[sum(A[i][k]*B[k][j] for k in range(3)) for j in range(3)] for i in range(3)]
def mv(A,v):return [sum(A[i][k]*v[k] for k in range(3)) for i in range(3)]
def plus(a,b):return [a[i]+b[i] for i in range(3)]
def rotation(rpy):
 r,p,y=(rpy[k] for k in ('r','p','y'));cr,sr=math.cos(r),math.sin(r);cp,sp=math.cos(p),math.sin(p);cy,sy=math.cos(y),math.sin(y)
 return [[cy*cp,cy*sp*sr-sy*cr,cy*sp*cr+sy*sr],[sy*cp,sy*sp*sr+cy*cr,sy*sp*cr-cy*sr],[-sp,cp*sr,cp*cr]]
def coordinates(r):
 ident=[[1,0,0],[0,1,0],[0,0,1]];trans={'pelvis':(ident,[0,0,0])};unresolved=list(r.joints.values());landmarks=[]
 while unresolved:
  next_round=[]
  for j in unresolved:
   if j['parentLinkId'] not in trans:next_round.append(j);continue
   R,t=trans[j['parentLinkId']];o=j['origin'];local=[o['xyz'][k] for k in ('x','y','z')];T=plus(t,mv(R,local));RR=mm(R,rotation(o['rpy']));trans[j['childLinkId']]=(RR,T)
   axis=j['axis'];ax=mv(RR,[axis[k] for k in ('x','y','z')]);landmarks.append({'name':j['name'],'parent':j['parentLinkId'],'child':j['childLinkId'],'position_m':T,'axis_world':ax,'limit_rad':[j['limit']['lower'],j['limit']['upper']]})
  if len(next_round)==len(unresolved):raise ValueError('Invalid kinematic graph')
  unresolved=next_round
 return trans,landmarks

def obj_reference(r,trans):
 rows=['# Vesper static neutral reference: meters, +X forward +Y left +Z up','mtllib Vesper-Inner-Reference.mtl'];idx=1
 for (link,color),tris in sorted(r.mesh.items()):
  R,T=trans[link];rows.extend([f'o {link}_{color}',f'usemtl {color}'])
  for tri in tris:
   for vertex in tri:
    p=plus(mv(R,vertex),T);rows.append('v %.7f %.7f %.7f'%tuple(p))
   rows.append(f'f {idx} {idx+1} {idx+2}');idx+=3
 mtl=[]
 for color,hexval in PALETTE.items():
  rgb=[int(hexval[i:i+2],16)/255 for i in (1,3,5)];mtl.extend([f'newmtl {color}','Kd %.5f %.5f %.5f'%tuple(rgb),'illum 2',''])
 return '\n'.join(rows)+'\n','\n'.join(mtl)

def write():
 r=make_inner();trans,landmarks=coordinates(r);obj,mtl=obj_reference(r,trans)
 assets=r.finish();urdf=make_urdf(r);filename='vesper_inner_frame.urdf';label='Vesper 09 — inner fitting frame (concept)'
 robot={'name':'vesper_inner_frame','links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
 transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
 workspace={'name':label,'transform':transform,'components':{'vesper':{'id':'vesper','name':robot['name'],'sourceFile':filename,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
 entries={'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}
 manifest={'version':'3.0','metadata':{'name':label,'lastModified':'2026-12-06T00:00:00.000Z'},'entries':entries}
 amap={'availableFiles':[{'name':filename,'format':'urdf'}],'selectedFileName':filename,'packedFiles':[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]}
 pose={'left_elbow_joint':.35,'right_elbow_joint':.35,'left_shoulder_pitch_joint':-.16,'right_shoulder_pitch_joint':-.16,'left_index_middle_joint':.3,'right_index_middle_joint':.3}
 animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':pose},{'time':2,'pose':{}}]}
 code={'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print("Vesper concept fitting frame: no hardware commands.")\n'},{'path':'README.md','content':BRIEF}],'entry':'main.py','buildSources':[],'includeDirs':[]}
 contents={filename:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps(code)}
 project=OUT/'Vesper-Inner-Frame.originproj'
 with ZipFile(project,'w',ZIP_DEFLATED,compresslevel=6) as z:
  for p,v in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',amap),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(v,indent=2))
  z.writestr('README.md',BRIEF);z.writestr('output/'+filename,urdf);z.writestr('library/files/'+filename,urdf)
  for p,b in assets.items():z.writestr('assets/files/'+p,b);z.writestr('output/'+p,b)
 landmarks_json=json.dumps({'units':'meters','axes':'+X forward, +Y left, +Z up','origin':'pelvis joint frame','zero_pose':'all joint coordinates zero','caution':'preliminary fitting pivots only; not a manufacturing specification','joints':landmarks},indent=2)
 (OUT/'Vesper-Armor-Brief.md').write_text(BRIEF)
 with ZipFile(OUT/'Vesper-Modeling-Kit.zip','w',ZIP_DEFLATED,compresslevel=6) as z:
  z.writestr('Vesper-Armor-Brief.md',BRIEF);z.write(project,'Vesper-Inner-Frame.originproj');z.writestr('Vesper-Inner-Reference.obj',obj);z.writestr('Vesper-Inner-Reference.mtl',mtl);z.writestr('Vesper-Joint-Landmarks.json',landmarks_json)
 print(project,'links',len(r.links),'joints',len(r.joints),'visual meshes',len(assets),'triangles',sum(len(t) for t in r.mesh.values()))
 print(OUT/'Vesper-Modeling-Kit.zip')

if __name__=='__main__':write()
