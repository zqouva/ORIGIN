#!/usr/bin/env python3
"""Generate two original, simulation-only Vesper concept projects.
No external model, mesh, texture or code is required. Dimensions are metres.
"""
import json, math, struct, sys
from collections import defaultdict
from pathlib import Path
from xml.sax.saxutils import escape
from zipfile import ZipFile, ZIP_DEFLATED

OUT=Path(sys.argv[1] if len(sys.argv)>1 else '.')
OUT.mkdir(parents=True, exist_ok=True)
PALETTE={'carbon':'#14131a','shadow':'#08090d','white':'#e6e3e3','red':'#970d35','steel':'#50515b','blue':'#313c8e','glow':'#f1d9de'}
Z={'xyz':{'x':0,'y':0,'z':0},'rpy':{'r':0,'p':0,'y':0}}
def vec(v): return dict(zip(('x','y','z'),v))
def origin(xyz=(0,0,0)):return {'xyz':vec(xyz),'rpy':{'r':0,'p':0,'y':0}}
def none():return {'type':'none','dimensions':vec((0,0,0)),'color':'#777777','origin':origin()}
def boxgeom(size,center):return {'type':'box','dimensions':vec(size),'color':'#ef4444','origin':origin(center)}
def triangles_prism(x0,x1,poly):
 # Ensure consistent outward faces for mirrored plates. Back/front faces and edges.
 area=sum(poly[i][0]*poly[(i+1)%len(poly)][1]-poly[(i+1)%len(poly)][0]*poly[i][1] for i in range(len(poly)))
 if area<0:poly=list(reversed(poly))
 a=[(x0,y,z) for y,z in poly];b=[(x1,y,z) for y,z in poly];t=[]
 for i in range(1,len(poly)-1):t.extend([(a[0],a[i+1],a[i]),(b[0],b[i],b[i+1])])
 for i in range(len(poly)):
  j=(i+1)%len(poly);t.extend([(a[i],a[j],b[j]),(a[i],b[j],b[i])])
 return t
def stl(tris):
 out=bytearray(b'ORIGIN Vesper procedural design'.ljust(80,b'\0'));out+=struct.pack('<I',len(tris))
 for a,b,c in tris:
  u=[b[i]-a[i] for i in range(3)];v=[c[i]-a[i] for i in range(3)];n=(u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]);mag=math.sqrt(sum(x*x for x in n)) or 1
  out+=struct.pack('<12fH',*(tuple(x/mag for x in n)+a+b+c),0)
 return bytes(out)
