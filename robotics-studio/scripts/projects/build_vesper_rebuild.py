#!/usr/bin/env python3
"""Vesper 09, original form: independently rebuilt simulation concept.
Procedural mesh geometry and neutral kinematics; not manufacturing CAD.
"""
import json, math, sys
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from build_vesper import Robot, vec, make_urdf, PALETTE

OUT=Path(sys.argv[1] if len(sys.argv)>1 else '.')
OUT.mkdir(parents=True,exist_ok=True)
PALETTE.update({'ink':'#101015','charcoal':'#1d1c22','edge':'#48464d','titanium':'#7c7980','pale':'#e7e5e8','cream':'#c3bec4','wine':'#5c1028','crimson':'#99153b','redlight':'#c03655','eyes':'#ece4eb'})

def add(a,b):return tuple(x+y for x,y in zip(a,b))
def sub(a,b):return tuple(x-y for x,y in zip(a,b))
def mul(a,s):return tuple(x*s for x in a)
def cross(a,b):return (a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0])
def unit(v):
 n=math.sqrt(sum(x*x for x in v));return tuple(x/n for x in v)

class Vesper(Robot):
 def __init__(self):super().__init__('rebuilt')
 def cylinder(self,link,mat,a,b,radius,r2=None,sides=40):
  axis=unit(sub(b,a));ref=(0,0,1) if abs(axis[2])<.9 else (1,0,0);u=unit(cross(axis,ref));v=cross(axis,u);r2=radius if r2 is None else r2
  def pt(p,r,i):return add(p,add(mul(u,r*math.cos(i*math.tau/sides)),mul(v,r*math.sin(i*math.tau/sides))))
  t=self.mesh[(link,mat)]
  for i in range(sides):
   p,q,s,w=pt(a,radius,i),pt(a,radius,i+1),pt(b,r2,i+1),pt(b,r2,i)
   t.extend(((p,q,s),(p,s,w),(a,q,p),(b,w,s)))
 def profile(self,link,mat,rings,sides=16):
  """Closed faceted tapered volume; ring = (z, center-x, center-y, radius-x, radius-y)."""
  def pt(r,i):
   z,x,y,rx,ry=r;a=math.tau*i/sides
   return (x+rx*math.cos(a),y+ry*math.sin(a),z)
  t=self.mesh[(link,mat)]
  for a,b in zip(rings,rings[1:]):
   for i in range(sides):
    p,q,s,w=pt(a,i),pt(a,i+1),pt(b,i+1),pt(b,i)
    t.extend(((p,q,s),(p,s,w)))
  for ring,reverse in ((rings[0],True),(rings[-1],False)):
   z,x,y,_,_=ring;c=(x,y,z)
   for i in range(sides):t.append((c,pt(ring,i+1),pt(ring,i)) if reverse else (c,pt(ring,i),pt(ring,i+1)))
 def panel(self,link,mat,points,depth=.003):
  """3D surface plate with distinct x per point, closed by a thin inward rim."""
  if len(points)<3:return
  # Two-sided flat polygons are visible in both editors; all front triangles are
  # reversed as needed by the viewport. Interior is only a visual shell.
  area=sum(points[i][1]*points[(i+1)%len(points)][2]-points[(i+1)%len(points)][1]*points[i][2] for i in range(len(points)))
  if area<0:points=list(reversed(points))
  front=points;back=[(x-depth,y,z) for x,y,z in points];t=self.mesh[(link,mat)]
  for i in range(1,len(points)-1):t.extend(((front[0],front[i],front[i+1]),(back[0],back[i+1],back[i])))
  for i in range(len(points)):
   j=(i+1)%len(points);t.extend(((front[i],back[i],back[j]),(front[i],back[j],front[j])))
 def ribbon(self,link,mat,a,b,width=.002,depth=.001):
  # Ribbon in the X-facing YZ plane for seams and crisp face insignia.
  dy=b[1]-a[1];dz=b[2]-a[2];length=math.hypot(dy,dz)
  if length<1e-9:return
  ny=-dz/length*width/2;nz=dy/length*width/2
  self.panel(link,mat,[(a[0],a[1]+ny,a[2]+nz),(b[0],b[1]+ny,b[2]+nz),(b[0],b[1]-ny,b[2]-nz),(a[0],a[1]-ny,a[2]-nz)],depth)
 def spike(self,link,mat,base,tip,width,depth):
  axis=unit(sub(tip,base));u=unit(cross(axis,(1,0,0) if abs(axis[0])<.9 else (0,1,0)));v=cross(axis,u)
  ring=[add(base,mul(u,width)),add(base,mul(v,depth)),add(base,mul(u,-width)),add(base,mul(v,-depth))]
  t=self.mesh[(link,mat)]
  for i in range(4):t.append((ring[i],ring[(i+1)%4],tip))
  t.extend(((ring[0],ring[2],ring[1]),(ring[0],ring[3],ring[2])))
 def bolt(self,link,p,r=.0023):
  self.cylinder(link,'titanium',(p[0]-.0008,p[1],p[2]),(p[0]+.001,p[1],p[2]),r,sides=20)
  self.cylinder(link,'ink',(p[0]+.0011,p[1],p[2]),(p[0]+.0015,p[1],p[2]),r*.45,sides=12)
 def motor(self,link,center,axis,r=.04,length=.075):
  p=tuple(center[i]-axis[i]*length/2 for i in range(3));q=tuple(center[i]+axis[i]*length/2 for i in range(3))
  self.cylinder(link,'ink',p,q,r,sides=40)
  for sign in (-1,1):
   a=tuple(center[i]+sign*axis[i]*length*.50 for i in range(3));b=tuple(center[i]+sign*axis[i]*length*.57 for i in range(3));self.cylinder(link,'edge',a,b,r*.78,sides=40)
   c=tuple(center[i]+sign*axis[i]*length*.59 for i in range(3));self.cylinder(link,'titanium',b,c,r*.32,sides=32)
 def skeleton(self):
  L=self.link;J=self.joint
  L('pelvis',6.5,(.14,.20,.14),(0,0,0))
  L('waist_yaw',.35,collision=False);J('waist_yaw_joint','pelvis','waist_yaw',(0,0,.085),(0,0,1),(-.8,.8),80)
  L('waist_roll',.3,collision=False);J('waist_roll_joint','waist_yaw','waist_roll',(0,0,.02),(1,0,0),(-.4,.4),80)
  L('torso',10,(.15,.25,.29),(0,0,.17));J('waist_pitch_joint','waist_roll','torso',(0,0,.02),(0,1,0),(-.5,.6),90)
  L('neck_yaw',.2,collision=False);J('neck_yaw_joint','torso','neck_yaw',(0,0,.355),(0,0,1),(-1.1,1.1),12)
  L('neck_roll',.15,collision=False);J('neck_roll_joint','neck_yaw','neck_roll',(0,0,0),(1,0,0),(-.35,.35),8)
  L('head',2.2,(.11,.12,.17),(0,0,.10));J('neck_pitch_joint','neck_roll','head',(0,0,0),(0,1,0),(-.45,.6),12)
  for side,s in [('left',1),('right',-1)]:
   a=f'{side}_hip_yaw';b=f'{side}_hip_roll';t=f'{side}_thigh';k=f'{side}_shin';an=f'{side}_ankle';f=f'{side}_foot';toe=f'{side}_toe'
   L(a,.3,collision=False);J(a+'_joint','pelvis',a,(0,s*.094,-.055),(0,0,1),(-.8,.8),80)
   L(b,.3,collision=False);J(b+'_joint',a,b,(0,0,0),(1,0,0),(-.65,.65),100)
   L(t,4.5,(.095,.10,.33),(0,0,-.18));J(f'{side}_hip_pitch_joint',b,t,(0,0,0),(0,1,0),(-1.7,1.2),100)
   L(k,3.7,(.09,.095,.34),(0,0,-.18));J(f'{side}_knee_joint',t,k,(0,0,-.36),(0,1,0),(-.1,2.3),110)
   L(an,.3,collision=False);J(f'{side}_ankle_pitch_joint',k,an,(0,0,-.36),(0,1,0),(-.7,.7),55)
   L(f,1.4,(.23,.105,.075),(.055,0,-.04));J(f'{side}_ankle_roll_joint',an,f,(0,0,0),(1,0,0),(-.5,.5),55)
   L(toe,.2,(.06,.09,.03),(.025,0,-.055));J(f'{side}_toe_joint',f,toe,(.14,0,0),(0,1,0),(-.2,.6),20)
   sy=f'{side}_shoulder_pitch';sr=f'{side}_shoulder_roll';up=f'{side}_upper_arm';fore=f'{side}_forearm';wr=f'{side}_wrist';wy=f'{side}_wrist_yaw';hand=f'{side}_hand'
   L(sy,.25,collision=False);J(sy+'_joint','torso',sy,(0,s*.17,.275),(0,1,0),(-2.3,2.3),45)
   L(sr,.25,collision=False);J(sr+'_joint',sy,sr,(0,s*.025,0),(1,0,0),(-1.5,1.5),45)
   L(up,2,(.075,.085,.25),(0,s*.01,-.125));J(f'{side}_shoulder_yaw_joint',sr,up,(0,0,0),(0,0,1),(-1.8,1.8),35)
   L(fore,1.6,(.075,.075,.23),(0,0,-.12));J(f'{side}_elbow_joint',up,fore,(0,s*.01,-.25),(0,1,0),(-.1,2.3),40)
   L(wr,.15,collision=False);J(f'{side}_wrist_roll_joint',fore,wr,(0,0,-.245),(0,0,1),(-1.5,1.5),12)
   L(wy,.12,collision=False);J(f'{side}_wrist_pitch_joint',wr,wy,(0,0,0),(0,1,0),(-.8,.8),12)
   L(hand,.45,(.055,.075,.085),(0,0,-.04));J(f'{side}_wrist_yaw_joint',wy,hand,(0,0,0),(0,0,1),(-1.1,1.1),10)
   for q,digit in enumerate(('index','middle','ring','little','thumb')):
    parent=hand;lengths=(.032,.028,.023) if digit=='thumb' else (.041,.033,.024)
    for i,segment in enumerate(('proximal','middle','distal')):
     link=f'{side}_{digit}_{segment}';length=lengths[i];L(link,(.04,.028,.018)[i],(.014,.014,length),(0,0,-length/2),False)
     y=s*.046 if digit=='thumb' and i==0 else (q-1.5)*.018 if i==0 else 0
     z=-.035 if digit=='thumb' and i==0 else -.079 if i==0 else -lengths[i-1]
     J(link+'_joint',parent,link,((-.003 if digit=='thumb' and i==0 else 0),y,z),(0,1,0),(0,1.3),2,3)
     if digit=='thumb' and i==0:self.joints[link+'_joint']['origin']['rpy']['r']=s*.65
     parent=link
  return self
 def geometry(self):
  self.skeleton();P=self.panel;C=self.cylinder;F=self.profile;M=self.motor;R=self.ribbon;B=self.box;S=self.sphere
  # Pelvis internal mechanism and layered frontal shell.
  F('pelvis','ink',[(-.085,-.012,0,.055,.075),(-.05,-.01,0,.075,.11),(.04,-.01,0,.07,.11),(.075,-.01,0,.055,.08)],24)
  P('pelvis','pale',[(.066,-.07,.055),(.066,.07,.055),(.083,.055,-.04),(.095,0,-.103),(.083,-.055,-.04)],.009)
  P('pelvis','charcoal',[(.085,-.047,.032),(.085,.047,.032),(.099,.036,-.032),(.102,0,-.071),(.099,-.036,-.032)],.004)
  P('pelvis','wine',[(.105,-.022,.02),(.108,0,-.058),(.105,.022,.02),(.109,0,-.001)],.002)
  C('waist_yaw','edge',(0,0,-.01),(0,0,.045),.048,sides=48)
  for z in (.0,.012,.024,.036):C('waist_yaw','ink',(0,0,z),(0,0,z+.004),.052,sides=40)
  M('waist_roll',(0,0,0),(1,0,0),.034,.07)
  # Very dark sculpted torso; nested planes and recessed mechanical abdomen.
  F('torso','ink',[(.015,-.02,0,.045,.055),(.07,-.015,0,.065,.08),(.20,-.01,0,.075,.105),(.30,-.015,0,.065,.115),(.34,-.025,0,.04,.09)],28)
  for z in (.045,.068,.091,.114,.137):
   C('torso','edge',(-.01,-.068,z),(-.01,.068,z),.005,sides=24)
  for s in (-1,1):
   def pts(seq):return [(x,s*y,z) for x,y,z in seq]
   # White collar at the shoulder sweeps down around a black central cavity.
   P('torso','pale',pts([(.052,.012,.302),(.047,.09,.329),(.038,.135,.30),(.058,.11,.245),(.082,.053,.235),(.083,.015,.262)]),.009)
   P('torso','cream',pts([(.083,.015,.262),(.082,.053,.235),(.096,.04,.205),(.096,.008,.22)]),.004)
   P('torso','charcoal',pts([(.097,.008,.22),(.096,.04,.205),(.081,.085,.232),(.075,.09,.18),(.085,.035,.15),(.099,.006,.174)]),.006)
   P('torso','pale',pts([(.077,.088,.18),(.085,.035,.15),(.088,.022,.115),(.075,.06,.103),(.065,.078,.126)]),.005)
   P('torso','wine',pts([(.086,.04,.174),(.09,.061,.184),(.091,.05,.139),(.09,.033,.13)]),.003)
   R('torso','crimson',(.101,s*.014,.245),(.083,s*.085,.29),.002)
   R('torso','cream',(.081,s*.02,.108),(.071,s*.055,.13),.002)
   for y,z in ((.072,.27),(.058,.14),(.045,.102)):self.bolt('torso',(.101,s*y,z),.0019)
   # Collar interlocks; every section is separate from the arm.
   P('torso','ink',pts([(-.035,.08,.30),(-.055,.15,.355),(.005,.15,.295),(.025,.10,.25)]),.006)
  # Discrete brand geometry. Coordinates are intentionally small and subtle.
  font={'O':['111','101','101','101','111'],'R':['110','101','110','101','101'],'I':['111','010','010','010','111'],'G':['111','100','101','101','111'],'N':['101','111','111','111','101']}
  for k,ch in enumerate('ORIGIN'):
   for row,line in enumerate(font[ch]):
    for col,pixel in enumerate(line):
     if pixel=='1':B('torso','pale',(.101,-.027+(4*k+col)*.0023,.291-row*.0024),(.0013,.0018,.0018))
  C('neck_yaw','ink',(0,0,-.018),(0,0,.04),.031,sides=48)
  for z in (-.012,0,.012,.024,.036):C('neck_yaw','edge',(0,0,z),(0,0,z+.003),.034,sides=32)
  M('neck_roll',(0,0,0),(1,0,0),.025,.05)
  # HELMET / FACE: cheek surfaces have different 3D depths. Crown spikes are
  # separately pointed solids, not a flat silhouette or primitive box.
  F('head','ink',[(.015,-.015,0,.035,.035),(.07,-.015,0,.055,.06),(.15,-.018,0,.064,.07),(.215,-.025,0,.052,.06),(.25,-.03,0,.025,.04)],32)
  for s in (-1,1):
   def p(seq):return [(x,s*y,z) for x,y,z in seq]
   # outer white porcelain flange curves around the side towards the chin
   P('head','pale',p([(.062,0,.247),(.049,.043,.257),(.045,.064,.206),(.062,.058,.115),(.079,.032,.038),(.091,0,.012)]),.006)
   # Main mask is a continuous pale, ridged shield. It has no cartoon eyes.
   P('head','pale',p([(.092,0,.236),(.071,.043,.228),(.077,.048,.151),(.086,.029,.071),(.103,0,.025)]),.004)
   P('head','cream',p([(.051,.06,.205),(.065,.07,.18),(.074,.053,.105),(.085,.03,.045),(.084,.043,.12)]),.003)
   P('head','pale',p([(.093,0,.236),(.081,.023,.242),(.073,.043,.228),(.078,.047,.18),(.103,0,.17)]),.002)
   # The crossing diagonals reproduce the crimson X on the white faceplate.
   R('head','crimson',(.112,-s*.036,.18),(.112,s*.035,.105),.011)
   R('head','redlight',(.114,-s*.030,.174),(.114,s*.030,.11),.002)
   R('head','edge',(.106,s*.038,.218),(.108,s*.037,.154),.0012)
   self.bolt('head',(.109,s*.031,.211),.0015)
   # Multiple separate dark swept crown structures, rooted behind the mask.
   for base,tip,w,d in [((-.035,s*.025,.215),(-.06,s*.045,.38),.014,.012),((-.04,s*.035,.21),(-.095,s*.115,.335),.016,.012),((-.045,s*.045,.185),(-.11,s*.16,.245),.016,.011),((-.055,s*.042,.16),(-.15,s*.15,.18),.014,.011),((-.052,s*.03,.14),(-.16,s*.10,.12),.012,.01)]:self.spike('head','ink',base,tip,w*2.0,d*1.4)
   self.spike('head','pale',(.02,s*.027,.215),(.018,s*.052,.305),.008,.006)
   self.spike('head','wine',(-.04,s*.04,.19),(-.105,s*.13,.26),.006,.005)
   # Jagged dark jaw fins frame the narrower pale chin.
   P('head','ink',p([(.094,.032,.103),(.087,.063,.115),(.079,.073,.051),(.093,.044,.078),(.105,.025,.015)]),.004)
   M('head',(-.024,s*.057,.135),(0,1,0),.014,.018)
  # Legs, arms and layered armor. Components are independently parented.
  for side,s in [('left',1),('right',-1)]:
   thigh=f'{side}_thigh';shin=f'{side}_shin';foot=f'{side}_foot';toe=f'{side}_toe';upper=f'{side}_upper_arm';fore=f'{side}_forearm';hand=f'{side}_hand'
   M(f'{side}_hip_yaw',(0,0,0),(0,0,1),.039,.07);M(f'{side}_hip_roll',(0,0,0),(1,0,0),.038,.07)
   # Long side waist plates are mounted at pelvis; this is a visual overlap,
   # not proven clearance through motion.
   def q(seq):return [(x,s*y,z) for x,y,z in seq]
   P('pelvis','ink',q([(-.06,.075,-.02),(-.09,.145,-.01),(-.09,.205,-.13),(-.05,.24,-.34),(-.005,.21,-.39),(.035,.13,-.27),(.045,.10,-.11)]),.012)
   P('pelvis','ink',q([(.075,.085,-.03),(.070,.17,-.03),(.055,.24,-.30),(.06,.205,-.39),(.09,.13,-.32),(.10,.095,-.13)]),.008)
   P('pelvis','wine',q([(.101,.11,-.075),(.080,.175,-.065),(.07,.23,-.29),(.075,.197,-.35),(.105,.14,-.285)]),.006)
   P('pelvis','wine',q([(.037,.125,-.07),(.025,.165,-.05),(.025,.215,-.30),(.03,.19,-.34),(.043,.15,-.26)]),.008)
   P('pelvis','charcoal',q([(.047,.115,-.07),(.042,.14,-.06),(.045,.178,-.26),(.05,.157,-.29)]),.004)
   P('pelvis','pale',q([(.051,.12,-.065),(.05,.133,-.063),(.056,.168,-.245),(.057,.154,-.263)]),.003)
   R('pelvis','crimson',(.058,s*.15,-.11),(.04,s*.20,-.30),.002)
   # Thigh dark frame and narrow faceted white blade.
   F(thigh,'ink',[(-.335,0,0,.038,.04),(-.25,-.005,0,.045,.055),(-.08,-.01,0,.052,.05),(-.02,-.012,0,.046,.045)],24)
   P(thigh,'pale',q([(.045,.006,-.035),(.04,.045,-.045),(.044,.055,-.18),(.06,.026,-.29),(.07,.006,-.33),(.071,-.025,-.25),(.058,-.04,-.12)]),.006)
   P(thigh,'charcoal',q([(.072,.012,-.07),(.055,.045,-.08),(.06,.047,-.18),(.073,.018,-.245)]),.004)
   P(thigh,'wine',q([(.074,.022,-.085),(.06,.043,-.095),(.066,.043,-.18),(.078,.022,-.21)]),.004)
   R(thigh,'pale',(.08,s*.01,-.06),(.078,s*.02,-.27),.002)
   M(thigh,(0,0,-.355),(0,1,0),.047,.085)
   for z in (-.09,-.15,-.21):self.bolt(thigh,(.08,s*.04,z),.002)
   # Large flared greaves: black external volume, asymmetric white inset,
   # diagonal white blade and a separate deep-red edge plate.
   F(shin,'ink',[(-.34,0,0,.044,.045),(-.26,-.02,0,.065,.07),(-.13,-.02,0,.06,.06),(-.02,-.005,0,.044,.045)],28)
   P(shin,'charcoal',q([(.02,.045,-.025),(.0,.10,-.075),(-.005,.125,-.24),(.025,.09,-.33),(.06,.05,-.31),(.065,.04,-.15)]),.008)
   P(shin,'wine',q([(.028,.075,-.065),(.017,.101,-.095),(.02,.118,-.23),(.038,.084,-.29),(.053,.065,-.20)]),.007)
   P(shin,'charcoal',q([(.048,.0,-.035),(.046,.045,-.045),(.045,.065,-.15),(.058,.052,-.24),(.07,.014,-.32),(.074,-.02,-.30),(.059,-.05,-.19),(.051,-.045,-.09)]),.008)
   P(shin,'pale',q([(.068,.0,-.025),(.06,.043,-.04),(.06,.048,-.10),(.073,.016,-.13),(.08,0,-.105)]),.006)
   P(shin,'pale',q([(.078,.038,-.17),(.07,.053,-.19),(.08,.052,-.25),(.091,.017,-.31),(.09,.006,-.29)]),.004)
   P(shin,'ink',q([(.079,.008,-.08),(.063,.045,-.10),(.07,.045,-.21),(.083,.015,-.27),(.084,-.006,-.22)]),.004)
   P(shin,'wine',q([(.086,.019,-.105),(.071,.037,-.12),(.077,.038,-.21),(.088,.02,-.23)]),.004)
   P(shin,'cream',q([(.088,-.035,-.13),(.079,-.02,-.15),(.089,.012,-.25),(.093,-.012,-.29),(.081,-.04,-.22)]),.003)
   for z in (-.08,-.14,-.20,-.27):self.bolt(shin,(.09,s*.04,z),.002)
   M(shin,(0,0,-.355),(0,1,0),.036,.07)
   # Foot core, upper wedges and separate toe: each attached to correct link.
   F(foot,'ink',[(-.075,.045,0,.12,.052),(-.035,.045,0,.11,.05),(.005,.025,0,.06,.038)],24)
   P(foot,'pale',q([(.105,.0,.005),(.07,.048,-.025),(.11,.06,-.07),(.16,.045,-.075),(.17,.0,-.045)]),.006)
   B(toe,'ink',(.028,0,-.055),(.07,.095,.045))
   P(toe,'pale',q([(.07,0,-.017),(.065,.047,-.05),(.08,.045,-.08),(.098,.0,-.075)]),.005)
   P(toe,'wine',q([(.1,0,-.03),(.087,.013,-.052),(.102,0,-.073)]),.002)
   # Shoulder is a compact dark upper arm; asymmetric white angular pauldron.
   M(f'{side}_shoulder_pitch',(0,0,0),(0,1,0),.032,.055);M(f'{side}_shoulder_roll',(0,0,0),(1,0,0),.03,.06)
   F(upper,'ink',[(-.235,-.006,0,.03,.033),(-.17,-.01,0,.035,.04),(-.05,-.01,0,.04,.04),(.015,-.005,0,.038,.036)],24)
   P(upper,'ink',q([(-.055,.025,.05),(-.065,.095,.115),(-.04,.13,.025),(-.02,.105,-.08),(.015,.06,-.13),(.025,.02,-.075)]),.01)
   P(upper,'pale' if side=='right' else 'wine',q([(.028,.0,.06),(.018,.075,.105),(-.005,.12,.025),(.01,.11,-.055),(.045,.045,-.125),(.055,.005,-.075)]),.008)
   P(upper,'cream' if side=='right' else 'charcoal',q([(.045,.045,-.125),(.01,.11,-.055),(.025,.08,-.06),(.052,.035,-.105)]),.004)
   P(upper,'wine' if side=='right' else 'crimson',q([(.056,.04,.015),(.052,.073,.032),(.057,.067,-.015),(.064,.035,-.034)]),.004)
   # White pauldron with crimson cross on one side, maroon on the other.
   if side=='right':
    R(upper,'crimson',(.066,s*.056,.037),(.068,s*.054,-.028),.006)
    R(upper,'crimson',(.067,s*.025,.006),(.063,s*.085,.012),.006)
   self.bolt(upper,(.068,s*.085,.042),.002)
   M(upper,(0,s*.008,-.24),(0,1,0),.035,.065)
   # Oversized asymmetric white shield/gauntlet from the front view.
   if side=='right':
    P(fore,'ink',q([(.008,0.07,-.02),(-.02,0.12,-.08),(-.025,0.15,-.24),(.015,0.12,-.31),(.06,0.06,-.29),(.055,-0.015,-.22)]),.01)
    P(fore,'pale',q([(.03,0.065,-.03),(.005,0.115,-.09),(.005,0.145,-.235),(.03,0.115,-.285),(.065,0.065,-.27),(.065,0.025,-.20)]),.006)
    P(fore,'wine',q([(.071,0.065,-.10),(.049,0.102,-.13),(.047,0.119,-.21),(.072,0.09,-.24),(.079,0.055,-.20)]),.003)
   # Forearm gauntlet has sloped sides instead of a box.
   F(fore,'ink',[(-.225,0,0,.03,.03),(-.17,-.004,0,.04,.048),(-.06,-.006,0,.04,.04),(-.015,-.005,0,.03,.033)],24)
   P(fore,'pale',q([(.025,-.04,-.025),(.026,.038,-.02),(.025,.067,-.16),(.04,.045,-.225),(.06,-.035,-.205),(.052,-.055,-.105)]),.008)
   P(fore,'cream',q([(.06,-.035,-.205),(.04,.045,-.225),(.05,.03,-.185),(.067,-.02,-.175)]),.004)
   P(fore,'wine',q([(.054,.018,-.05),(.042,.042,-.06),(.05,.055,-.16),(.067,.026,-.183)]),.005)
   P(fore,'charcoal',q([(.069,.024,-.073),(.053,.04,-.08),(.06,.05,-.15),(.072,.03,-.16)]),.003)
   for n in range(5):R(fore,'edge',(.07,-s*.035,-.08-n*.018),(.069,-s*.012,-.091-n*.018),.0015)
   for z in (-.05,-.18):self.bolt(fore,(.071,s*.035,z),.002)
   M(fore,(0,0,-.24),(0,1,0),.025,.05)
   C(f'{side}_wrist','edge',(0,0,-.015),(0,0,.02),.024,sides=40)
   # Black mechanical hands, individually jointed at three points per digit.
   F(hand,'ink',[(-.078,-.002,0,.024,.034),(-.045,0,0,.028,.038),(-.01,0,0,.024,.032)],16)
   P(hand,'cream',q([(.025,-.03,-.018),(.025,.03,-.018),(.035,.028,-.055),(.038,0,-.073),(.035,-.028,-.055)]),.004)
   for digit in ('index','middle','ring','little','thumb'):
    lengths=(.032,.028,.023) if digit=='thumb' else (.041,.033,.024)
    for segment,length in zip(('proximal','middle','distal'),lengths):
     link=f'{side}_{digit}_{segment}'
     C(link,'edge',(0,-.007,0),(0,.007,0),.007,sides=24)
     F(link,'ink',[(-length,0,0,.005,.005),(-length*.75,0,0,.007,.007),(-.004,0,0,.007,.007)],12)
     P(link,'edge',[(.007,-.005,-.006),(.007,.005,-.006),(.007,.004,-length*.78),(.007,-.004,-length*.78)],.0015)
     if segment=='distal':self.spike(link,'ink',(0,0,-length*.85),(.004,0,-length*1.25),.004,.004)
  return self

