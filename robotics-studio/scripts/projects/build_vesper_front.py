#!/usr/bin/env python3
"""Reference-projected Vesper original form, independently rigged.

The supplied front illustration is sampled onto depth-shaped and
individually articulated mesh shells. Back/hidden surfaces are estimates. This
is a visual simulation prototype, not an engineered or walking robot.
Requires Pillow (pip install Pillow). Units: metres, kg, radians.
"""
import json, math, sys
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from PIL import Image, ImageDraw
from build_vesper import vec, make_urdf, PALETTE
from build_vesper_rebuild import Vesper, sub, add

OUT = Path(sys.argv[1] if len(sys.argv)>1 else '.')
REFERENCE = Path(sys.argv[2]) if len(sys.argv)>2 else Path(__file__).with_name('reference')/'vesper_front.webp'
OUT.mkdir(parents=True,exist_ok=True)
SIZE=565.0
# Root is at the center of the pelvis; default floor lies about 1m below it.
def W(x,y,depth=0):return (depth,(x-432)/SIZE,(530-y)/SIZE)
def mirror(points):return [(864-x,y) for x,y in points]
IMG=Image.open(REFERENCE).convert('RGB')
# Remove only near-neutral pale pixels connected to the outside canvas. This
# suppresses background accidentally included along segmented silhouettes,
# while keeping the enclosed pale armor and markings.
rgb=IMG.load(); bg=Image.new('L',IMG.size); values=bytearray(IMG.width*IMG.height)
for yy in range(IMG.height):
 for xx in range(IMG.width):
  c=rgb[xx,yy]
  if min(c)>=205 and max(c)-min(c)<=3:values[yy*IMG.width+xx]=255
bg.frombytes(bytes(values));ImageDraw.floodfill(bg,(0,0),128,thresh=0);BG=bg.load()
if IMG.size!=(864,1152):raise ValueError('The front reference must be 864 x 1152 pixels')
# Distinct material buckets reproduce drawn markings without depending on UV or
# texture support in the project importer. Colored triangles are real meshes.
Q=IMG.quantize(colors=28,method=Image.Quantize.MEDIANCUT,dither=Image.Dither.NONE)
raw=Q.getpalette()
for i in range(28):PALETTE[f'paint{i}']='#%02x%02x%02x'%tuple(raw[3*i:3*i+3])
PALETTE.update({'frame':'#1b1a1d','joint':'#48464a','back':'#19171b','brand':'#e7e4e5'})