class Robot:
 def __init__(self,variant):self.v=variant;self.links={};self.joints={};self.mesh=defaultdict(list)
 def link(self,n,mass,size=(.035,.035,.035),center=(0,0,0),collision=True):
  ix=mass*(size[1]**2+size[2]**2)/12;iy=mass*(size[0]**2+size[2]**2)/12;iz=mass*(size[0]**2+size[1]**2)/12
  self.links[n]={'id':n,'name':n,'visual':none(),'visualBodies':[],'collision':boxgeom(size,center) if collision else none(),'collisionBodies':[],'inertial':{'mass':mass,'origin':origin(center),'inertia':{'ixx':ix,'ixy':0,'ixz':0,'iyy':iy,'iyz':0,'izz':iz}}}
 def joint(self,n,parent,child,xyz,axis=(0,1,0),limits=(-1.4,1.4),effort=40,velocity=6,fixed=False):
  j={'id':n,'name':n,'type':'fixed' if fixed else 'revolute','parentLinkId':parent,'childLinkId':child,'origin':origin(xyz),'dynamics':{'damping':.15,'friction':.02},'hardware':{'armature':0,'brand':'','motorType':'None','motorId':'','motorDirection':1}}
  if not fixed:j.update(axis=vec(axis),limit={'lower':limits[0],'upper':limits[1],'effort':effort,'velocity':velocity})
  self.joints[n]=j
 def prism(self,link,material,x0,x1,points):self.mesh[(link,material)].extend(triangles_prism(x0,x1,points))
 def box(self,link,material,c,s):
  x,y,z=c;dx,dy,dz=(q/2 for q in s);self.prism(link,material,x-dx,x+dx,[(y-dy,z-dz),(y+dy,z-dz),(y+dy,z+dz),(y-dy,z+dz)])
 def plate(self,link,mat,x0,x1,coords):self.prism(link,mat,x0,x1,coords)
 def sphere(self,link,mat,c,r,segments=12,rings=8):
  def pt(i,j):
   a=math.tau*i/segments;b=math.pi*j/rings
   return (c[0]+r[0]*math.sin(b)*math.cos(a),c[1]+r[1]*math.sin(b)*math.sin(a),c[2]+r[2]*math.cos(b))
  out=self.mesh[(link,mat)]
  for j in range(rings):
   for i in range(segments):
    a,b,c1,d=pt(i,j),pt(i+1,j),pt(i+1,j+1),pt(i,j+1)
    if j>0:out.append((a,b,c1))
    if j<rings-1:out.append((a,c1,d))
 def cross(self,link,mat,x,y,z,scale):
  self.box(link,mat,(x,y,z),(.004,scale*.17,scale));self.box(link,mat,(x+.002,y,z),(.004,scale,scale*.17))
 def build(self):
  dual=self.v=='dual'; L=self.link;J=self.joint;B=self.box;P=self.plate
  L('pelvis',7.0,(.17,.24,.16),(0,0,0));B('pelvis','carbon',(0,0,0),(.16,.23,.15))
  P('pelvis','white',.082,.093,[(-.11,.07),(.11,.07),(.08,-.08),(0,-.13),(-.08,-.08)])
  P('pelvis','red',.094,.099,[(-.04,.02),(0,-.06),(.04,.02),(0,-.015)])
  for sign in (-1,1):
   self.sphere('pelvis','steel',(0,sign*.105,-.07),(.075,.06,.075))
   # Fin-like hip armor: overhangs the hip without adding collision geometry.
   P('pelvis','carbon',-.09,.04,[(sign*.08,-.03),(sign*.19,-.02),(sign*.24,-.32),(sign*.13,-.25)])
   P('pelvis','red',.041,.047,[(sign*.13,-.07),(sign*.20,-.09),(sign*.22,-.28),(sign*.17,-.24)])
  L('waist_yaw_link',.35,collision=False);J('waist_yaw_joint','pelvis','waist_yaw_link',(0,0,.10),(0,0,1),(-.8,.8),75)
  L('waist_roll_link',.35,collision=False);J('waist_roll_joint','waist_yaw_link','waist_roll_link',(0,0,.015),(1,0,0),(-.45,.45),75)
  L('torso',11,(.18,.30,.28),(0,0,.17));J('waist_pitch_joint','waist_roll_link','torso',(0,0,.015),(0,1,0),(-.5,.65),90)
  P('torso','carbon',-.085,.08,[(-.13,.30),(.13,.30),(.12,.15),(.075,.025),(-.075,.025),(-.12,.15)]);P('torso','white',.082,.097,[(-.17,.29),(-.11,.34),(.11,.34),(.17,.29),(.10,.16),(0,.12),(-.10,.16)])
  P('torso','shadow',.098,.105,[(-.11,.26),(0,.21),(.11,.26),(.075,.17),(0,.14),(-.075,.17)])
  P('torso','red',.106,.11,[(-.014,.23),(0,.18),(.014,.23),(0,.21)])
  # Articulated-looking core, layered collar and interlocking abdominal armor.
  for s in (-1,1):
   P('torso','steel',.08,.086,[(s*.07,.145),(s*.11,.17),(s*.075,.055),(s*.025,.025)])
   P('torso','white',.087,.093,[(s*.04,.115),(s*.085,.14),(s*.065,.095),(s*.03,.075)])
   P('torso','shadow',-.09,.04,[(s*.09,.31),(s*.16,.34),(s*.14,.27),(s*.09,.25)])
   P('torso','red',.095,.098,[(s*.025,.11),(s*.047,.12),(s*.04,.075),(s*.02,.06)])
  self.sphere('torso','steel',(0,0,.025),(.085,.095,.055))
  # A tiny geometric ORIGIN wordmark, integral to the torso mesh.
  glyphs={'O':['111','101','101','101','111'],'R':['110','101','110','101','101'],'I':['111','010','010','010','111'],'G':['111','100','101','101','111'],'N':['101','111','111','111','101']}
  word='ORIGIN';unit=.0032;start=-.045
  for k,ch in enumerate(word):
   for r,line in enumerate(glyphs[ch]):
    for col,val in enumerate(line):
     if val=='1':B('torso','glow',(.112,start+(k*4+col)*unit,.295-r*unit),(.002,unit*.83,unit*.83))
  L('neck_yaw',.25,collision=False);J('neck_yaw_joint','torso','neck_yaw',(0,0,.37),(0,0,1),(-1.2,1.2),12)
  self.sphere('neck_yaw','steel',(0,0,-.005),(.045,.045,.065))
  L('head',2.5,(.13,.14,.17),(.0,0,.085));J('neck_pitch_joint','neck_yaw','head',(0,0,0),(0,1,0),(-.5,.6),12)
  P('head','carbon',-.075,.065,[(-.06,.17),(-.05,.22),(.05,.22),(.06,.17),(.045,.045),(0,.015),(-.045,.045)])
  P('head','white',.067,.08,[(-.067,.16),(-.04,.21),(0,.23),(.04,.21),(.067,.16),(.04,.045),(0,.012),(-.04,.045)])
  P('head','red',.081,.087,[(-.027,.16),(0,.11),(.027,.16),(0,.035)])
  for s in (-1,1):
   P('head','shadow',-.06,.045,[(s*.035,.21),(s*.07,.31),(s*.09,.18),(s*.14,.235),(s*.105,.13),(s*.17,.15),(s*.11,.075)])
   P('head','white',.046,.052,[(s*.035,.205),(s*.065,.28),(s*.075,.18)])
   P('head','blue' if dual and s<0 else 'red',.088,.092,[(s*.008,.14),(s*.055,.16),(s*.04,.125)])
  if dual:
   # Circular segmented halo, set above the crest, plus asymmetric split mask.
   for i in range(24):
    a=i*math.tau/24;y=.13*math.cos(a);x=.13*math.sin(a)
    B('head','white' if i%3 else 'red',(x,y,.34),(.025,.025,.008))
   P('head','blue',.093,.096,[(-.06,.16),(-.004,.14),(-.004,.08),(-.045,.10)])
   P('head','red',.093,.096,[(.004,.14),(.06,.16),(.045,.10),(.004,.08)])
  for side,sgn in [('left',1),('right',-1)]:
   # Full hip yaw/roll/pitch, knee and two ankle axes.
   a=f'{side}_hip_yaw';b=f'{side}_hip_roll';c=f'{side}_thigh';k=f'{side}_shin';an=f'{side}_ankle';f=f'{side}_foot'
   L(a,.35,collision=False);J(a+'_joint','pelvis',a,(0,sgn*.105,-.06),(0,0,1),(-.8,.8),80)
   L(b,.35,collision=False);J(b+'_joint',a,b,(0,0,0),(1,0,0),(-.7,.7),100)
   L(c,4.3,(.115,.12,.32),(0,0,-.17));J(f'{side}_hip_pitch_joint',b,c,(0,0,0),(0,1,0),(-1.8,1.2),100)
   P(c,'carbon',-.06,.055,[(-.055,-.02),(.055,-.02),(.065,-.19),(.045,-.33),(-.045,-.33),(-.065,-.19)]);P(c,'white',.056,.065,[(-.06,-.03),(.06,-.03),(.07,-.22),(0,-.31),(-.07,-.22)])
   P(c,'red',.066,.07,[(sgn*.02,-.06),(sgn*.06,-.09),(sgn*.06,-.22),(sgn*.035,-.25)])
   self.sphere(c,'steel',(0,0,-.345),(.068,.072,.065));self.sphere(c,'shadow',(.045,0,-.345),(.045,.049,.045))
   L(k,3.6,(.105,.105,.32),(0,0,-.17));J(f'{side}_knee_joint',c,k,(0,0,-.35),(0,1,0),(-.1,2.35),110)
   P(k,'carbon',-.055,.05,[(-.052,-.02),(.052,-.02),(.061,-.19),(.045,-.33),(-.045,-.33),(-.061,-.19)]);P(k,'white',.052,.073,[(-.06,-.03),(.06,-.03),(.075,-.21),(.055,-.32),(-.055,-.32),(-.075,-.21)])
   P(k,'shadow',.074,.08,[(sgn*.02,-.05),(sgn*.065,-.10),(sgn*.055,-.28),(sgn*.02,-.24)])
   P(k,'blue' if dual and sgn<0 else 'red',.081,.085,[(sgn*.025,-.10),(sgn*.047,-.12),(sgn*.04,-.25),(sgn*.018,-.27)])
   P(k,'steel',.086,.091,[(sgn*.005,-.04),(sgn*.045,-.055),(sgn*.028,-.105),(sgn*.005,-.095)])
   P(k,'white',.087,.092,[(sgn*.008,-.14),(sgn*.019,-.16),(sgn*.019,-.28),(sgn*.008,-.29)])
   self.sphere(k,'steel',(0,0,-.345),(.055,.056,.055))
   L(an,.3,collision=False);J(f'{side}_ankle_pitch_joint',k,an,(0,0,-.35),(0,1,0),(-.8,.8),55)
   L(f,1.5,(.25,.12,.085),(.065,0,-.04));J(f'{side}_ankle_roll_joint',an,f,(0,0,0),(1,0,0),(-.5,.5),55)
   B(f,'carbon',(.06,0,-.045),(.25,.12,.08));P(f,'white',.10,.20,[(-.06,-.02),(0,.015),(.06,-.02),(.055,-.08),(-.055,-.08)])
   P(f,'red',.201,.205,[(-.012,-.025),(0,.005),(.012,-.025),(0,-.06)])
   # Shoulder chain and long stylised gauntlets, with articulated fingers.
   sy=f'{side}_shoulder_pitch';sr=f'{side}_shoulder_roll';upper=f'{side}_upper_arm';fore=f'{side}_forearm';wr=f'{side}_wrist';hand=f'{side}_hand'
   L(sy,.25,collision=False);J(sy+'_joint','torso',sy,(0,sgn*.19,.29),(0,1,0),(-2.4,2.4),45)
   L(sr,.25,collision=False);J(sr+'_joint',sy,sr,(0,sgn*.035,0),(1,0,0),(-1.6,1.6),45)
   L(upper,2.1,(.09,.09,.25),(0,sgn*.015,-.13));J(f'{side}_shoulder_yaw_joint',sr,upper,(0,0,0),(0,0,1),(-1.8,1.8),35)
   P(upper,'carbon',-.05,.048,[(sgn*-.03,-.01),(sgn*.055,-.01),(sgn*.055,-.19),(sgn*.02,-.26),(sgn*-.04,-.19)])
   self.sphere(upper,'steel',(0,sgn*.01,-.24),(.052,.055,.055))
   P(upper,'white',-.06,.075,[(sgn*-.02,.07),(sgn*.12,.09),(sgn*.16,-.04),(sgn*.07,-.14),(sgn*-.02,-.09)])
   P(upper,'carbon',-.035,.04,[(sgn*.08,.08),(sgn*.19,.17),(sgn*.15,.02),(sgn*.11,-.06)])
   P(upper,'white',.076,.082,[(sgn*.08,.075),(sgn*.17,.14),(sgn*.14,.03),(sgn*.12,.01)])
   self.cross(upper,'red',.084,sgn*.07,.005,.065)
   L(fore,1.65,(.085,.085,.235),(0,0,-.125));J(f'{side}_elbow_joint',upper,fore,(0,sgn*.015,-.26),(0,1,0),(-.1,2.3),40)
   P(fore,'carbon',-.05,.045,[(-.045,-.02),(.045,-.02),(.055,-.19),(.035,-.24),(-.035,-.24),(-.055,-.19)]);P(fore,'white',-.055,.07,[(sgn*-.065,-.015),(sgn*.065,-.02),(sgn*.09,-.21),(sgn*.04,-.24),(sgn*-.08,-.20)])
   P(fore,'red',.071,.076,[(sgn*.025,-.055),(sgn*.062,-.07),(sgn*.075,-.19),(sgn*.04,-.19)])
   self.sphere(fore,'steel',(0,0,-.245),(.05,.05,.05))
   L(wr,.18,collision=False);J(f'{side}_wrist_roll_joint',fore,wr,(0,0,-.25),(0,0,1),(-1.5,1.5),12)
   L(hand,.55,(.07,.085,.105),(0,0,-.05));J(f'{side}_wrist_pitch_joint',wr,hand,(0,0,0),(0,1,0),(-.8,.8),12)
   B(hand,'carbon',(0,0,-.045),(.07,.085,.09));B(hand,'white',(.038,0,-.035),(.008,.075,.055))
   for q in range(4):
    finger=f'{side}_finger_{q+1}';y=(q-1.5)*.021;L(finger,.06,(.018,.016,.065),(0,0,-.032),False);J(finger+'_joint',hand,finger,(0,y,-.09),(0,1,0),(0,1.3),3,3)
    B(finger,'shadow',(0,0,-.030),(.018,.016,.06));P(finger,'red' if dual and q==0 else 'steel',.010,.014,[(y*0-.008,-.045),(.008,-.045),(0,-.07)])
   if dual:
    P('pelvis','blue' if sgn<0 else 'red',-.03,.055,[(sgn*.17,-.12),(sgn*.27,-.14),(sgn*.31,-.44),(sgn*.22,-.34)])
    P(k,'blue' if sgn<0 else 'red',-.01,.06,[(sgn*.055,-.03),(sgn*.12,-.11),(sgn*.09,-.28),(sgn*.055,-.24)])
  return self
 def finish(self):
  assets={}
  for (name,color),tris in self.mesh.items():
   path=f'meshes/{name}_{color}.stl';assets[path]=stl(tris)
   visual={'type':'mesh','dimensions':vec((1,1,1)),'color':PALETTE[color],'origin':origin(),'meshPath':path,'materialSource':'inline'}
   link=self.links[name]
   if link['visual']['type']=='none':link['visual']=visual
   else:link['visualBodies'].append(visual)
  return assets

