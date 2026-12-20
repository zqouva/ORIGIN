#!/usr/bin/env python3
"""Parametric Vesper detailed-form project generator; no external model or weights.
Dimensions/metres and masses/inertias are concept approximations, not hardware.
"""
import json, math, sys
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from build_vesper import Robot, vec, origin, none, make_urdf, PALETTE

OUT=Path(sys.argv[1] if len(sys.argv)>1 else '.')
OUT.mkdir(parents=True,exist_ok=True)
PALETTE.update({'gmetal':'#6b6874','black':'#101016','ivory':'#dcdade','ruby':'#780c2e','silver':'#aaaab1','glass':'#e5e7ef'})

def cross(a,b): return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def add(a,b):return tuple(x+y for x,y in zip(a,b))
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def mul(a,s):return tuple(x*s for x in a)
def unit(a):
 n=math.sqrt(sum(x*x for x in a));return tuple(x/n for x in a)

class Detailed(Robot):
 def __init__(self,v): super().__init__(v);self.triangle_count=0
 def bevel(self,link,material,x0,x1,poly,inset=.12):
  # A faceted bevel around the front face of a hand-shaped armor polygon.
  signed=sum(poly[i][0]*poly[(i+1)%len(poly)][1]-poly[(i+1)%len(poly)][0]*poly[i][1] for i in range(len(poly)))
  if signed<0:poly=poly[::-1]
  cy=sum(p[0] for p in poly)/len(poly);cz=sum(p[1] for p in poly)/len(poly)
  a=[(x0,y,z) for y,z in poly];b=[(x1-.004,y,z) for y,z in poly]
  c=[(x1,cy+(y-cy)*(1-inset),cz+(z-cz)*(1-inset)) for y,z in poly]
  t=self.mesh[(link,material)];n=len(poly)
  for i in range(1,n-1):t.extend(((a[0],a[i+1],a[i]),(c[0],c[i],c[i+1])))
  for i in range(n):
   j=(i+1)%n;t.extend(((a[i],a[j],b[j]),(a[i],b[j],b[i]),(b[i],b[j],c[j]),(b[i],c[j],c[i])))
 def cylinder(self,link,material,p0,p1,r0,r1=None,sides=24):
  sides=max(48,sides)  # round machined surfaces, not faceted low-poly placeholders
  r1=r0 if r1 is None else r1;axis=unit(sub(p1,p0));tmp=(0,0,1) if abs(axis[2])<.9 else (1,0,0);u=unit(cross(axis,tmp));v=cross(axis,u)
  ring=lambda p,r,i: add(p,add(mul(u,r*math.cos(i*math.tau/sides)),mul(v,r*math.sin(i*math.tau/sides))))
  t=self.mesh[(link,material)]
  for i in range(sides):
   a,b,c,d=ring(p0,r0,i),ring(p0,r0,i+1),ring(p1,r1,i+1),ring(p1,r1,i)
   t.extend(((a,b,c),(a,c,d),(p0,b,a),(p1,d,c)))
 def wire(self,link,material,points,r=.002):
  for a,b in zip(points,points[1:]):self.cylinder(link,material,a,b,r,sides=12)
 def bolt(self,link,x,y,z,r=.004):
  self.cylinder(link,'silver',(x,y,z),(x+.003,y,z),r,sides=24)
  self.cylinder(link,'shadow',(x+.0031,y,z),(x+.0035,y,z),r*.45,sides=12)
 def strip(self,link,material,x,y0,z0,y1,z1,width=.002):
  dy=y1-y0;dz=z1-z0;mag=math.hypot(dy,dz);ny=-dz/mag*width/2;nz=dy/mag*width/2
  self.prism(link,material,x,x+.001,[(y0+ny,z0+nz),(y1+ny,z1+nz),(y1-ny,z1-nz),(y0-ny,z0-nz)])
 def detail(self):
  # Keep independently framed major joints/inertias but remodel every visual.
  self.build();self.mesh.clear()
  for l in self.links.values():l['visual']=none();l['visualBodies']=[]
  # A yaw/roll/pitch neck; move the existing pitch parent to a roll link.
  self.link('neck_roll',.15,collision=False)
  self.joint('neck_roll_joint','neck_yaw','neck_roll',(0,0,0),(1,0,0),(-.35,.35),8)
  self.joints['neck_pitch_joint']['parentLinkId']='neck_roll'
  # Add a third wrist axis before each palm, a separately articulated toe, and
  # replace four single-link fingers with five 3-segment digits on each hand.
  for side,sign in [('left',1),('right',-1)]:
   for q in range(1,5):
    del self.links[f'{side}_finger_{q}'];del self.joints[f'{side}_finger_{q}_joint']
   hand=f'{side}_hand';wrist=f'{side}_wrist'
   self.link(f'{side}_wrist_yaw',.12,collision=False)
   self.joints[f'{side}_wrist_pitch_joint']['childLinkId']=f'{side}_wrist_yaw'
   self.joint(f'{side}_wrist_yaw_joint',f'{side}_wrist_yaw',hand,(0,0,0),(0,0,1),(-1.1,1.1),10)
   self.link(f'{side}_toe',.24,(.07,.10,.035),(.032,0,-.055))
   self.joint(f'{side}_toe_joint',f'{side}_foot',f'{side}_toe',(.15,0,0),(0,1,0),(-.2,.6),20)
   # Four fingers each have proximal, middle, distal flexion axes.
   for q,fname in enumerate(('index','middle','ring','little')):
    y=(q-1.5)*.021;parent=hand
    for k,segment in enumerate(('proximal','middle','distal')):
     link=f'{side}_{fname}_{segment}';length=(.042,.034,.025)[k];z= -.09 if k==0 else -(.042,.034)[k-1]
     self.link(link,(.045,.03,.02)[k],(.018,.016,length),(0,0,-length/2),False)
     self.joint(link+'_joint',parent,link,(0,y if k==0 else 0,z),(0,1,0),(0,1.35),2,3)
     parent=link
   parent=hand
   for k,seg in enumerate(('proximal','middle','distal')):
    link=f'{side}_thumb_{seg}';length=(.033,.028,.023)[k]
    self.link(link,(.05,.035,.025)[k],(.018,.016,length),(0,0,-length/2),False)
    self.joint(link+'_joint',parent,link,((-.002 if k==0 else 0),sign*.050 if k==0 else 0, -.04 if k==0 else -(.033,.028)[k-1]),(0,1,0),(0,1.2),2,3)
    if k==0:self.joints[link+'_joint']['origin']['rpy']['r']=sign*.65
    parent=link
  B=self.box;P=self.bevel;S=self.sphere;C=self.cylinder;W=self.wire
  dual=self.v=='dual'
  # Waist housing and overlapping groin/hip armor.
  S('pelvis','black',(0,0,0),(.092,.145,.085),32,20)
  P('pelvis','carbon',-.09,.085,[(-.14,.075),(.14,.075),(.13,-.055),(.08,-.10),(0,-.12),(-.08,-.10),(-.13,-.055)])
  P('pelvis','white',.086,.106,[(-.095,.067),(.095,.067),(.077,-.062),(0,-.13),(-.077,-.062)],.10)
  P('pelvis','red',.108,.114,[(-.044,.018),(0,-.065),(.044,.018),(0,-.007)],.06)
  for sign in (-1,1):
   S('pelvis','steel',(0,sign*.112,-.07),(.065,.06,.068),24,16)
   # Long, tapered layered skirt plates, mounted on the waist.
   P('pelvis','black',-.09,.035,[(sign*.09,-.04),(sign*.19,-.02),(sign*.255,-.29),(sign*.205,-.36),(sign*.12,-.28)],.07)
   P('pelvis','ruby',.036,.045,[(sign*.13,-.075),(sign*.185,-.055),(sign*.238,-.29),(sign*.19,-.31)],.09)
   P('pelvis','white',.046,.052,[(sign*.13,-.055),(sign*.16,-.05),(sign*.197,-.24),(sign*.17,-.22)],.08)
   self.bolt('pelvis',.054,sign*.152,-.085);self.bolt('pelvis',.054,sign*.18,-.19)
  C('waist_yaw_link','gmetal',(0,0,-.025),(0,0,.045),.065,sides=40)
  C('waist_yaw_link','shadow',(0,0,.025),(0,0,.038),.071,sides=40)
  # Narrow mechanical torso, layered sharp breastplate, ribbing and ORIGIN text.
  P('torso','black',-.085,.075,[(-.13,.30),(-.10,.345),(.10,.345),(.13,.30),(.103,.14),(.071,.025),(-.071,.025),(-.103,.14)],.06)
  S('torso','steel',(-.015,0,.06),(.075,.085,.06),28,18)
  for z in (.06,.085,.11,.135):
   C('torso','gmetal',(-.008,-.09,z),(-.008,.09,z),.008,sides=24)
  P('torso','white',.077,.105,[(-.16,.30),(-.11,.35),(.11,.35),(.16,.30),(.10,.19),(.04,.155),(0,.135),(-.04,.155),(-.10,.19)],.09)
  P('torso','black',.107,.116,[(-.12,.265),(0,.205),(.12,.265),(.085,.195),(0,.155),(-.085,.195)],.07)
  P('torso','ruby',.118,.122,[(-.025,.238),(0,.19),(.025,.238),(0,.225)],.10)
  for sign in (-1,1):
   P('torso','white',.082,.11,[(sign*.045,.16),(sign*.092,.18),(sign*.079,.09),(sign*.035,.055)],.1)
   P('torso','red',.112,.117,[(sign*.043,.14),(sign*.067,.15),(sign*.053,.08),(sign*.032,.07)],.08)
   self.strip('torso','steel',.123,sign*.03,.32,sign*.092,.29,.002)
   for z in (.085,.11,.135):self.bolt('torso',.12,sign*.052,z,.0025)
   P('torso','carbon',-.08,.05,[(sign*.10,.33),(sign*.165,.36),(sign*.14,.26),(sign*.095,.24)],.1)
  glyphs={'O':['111','101','101','101','111'],'R':['110','101','110','101','101'],'I':['111','010','010','010','111'],'G':['111','100','101','101','111'],'N':['101','111','111','111','101']}
  for k,ch in enumerate('ORIGIN'):
   for row,line in enumerate(glyphs[ch]):
    for col,bit in enumerate(line):
     if bit=='1':B('torso','shadow',(.126,-.046+(k*4+col)*.0038,.315-row*.004),(.002,.003,.003))
  # Neck bellows and helmet shell; sharply inset face, fins and eye slits.
  C('neck_yaw','gmetal',(0,0,-.04),(0,0,.035),.04,sides=40)
  for z in (-.027,-.015,-.003,.009,.021):C('neck_yaw','shadow',(0,0,z),(0,0,z+.004),.043,sides=32)
  S('head','black',(-.018,0,.12),(.075,.083,.115),32,20)
  P('head','carbon',-.06,.068,[(-.075,.19),(-.055,.24),(.055,.24),(.075,.19),(.06,.08),(0,.005),(-.06,.08)],.06)
  P('head','white',.069,.095,[(-.06,.18),(-.04,.225),(0,.24),(.04,.225),(.06,.18),(.04,.055),(0,.006),(-.04,.055)],.10)
  P('head','shadow',.096,.102,[(-.052,.165),(0,.132),(.052,.165),(.035,.083),(0,.038),(-.035,.083)],.08)
  P('head','red',.103,.109,[(-.025,.17),(0,.135),(.025,.17),(0,.035)],.06)
  for sign in (-1,1):
   # Multiple depth-separated crest blades, not a single extruded silhouette.
   P('head','black',-.08,.012,[(sign*.018,.21),(sign*.045,.34),(sign*.078,.21),(sign*.115,.29),(sign*.108,.17),(sign*.17,.205),(sign*.13,.10),(sign*.075,.07)],.05)
   P('head','carbon',.013,.035,[(sign*.045,.22),(sign*.064,.315),(sign*.080,.20),(sign*.12,.24),(sign*.105,.16),(sign*.145,.18),(sign*.10,.105)],.05)
   P('head','white',.038,.049,[(sign*.030,.215),(sign*.057,.30),(sign*.071,.205),(sign*.095,.19),(sign*.065,.155)],.06)
   P('head','blue' if dual and sign<0 else 'red',.110,.114,[(sign*.006,.145),(sign*.052,.164),(sign*.039,.137),(sign*.012,.127)],.05)
   P('head','glass',.115,.118,[(sign*.013,.145),(sign*.042,.156),(sign*.029,.142)],.05)
   self.strip('head','ruby',.11,sign*.029,.095,sign*.013,.053,.003)
   C('head','gmetal',(-.01,sign*.078,.12),(-.01,sign*.09,.12),.024,sides=32)
  if dual:
   P('head','blue',.119,.124,[(-.056,.17),(-.005,.145),(-.005,.085),(-.038,.11)],.08)
   P('head','red',.119,.124,[(.005,.145),(.056,.17),(.038,.11),(.005,.085)],.08)
   for i in range(48):
    a=i*math.tau/48;b=(i+1)*math.tau/48
    C('head','white' if i%5 else 'red',(.12*math.sin(a),.12*math.cos(a),.35),(.12*math.sin(b),.12*math.cos(b),.35),.004,sides=10)
  for side,sign in [('left',1),('right',-1)]:
   a=f'{side}_hip_yaw';b=f'{side}_hip_roll';t=f'{side}_thigh';k=f'{side}_shin';foot=f'{side}_foot';toe=f'{side}_toe';upper=f'{side}_upper_arm';fore=f'{side}_forearm';hand=f'{side}_hand'
   # Concentric joints with actuator-like cases and bolt rings.
   for link,center,r in [(a,(0,0,0),.055),(b,(0,0,0),.05),(t,(0,0,-.345),.062),(k,(0,0,-.345),.05),(upper,(0,sign*.015,-.25),.047),(fore,(0,0,-.245),.042)]:
    x,y,z=center;C(link,'shadow',(x,y-.045,z),(x,y+.045,z),r,sides=32);C(link,'gmetal',(x,y+sign*.045,z),(x,y+sign*.054,z),r*.78,sides=32);C(link,'silver',(x,y+sign*.054,z),(x,y+sign*.057,z),r*.33,sides=32)
    for i in range(8):
     a1=i*math.tau/8;C(link,'silver',(x+r*.6*math.sin(a1),y+sign*.057,z+r*.6*math.cos(a1)),(x+r*.6*math.sin(a1),y+sign*.059,z+r*.6*math.cos(a1)),.0025,sides=10)
   # Narrow powered thighs with floating white front and red flank planes.
   P(t,'black',-.065,.05,[(-.055,-.015),(.055,-.015),(.065,-.20),(.044,-.335),(-.044,-.335),(-.065,-.20)],.08)
   P(t,'white',.052,.077,[(-.056,-.045),(-.038,-.025),(.05,-.025),(.065,-.20),(.035,-.29),(0,-.33),(-.055,-.22)],.1)
   P(t,'ruby',.079,.086,[(sign*.018,-.06),(sign*.056,-.075),(sign*.059,-.20),(sign*.033,-.25)],.1)
   self.strip(t,'shadow',.088,sign*.01,-.075,sign*.01,-.24,.003)
   for z in (-.08,-.13,-.18):self.bolt(t,.09,sign*.042,z,.003)
   # Layered ankle-to-knee shin plates, blade-like lateral fins and fine seams.
   P(k,'black',-.06,.05,[(-.054,-.02),(.054,-.02),(.07,-.20),(.049,-.335),(-.049,-.335),(-.07,-.20)],.08)
   P(k,'white',.052,.082,[(-.055,-.025),(.055,-.025),(.078,-.18),(.068,-.29),(.044,-.33),(-.048,-.33),(-.07,-.23)],.09)
   P(k,'black',.084,.091,[(sign*.012,-.065),(sign*.052,-.08),(sign*.055,-.24),(sign*.024,-.29)],.08)
   P(k,'blue' if dual and sign<0 else 'red',.093,.099,[(sign*.021,-.09),(sign*.044,-.105),(sign*.043,-.235),(sign*.026,-.255)],.07)
   P(k,'white',-.025,.045,[(sign*.055,-.06),(sign*.095,-.085),(sign*.12,-.245),(sign*.075,-.30),(sign*.056,-.22)],.08)
   if dual:P(k,'blue' if sign<0 else 'red',.046,.053,[(sign*.075,-.08),(sign*.113,-.11),(sign*.10,-.25),(sign*.078,-.26)],.08)
   for z in (-.08,-.14,-.20,-.26):self.bolt(k,.103,sign*.055,z,.0027)
   # Tiny segmented unit number on the outer calf armor.
   number={'0':['111','101','101','101','111'],'9':['111','101','111','001','111']}
   for num,ch in enumerate('09'):
    for row,line in enumerate(number[ch]):
     for col,bit in enumerate(line):
      if bit=='1':B(k,'shadow',(.105,sign*(.06+(num*4+col)*.0024),-.12-row*.0024),(.0015,.0019,.0019))
   # Solid foot and a separately hinged toe rocker.
   P(foot,'black',-.08,.14,[(-.06,-.015),(.06,-.015),(.06,-.082),(-.06,-.082)],.1)
   P(foot,'white',.06,.145,[(-.06,-.025),(0,.005),(.06,-.025),(.055,-.075),(-.055,-.075)],.1)
   P(toe,'black',0,.075,[(-.058,-.04),(.058,-.04),(.058,-.085),(-.058,-.085)],.1)
   P(toe,'white',.076,.10,[(-.056,-.045),(0,-.005),(.056,-.045),(.055,-.085),(-.055,-.085)],.08)
   P(toe,'red',.101,.105,[(-.014,-.048),(0,-.015),(.014,-.048),(0,-.075)],.06)
   # Dense multilayered shoulder, showing a recognizable cross insignia.
   P(upper,'black',-.055,.05,[(sign*-.035,.06),(sign*.10,.10),(sign*.15,-.035),(sign*.07,-.24),(sign*-.04,-.22)],.06)
   P(upper,'carbon',-.055,.045,[(sign*.06,.08),(sign*.19,.19),(sign*.18,.02),(sign*.11,-.10),(sign*.065,-.08)],.07)
   P(upper,'white',.052,.09,[(sign*-.02,.07),(sign*.11,.11),(sign*.16,.035),(sign*.14,-.06),(sign*.07,-.145),(sign*-.02,-.07)],.1)
   P(upper,'white',.07,.095,[(sign*.09,.08),(sign*.18,.18),(sign*.16,.03),(sign*.14,-.02)],.08)
   self.cross(upper,'red',.099,sign*.065,-.008,.065)
   for y,z in [(sign*.02,.045),(sign*.12,.06),(sign*.11,-.05)]:self.bolt(upper,.102,y,z,.003)
   # Gauntlet: front plates, edge fins, articulated-looking pistons and vent details.
   P(fore,'black',-.052,.05,[(-.05,-.015),(.05,-.015),(.065,-.20),(.037,-.245),(-.045,-.245),(-.065,-.20)],.08)
   P(fore,'white',.052,.09,[(sign*-.058,-.02),(sign*.065,-.025),(sign*.085,-.18),(sign*.055,-.235),(sign*-.07,-.22)],.1)
   P(fore,'red',.092,.099,[(sign*.028,-.05),(sign*.059,-.065),(sign*.071,-.18),(sign*.043,-.19)],.1)
   P(fore,'black',-.05,.04,[(sign*.055,-.03),(sign*.105,-.07),(sign*.11,-.215),(sign*.06,-.24)],.05)
   for z in (-.08,-.105,-.13,-.155):self.strip(fore,'steel',.101,sign*-.03,z,sign*-.006,z-.012,.002)
   for z in (-.05,-.19):self.bolt(fore,.102,sign*.045,z,.003)
   W(fore,'gmetal',[(-.038,sign*.04,-.02),(-.05,sign*.065,-.08),(-.05,sign*.06,-.17),(-.035,sign*.04,-.22)],.003)
   C(f'{side}_wrist','gmetal',(0,0,-.015),(0,0,.025),.033,sides=32)
   # Palm armor and independently jointed knuckles, fingers and thumb.
   P(hand,'black',-.04,.035,[(-.047,-.015),(.047,-.015),(.047,-.075),(.033,-.095),(-.04,-.095)],.08)
   P(hand,'white',.037,.047,[(-.04,-.015),(.04,-.015),(.035,-.07),(.0,-.085),(-.035,-.07)],.08)
   for q,fname in enumerate(('index','middle','ring','little','thumb')):
    for seg,length in zip(('proximal','middle','distal'),(.042,.034,.025) if fname!='thumb' else (.033,.028,.023)):
     link=f'{side}_{fname}_{seg}'
     C(link,'gmetal',(0,-.009,0),(0,.009,0),.009,sides=20)
     P(link,'carbon',-.009,.009,[(-.008,-.004),(.008,-.004),(.008,-length*.78),(.005,-length),(-.005,-length),(-.008,-length*.78)],.08)
     P(link,'white' if seg=='proximal' else 'steel',.010,.013,[(-.007,-.007),(.007,-.007),(.006,-length*.77),(-.006,-length*.77)],.12)
     if seg=='distal':P(link,'ruby' if dual else 'shadow',.014,.017,[(-.006,-length*.65),(.006,-length*.65),(0,-length*1.1)],.06)
   if dual:
    P('pelvis','blue' if sign<0 else 'red',-.03,.058,[(sign*.17,-.12),(sign*.27,-.14),(sign*.32,-.45),(sign*.22,-.35)],.06)
  return self