def write():
 r=Vesper().geometry();assets=r.finish();urdf=make_urdf(r);name='vesper_original_rebuild.urdf';label='Vesper 09 — Original Rebuild';path=OUT/'Vesper-Original-Rebuild.originproj'
 robot={'name':'vesper_original_rebuild','links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
 transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
 workspace={'name':label,'transform':transform,'components':{'vesper':{'id':'vesper','name':robot['name'],'sourceFile':name,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
 manifest={'version':'3.0','metadata':{'name':label,'lastModified':'2026-12-06T00:00:00.000Z'},'entries':{'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}}
 amap={'availableFiles':[{'name':name,'format':'urdf'}],'selectedFileName':name,'packedFiles':[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]}
 triangles=sum(len(t) for t in r.mesh.values());pose={'left_elbow_joint':.35,'right_elbow_joint':.35,'left_shoulder_pitch_joint':-.18,'right_shoulder_pitch_joint':-.18}
 for side in ('left','right'):
  for digit in ('index','middle','ring','little','thumb'):
   pose[f'{side}_{digit}_proximal_joint']=.22;pose[f'{side}_{digit}_middle_joint']=.28
 animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':pose},{'time':2,'pose':{}}]}
 note=f'''# Vesper 09 — Original Rebuild\n\nAn independently constructed three-dimensional interpretation of the user's original concept art, with multi-depth face plates, separately modeled crown spikes, layered armor and 64 editable revolute simulation joints. The visual meshes contain {triangles:,} triangles. The image reference is not an engineering drawing and does not determine hidden geometry; this is an interpretation, not an exact replica.\n\nSIMULATION ONLY. This is not manufacturing CAD or a complete engineered robot. Internal link sizes, masses, inertias, joint limits, damping, torque values and collision geometry are placeholder estimates. Armor is visual-only and can interpenetrate when joints move. No actuator, transmission, electronics, thermal, structural design, balance policy or validated physical control is included. Do not use these files for hardware without qualified design and independent safety review.\n'''
 code={'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print("Vesper visual prototype: simulation only, no hardware output.")\n'},{'path':'README.md','content':note}],'entry':'main.py','buildSources':[],'includeDirs':[]}
 contents={name:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps(code)}
 with ZipFile(path,'w',ZIP_DEFLATED,compresslevel=6) as z:
  for p,obj in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',amap),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(obj,indent=2))
  z.writestr('README.md',note);z.writestr('output/'+name,urdf);z.writestr('library/files/'+name,urdf)
  for p,b in assets.items():z.writestr('assets/files/'+p,b);z.writestr('output/'+p,b)
 print(path,'links',len(r.links),'joints',len(r.joints),'meshes',len(assets),'triangles',triangles)
if __name__=='__main__':write()