class Front(Vesper):
 def __init__(self):
  super().__init__();self.v='front_reference';self.world={};self.world['pelvis']=W(432,530)
 def part(self,name,mass,pixel,size,center=(0,0,0),collision=True):
  self.link(name,mass,size,center,collision);self.world[name]=W(*pixel)
 def connect(self,name,parent,child,axis,limits,effort):
  self.joint(name,parent,child,sub(self.world[child],self.world[parent]),axis,limits,effort)
 def rig(self):
  P=self.part;J=self.connect
  P('pelvis',9.0,(432,530),(.16,.17,.14),(0,0,.06))
  P('waist_yaw',.3,(432,462),(.04,.04,.04),collision=False);J('waist_yaw_joint','pelvis','waist_yaw',(0,0,1),(-.7,.7),100)
  P('waist_roll',.3,(432,446),(.04,.04,.04),collision=False);J('waist_roll_joint','waist_yaw','waist_roll',(1,0,0),(-.4,.4),100)
  P('torso',14,(432,417),(.17,.17,.23),(0,0,.11));J('waist_pitch_joint','waist_roll','torso',(0,1,0),(-.55,.55),120)
  P('neck_yaw',.3,(432,287),(.04,.04,.04),collision=False);J('neck_yaw_joint','torso','neck_yaw',(0,0,1),(-1,1),18)
  P('neck_roll',.2,(432,282),(.035,.035,.035),collision=False);J('neck_roll_joint','neck_yaw','neck_roll',(1,0,0),(-.3,.3),12)
  P('head',2.8,(432,272),(.13,.14,.18),(0,0,.08));J('neck_pitch_joint','neck_roll','head',(0,1,0),(-.5,.5),18)
  for side,flip in [('left',False),('right',True)]:
   def xy(x,y):return (864-x if flip else x,y)
   def name(s):return f'{side}_{s}'
   P(name('hip_yaw'),.35,xy(388,530),(.045,.045,.045),collision=False);J(name('hip_yaw_joint'),'pelvis',name('hip_yaw'),(0,0,1),(-.7,.7),140)
   P(name('hip_roll'),.35,xy(388,530),(.045,.045,.045),collision=False);J(name('hip_roll_joint'),name('hip_yaw'),name('hip_roll'),(1,0,0),(-.55,.55),140)
   P(name('thigh'),6.0,xy(388,530),(.13,.11,.26),(0,0,-.17));J(name('hip_pitch_joint'),name('hip_roll'),name('thigh'),(0,1,0),(-1.5,1),180)
   P(name('shin'),4.8,xy(365,701),(.12,.10,.50),(0,0,-.245));J(name('knee_joint'),name('thigh'),name('shin'),(0,1,0),(-.05,2.1),180)
   P(name('ankle'),.35,xy(344,1021),(.04,.04,.04),collision=False);J(name('ankle_pitch_joint'),name('shin'),name('ankle'),(0,1,0),(-.65,.65),100)
   P(name('foot'),2.1,xy(344,1021),(.23,.12,.105),(.045,0,-.065));J(name('ankle_roll_joint'),name('ankle'),name('foot'),(1,0,0),(-.45,.45),100)
   # Fully articulated T-pose arms: all link axes are in the shared rest frame.
   P(name('shoulder_pitch'),.25,xy(380,327),(.04,.04,.04),collision=False);J(name('shoulder_pitch_joint'),'torso',name('shoulder_pitch'),(0,1,0),(-2.2,2.2),50)
   P(name('shoulder_roll'),.25,xy(380,327),(.04,.04,.04),collision=False);J(name('shoulder_roll_joint'),name('shoulder_pitch'),name('shoulder_roll'),(1,0,0),(-2,2),50)
   P(name('upper_arm'),2.5,xy(380,327),(.10,.20,.10),(0,(-1 if not flip else 1)*.10,0));J(name('shoulder_yaw_joint'),name('shoulder_roll'),name('upper_arm'),(0,0,1),(-1.8,1.8),45)
   P(name('forearm'),1.8,xy(244,331),(.09,.19,.09),(0,(-1 if not flip else 1)*.09,0));J(name('elbow_joint'),name('upper_arm'),name('forearm'),(0,0,1),(-2.2,2.2),45)
   P(name('wrist_roll'),.12,xy(126,333),(.035,.035,.035),collision=False);J(name('wrist_roll_joint'),name('forearm'),name('wrist_roll'),(0,1,0),(-1.4,1.4),12)
   P(name('wrist_pitch'),.12,xy(126,333),(.035,.035,.035),collision=False);J(name('wrist_pitch_joint'),name('wrist_roll'),name('wrist_pitch'),(1,0,0),(-.8,.8),12)
   P(name('hand'),.5,xy(115,333),(.05,.07,.045),(0,(-1 if not flip else 1)*.032,0));J(name('wrist_yaw_joint'),name('wrist_pitch'),name('hand'),(0,0,1),(-1,1),10)
   # Individually linked fingers are modeled as small 3D jointed phalanges.
   for digit,base,tip in [('index',(91,330),(26,333)),('middle',(92,336),(41,353)),('ring',(96,341),(63,364)),('little',(101,344),(82,371)),('thumb',(110,345),(77,366))]:
    parent=name('hand')
    for i,segment in enumerate(('proximal','middle','distal')):
     f=i/3; pix=(base[0]+(tip[0]-base[0])*f,base[1]+(tip[1]-base[1])*f); mid=(base[0]+(tip[0]-base[0])*(i+.5)/3,base[1]+(tip[1]-base[1])*(i+.5)/3)
     link=name(digit+'_'+segment); P(link,.035,xy(*pix),(.014,.025,.014),collision=False);J(link+'_joint',parent,link,(0,0,1),(-.1,1.2),2);parent=link
     a=sub(W(*xy(*pix)),self.world[link]); b=sub(W(*xy(base[0]+(tip[0]-base[0])*(i+1)/3,base[1]+(tip[1]-base[1])*(i+1)/3)),self.world[link])
     self.cylinder(link,'frame',a,b,.0075,r2=.0065,sides=16)
     self.sphere(link,'joint',a,(.008,.008,.008),12,8)
  return self
 def paint(self,link,polygon,depth=.05,bulge=.025,step=3):
  """Extruded silhouette + shaped colored front sampled from the reference."""
  mask=Image.new('1',IMG.size);ImageDraw.Draw(mask).polygon(polygon,fill=1)
  x0,y0,x1,y1=mask.getbbox();p=mask.load();colors=Q.load();origin=self.world[link]
  cx=(x0+x1)/2;rx=max(1,(x1-x0)/2)
  # Smooth a 3D convex surface in depth; rear and perimeter are closed mesh.
  def point(x,y,front):
   convex=max(0,1-((x-cx)/rx)**2)
   return sub(W(x,y,(depth+bulge*convex) if front else -depth*.75),origin)
  cells=set()
  for y in range(y0,y1,step):
   for x in range(x0,x1,step):
    xx=min(x+step//2,863);yy=min(y+step//2,1151)
    if p[xx,yy] and BG[xx,yy] != 128:cells.add((x,y))
  for x,y in cells:
   corners=[(x,y),(x+step,y),(x+step,y+step),(x,y+step)]
   f=[point(a,b,True) for a,b in corners];b=[point(a,c,False) for a,c in corners]
   t=self.mesh[(link,f'paint{colors[min(x+step//2,863),min(y+step//2,1151)]}')]
   # MuJoCo compiles visual meshes as convex hulls: give each color group
   # real depth rather than exporting coplanar, zero-volume triangles.
   inner=[(v[0]-.001,v[1],v[2]) for v in f]
   t.extend(((f[0],f[1],f[2]),(f[0],f[2],f[3]),(inner[0],inner[2],inner[1]),(inner[0],inner[3],inner[2])))
   back=self.mesh[(link,'back')];back.extend(((b[0],b[2],b[1]),(b[0],b[3],b[2])))
   for k,(dx,dy) in enumerate(((0,-step),(step,0),(0,step),(-step,0))):
    if (x+dx,y+dy) not in cells:
     n=(k+1)%4;back.extend(((f[k],b[k],b[n]),(f[k],b[n],f[n])))
 def geometry(self):
  self.rig()
  # Tight segmentation follows the supplied front-view silhouette; each
  # component is separately parented to the relevant articulated link.
  self.paint('head',[(379,101),(406,171),(422,129),(451,157),(484,101),(473,180),(522,165),(493,190),(519,196),(491,207),(515,208),(477,233),(481,248),(464,243),(458,256),(443,267),(436,278),(428,276),(416,263),(405,257),(402,247),(386,252),(390,237),(347,216),(376,215),(340,204),(374,200),(350,174),(385,189)],.055,.038,2)
  self.paint('torso',[(394,279),(412,291),(432,299),(451,289),(469,280),(481,308),(488,347),(475,375),(458,390),(452,414),(445,447),(432,466),(418,446),(410,416),(404,391),(389,374),(376,347),(383,306)],.065,.043,3)
  self.paint('pelvis',[(397,435),(411,443),(432,460),(453,443),(466,435),(496,453),(481,474),(484,544),(463,577),(445,569),(432,560),(419,569),(401,577),(380,544),(383,474),(368,453)],.064,.04,3)
  for side,flip in [('left',False),('right',True)]:
   def pts(p):return mirror(p) if flip else p
   def paint(part,poly,d=.04,b=.02,step=3):self.paint(f'{side}_{part}',pts(poly),d,b,step)
   # Shoulder, upper arm, elbow, pointed forearm shell and palm.
   paint('upper_arm',[(292,259),(338,261),(360,275),(373,266),(387,276),(381,313),(366,338),(349,358),(322,345),(311,341),(298,349),(264,345),(261,314),(295,307)],.055,.035)
   paint('forearm',[(238,315),(253,314),(267,319),(267,344),(251,350),(237,347),(222,349),(201,368),(183,368),(148,365),(133,365),(117,303),(120,291),(204,309),(258,302),(239,318),(226,330),(270,367),(232,363),(204,350)],.04,.027)
   paint('hand',[(118,325),(116,346),(103,352),(89,347),(83,339),(88,327),(99,324)],.032,.018,2)
   # Skirt is attached to pelvis, not to the legs; it is visual-only.
   self.paint('pelvis',pts([(380,452),(402,467),(388,544),(379,608),(349,685),(305,705),(305,661),(275,676),(291,637),(281,622),(297,568),(311,500),(325,468),(342,454),(339,471)]),.038,.035,3)
   paint('thigh',[(388,501),(403,517),(404,579),(395,645),(384,681),(363,690),(346,681),(343,648),(351,609),(351,565),(367,530)],.045,.025)
   paint('shin',[(365,679),(382,700),(389,730),(401,711),(404,753),(414,789),(405,846),(397,901),(387,966),(397,1004),(389,1027),(370,1029),(350,1010),(330,1029),(308,1018),(305,986),(282,952),(293,891),(306,829),(317,766),(326,719),(338,743),(346,718),(352,691)],.04,.035,3)
   paint('foot',[(307,975),(326,989),(342,965),(361,985),(381,1002),(394,1027),(397,1048),(397,1059),(389,1066),(382,1076),(370,1084),(355,1087),(340,1091),(325,1095),(315,1097),(302,1089),(288,1084),(278,1080),(288,1060),(281,1034),(292,1000)],.055,.032)
   # Mesh cylinders provide actual volume around moving mechanical joints.
   for name,pos,axis,r in [('hip_yaw',(388,530),(0,0,1),.024),('shin',(365,701),(0,1,0),.023),('forearm',(244,331),(0,1,0),.023)]:
    link=f'{side}_{name}';p=sub(W(*( (864-pos[0],pos[1]) if flip else pos)),self.world[link]);self.motor(link,p,axis,r,.038)
  # ORIGIN mark on the breast, built out of tiny extruded glyph geometry.
  font={'O':['111','101','101','101','111'],'R':['110','101','110','101','101'],'I':['111','010','010','010','111'],'G':['111','100','101','101','111'],'N':['101','111','111','111','101']}
  for k,ch in enumerate('ORIGIN'):
   for row,line in enumerate(font[ch]):
    for col,pixel in enumerate(line):
     if pixel=='1':
      point=sub(W(421+(4*k+col)*.9,370+row*.95,.116),self.world['torso']);self.box('torso','brand',point,(.001,.0013,.0013))
  return self

def write():
 r=Front().geometry();assets=r.finish();urdf=make_urdf(r);name='vesper_front_reference.urdf';path=OUT/'Vesper-Front-Reference.originproj';triangles=sum(map(len,r.mesh.values()))
 robot={'name':'vesper_front_reference','links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
 transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
 workspace={'name':'Vesper — Front Reference','transform':transform,'components':{'vesper':{'id':'vesper','name':robot['name'],'sourceFile':name,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
 manifest={'version':'3.0','metadata':{'name':'Vesper — Front Reference','lastModified':'2026-12-06T00:00:00.000Z'},'entries':{'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}}
 amap={'availableFiles':[{'name':name,'format':'urdf'}],'selectedFileName':name,'packedFiles':[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]}
 pose={'left_elbow_joint':.3,'right_elbow_joint':-.3,'left_knee_joint':.25,'right_knee_joint':.25}
 animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':pose},{'time':2,'pose':{}}]}
 note=f'''# Vesper — Front Reference\n\nA reference-projected 3D visual prototype using the front image supplied by the user. Front colors and markings are sampled from that image onto separately articulated, depth-shaped mesh shells; sides and backs are approximations, not a recovered 3D model. Includes {len(r.joints)} revolute joints and {triangles:,} triangles. The default pose is the supplied T-pose. ORIGIN branding is on the chest.\n\nSIMULATION ONLY: masses, inertias, contact shapes, joint limits, torque limits, and geometry are approximations. The armor has no collision geometry and may intersect. This file has no validated balance or walking controller; it is not a hardware design. Do not use for physical robots without qualified engineering and safety review.\n'''
 code={'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print("Vesper reference prototype: simulation only.")\n'},{'path':'README.md','content':note}],'entry':'main.py','buildSources':[],'includeDirs':[]}
 contents={name:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps(code)}
 with ZipFile(path,'w',ZIP_DEFLATED,compresslevel=6) as z:
  for p,obj in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',amap),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(obj,indent=2))
  z.writestr('README.md',note);z.writestr('output/'+name,urdf);z.writestr('library/files/'+name,urdf)
  for p,b in assets.items():z.writestr('assets/files/'+p,b);z.writestr('output/'+p,b)
 print(path,'links',len(r.links),'joints',len(r.joints),'meshes',len(assets),'triangles',triangles,'mass',round(sum(l['inertial']['mass'] for l in r.links.values()),2))
if __name__=='__main__':write()