def make_urdf(r):
 rows=['<?xml version="1.0"?>',f'<robot name="vesper_{r.v}">','<!-- ORIGIN original concept; simulation only; not a hardware specification. -->']
 def xyz(d):return ' '.join(str(d[k]) for k in ('x','y','z'))
 def rpy(d):return ' '.join(str(d[k]) for k in ('r','p','y'))
 def visual(v,tag):
  if v['type']=='none':return
  rows.append(f'    <{tag}><origin xyz="{xyz(v["origin"]["xyz"])}" rpy="{rpy(v["origin"]["rpy"])}"/><geometry>')
  if v['type']=='mesh':rows.append(f'      <mesh filename="{v["meshPath"]}"/>')
  elif v['type']=='box':rows.append(f'      <box size="{xyz(v["dimensions"])}"/>')
  rows.append('    </geometry>')
  if tag=='visual':
   color=v['color'];rgba=' '.join(str(int(color[i:i+2],16)/255) for i in (1,3,5))+' 1';rows.append(f'    <material name="{color[1:]}"><color rgba="{rgba}"/></material>')
  rows.append(f'    </{tag}>')
 for n,l in r.links.items():
  rows.append(f'  <link name="{n}">');it=l['inertial'];i=it['inertia'];rows.append(f'    <inertial><origin xyz="{xyz(it["origin"]["xyz"])}" rpy="{rpy(it["origin"]["rpy"])}"/><mass value="{it["mass"]}"/><inertia '+ ' '.join(f'{k}="{v}"' for k,v in i.items())+'/></inertial>')
  for v in [l['visual']]+l['visualBodies']:visual(v,'visual')
  visual(l['collision'],'collision');rows.append('  </link>')
 for n,j in r.joints.items():
  rows.append(f'  <joint name="{n}" type="{j["type"]}"><parent link="{j["parentLinkId"]}"/><child link="{j["childLinkId"]}"/><origin xyz="{xyz(j["origin"]["xyz"])}" rpy="{rpy(j["origin"]["rpy"])}"/>')
  if j['type']!='fixed':
   rows.append(f'    <axis xyz="{xyz(j["axis"])}"/><limit '+ ' '.join(f'{k}="{v}"' for k,v in j['limit'].items())+'/><dynamics damping="0.15" friction="0.02"/>')
  rows.append('  </joint>')
 rows.append('</robot>');return '\n'.join(rows)