def write(variant):
 r=Detailed(variant).detail();assets=r.finish();urdf=make_urdf(r)
 label='Vesper 09 — '+('Dual' if variant=='dual' else 'Original')+' Detailed'
 filename='Vesper-Dual-Detailed.originproj' if variant=='dual' else 'Vesper-Original-Detailed.originproj'
 name='vesper_'+variant+'_detailed.urdf'
 robot={'name':'vesper_'+variant+'_detailed','links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
 transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
 workspace={'name':label,'transform':transform,'components':{'vesper':{'id':'vesper','name':robot['name'],'sourceFile':name,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
 manifest={'version':'3.0','metadata':{'name':label,'lastModified':'2026-12-06T00:00:00.000Z'},'entries':{'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}}
 amap={'availableFiles':[{'name':name,'format':'urdf'}],'selectedFileName':name,'packedFiles':[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]}
 triangles=sum(len(t) for t in r.mesh.values())
 notice=f'''# {label}\n\nA procedurally modeled, detailed ORIGIN interpretation of the user's two-dimensional Vesper concept reference. The original and dual form are separate projects, not a transformable mechanism. The references do not specify enough to recover exact mechanical dimensions, hidden surfaces or materials, so this is not claimed to be an exact reconstruction. Geometry, URDF and code are included.\n\nIncludes {len(r.joints)} editable revolute joints: a three-axis waist, three-axis neck, shoulder/hip chains, elbows, three-axis wrists, knees, ankles, hinged toes, and 15 finger joints per hand. Visual geometry contains {triangles:,} triangles, layered armor, inset panels, fasteners, faceted crests, vent details, cables, and an ORIGIN chest mark. The included animation is a simple visual test, not a controller or trained movement.\n\nSIMULATION ONLY: joint frames, ranges, torques, dimensions, masses, inertias and primitive collision boxes are illustrative estimates. This is not CAD, a manufacturable design, a servo/actuator specification, or a structurally complete robot. Fingers and decorative armor have no dedicated collision volumes. Not validated for balance, walking, impacts, self-contact, electronic systems or human safety. Never operate hardware from this project without qualified engineering and independent safety review.\n'''
 pose={'left_elbow_joint':.32,'right_elbow_joint':.32,'left_shoulder_pitch_joint':-.16,'right_shoulder_pitch_joint':-.16}
 for side in ('left','right'):
  for finger in ('index','middle','ring','little','thumb'):
   pose[f'{side}_{finger}_proximal_joint']=.25
   pose[f'{side}_{finger}_middle_joint']=.30
 animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':pose},{'time':2,'pose':{}}]}
 code={'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print("Vesper detailed concept: simulation only; no hardware commands.")\n'},{'path':'README.md','content':notice}],'entry':'main.py','buildSources':[],'includeDirs':[]}
 contents={name:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps(code)}
 with ZipFile(OUT/filename,'w',ZIP_DEFLATED,compresslevel=6) as z:
  for p,obj in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',amap),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(obj,indent=2))
  z.writestr('README.md',notice);z.writestr('output/'+name,urdf);z.writestr('library/files/'+name,urdf)
  for p,b in assets.items():z.writestr('assets/files/'+p,b);z.writestr('output/'+p,b)
 print(f'{OUT/filename}: {len(r.links)} links; {len(r.joints)} joints; {len(assets)} meshes; {triangles:,} triangles')

if __name__=='__main__':
 write('original');write('dual')