def write(variant):
 r=Robot(variant).build();assets=r.finish();urdf=make_urdf(r)
 label='Vesper 09 — '+('Dual Form' if variant=='dual' else 'Original Form'); filename='Vesper-Dual.originproj' if variant=='dual' else 'Vesper-Original.originproj';name='vesper_'+variant+'.urdf'
 robot={'name':'vesper_'+variant,'links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
 transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
 workspace={'name':label,'transform':transform,'components':{'vesper':{'id':'vesper','name':'vesper_'+variant,'sourceFile':name,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
 manifest={'version':'3.0','metadata':{'name':label,'lastModified':'2026-12-06T00:00:00.000Z'},'entries':{'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}}
 packed=[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]
 amap={'availableFiles':[{'name':name,'format':'urdf'}],'selectedFileName':name,'packedFiles':packed}
 notice=f'''# {label}\n\nAn ORIGIN-designed procedural low-poly interpretation of the supplied Vesper reference. This is a concept model, not the original artwork or an engineered manufacturing model. The other visual form is supplied as a separate .originproj file; this project opens directly in its own form.\n\nIncludes {len(r.joints)} individually editable revolute joints including neck, torso, shoulder, wrist, hips, knees, ankles and eight fingers. The URDF and colored geometric STL armor are included and editable. Units are metres, kilograms, radians. ORIGIN branding is modeled on the chest.\n\nSIMULATION ONLY: masses, approximate box inertias, joint limits, effort values, damping and collision boxes are placeholders, not verified actuator specifications. The model has not been trained, balanced or tested for contact, falls, structural integrity, human interaction or physical robot control. No electronic, motor, transmission, actuator, power, thermal or manufacturing design is included. Do not use for hardware, combat or around people without independent engineering and safety review.\n'''
 animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':{'left_elbow_joint':.35,'right_elbow_joint':.35,'left_shoulder_pitch_joint':-.18,'right_shoulder_pitch_joint':-.18}},{'time':2,'pose':{}}]}
 contents={name:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps({'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print(\"Vesper 09 concept: simulation only; no hardware commands.\")\n'},{'path':'README.md','content':notice}],'entry':'main.py','buildSources':[],'includeDirs':[]})}
 with ZipFile(OUT/filename,'w',ZIP_DEFLATED,compresslevel=6) as z:
  for p,obj in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',amap),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(obj,indent=2))
  z.writestr('README.md',notice);z.writestr('output/'+name,urdf);z.writestr('library/files/'+name,urdf)
  for p,b in assets.items():z.writestr('assets/files/'+p,b);z.writestr('output/'+p,b)
 print(OUT/filename,'links',len(r.links),'joints',len(r.joints),'mass',round(sum(v['inertial']['mass'] for v in r.links.values()),2),'meshes',len(assets))
if __name__ == '__main__':
 write('original');write('dual')
