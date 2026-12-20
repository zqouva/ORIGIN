#!/usr/bin/env python3
"""Build articulated Vesper armor concepts from the supplied visual references.
All geometry is procedural and non-manufacturing. Units are meters.
"""
import json, math, sys
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from build_vesper import vec, make_urdf, PALETTE
from build_vesper_detailed import Detailed, cross, sub, unit, add, mul

OUT=Path(sys.argv[1] if len(sys.argv)>1 else '.')
OUT.mkdir(parents=True,exist_ok=True)
PALETTE.update({'onyx':'#101016','deepred':'#4c0820','porcelain':'#e8e6e9','graphite':'#25252c','edge':'#777781','electric':'#263d91','eye':'#f4edef'})

class Sculpt(Detailed):
 def forget(self,*names):
  for key in list(self.mesh):
   if key[0] in names:del self.mesh[key]
 def spike(self,link,mat,base,tip,width,depth):
  axis=unit(sub(tip,base));ref=(0,0,1) if abs(axis[2])<.9 else (1,0,0);u=unit(cross(axis,ref));v=cross(axis,u)
  ring=[add(base,mul(u,width)),add(base,mul(v,depth)),add(base,mul(u,-width)),add(base,mul(v,-depth))]
  faces=self.mesh[(link,mat)]
  for i in range(4):faces.append((ring[i],ring[(i+1)%4],tip))
  faces.extend(((ring[0],ring[2],ring[1]),(ring[0],ring[3],ring[2])))
 def serration(self,link,mat,p0,p1,n,width=.002):
  for i in range(n):
   a=(i+.12)/n;b=(i+.62)/n
   self.strip(link,mat,p0[0],p0[1]*(1-a)+p1[1]*a,p0[2]*(1-a)+p1[2]*a,p0[1]*(1-b)+p1[1]*b,p0[2]*(1-b)+p1[2]*b,width)
 def sculpt(self):
  self.detail();P=self.bevel;C=self.cylinder;S=self.sphere;B=self.box;sp=self.spike
  dual=self.v=='dual'
  self.forget('head','torso','pelvis','left_upper_arm','right_upper_arm','left_forearm','right_forearm','left_thigh','right_thigh','left_shin','right_shin','left_foot','right_foot','left_toe','right_toe')
  # HEAD: narrow angular face, cheek blades and an irregular radial crown.
  S('head','onyx',(-.02,0,.135),(.065,.07,.106),40,24)
  P('head','onyx',-.075,.060,[(-.065,.21),(-.04,.252),(.04,.252),(.065,.21),(.053,.08),(0,.006),(-.053,.08)],.07)
  # Raised ivory mask bezel with a recessed black face.
  P('head','porcelain',.062,.087,[(-.057,.207),(-.036,.248),(0,.263),(.036,.248),(.057,.207),(.045,.09),(0,.018),(-.045,.09)],.075)
  P('head','graphite',.089,.095,[(-.041,.183),(0,.199),(.041,.183),(.034,.10),(0,.042),(-.034,.10)],.05)
  # Off-white forehead sliver and red X/V crest copied as sculptural shapes.
  P('head','porcelain',.097,.101,[(-.035,.208),(0,.23),(.035,.208),(0,.19)],.05)
  P('head','red',.102,.11,[(-.038,.176),(-.012,.158),(0,.178),(.012,.158),(.038,.176),(.017,.134),(0,.055),(-.017,.134)],.05)
  for sign in (-1,1):
   P('head','onyx',.111,.114,[(sign*.012,.155),(sign*.041,.17),(sign*.03,.138),(sign*.014,.134)],.04)
   P('head','eye',.116,.119,[(sign*.014,.151),(sign*.035,.16),(sign*.027,.145),(sign*.014,.141)],.04)
   P('head','porcelain',.071,.09,[(sign*.036,.245),(sign*.075,.30),(sign*.06,.19),(sign*.09,.18),(sign*.057,.11),(sign*.041,.135)],.06)
   # Fan of articulated-looking 3D crown fins, each an individual tapered solid.
   for base,tip,w,d in [((-.03,sign*.04,.215),(-.04,sign*.063,.37),.020,.016),((-.035,sign*.052,.20),(-.09,sign*.14,.30),.023,.014),((-.035,sign*.058,.17),(-.10,sign*.18,.22),.021,.013),((-.055,sign*.04,.15),(-.15,sign*.14,.15),.018,.012)]:sp('head','onyx',base,tip,w,d)
   sp('head','porcelain',(.022,sign*.035,.21),(.02,sign*.065,.315),.009,.008)
   C('head','steel',(-.01,sign*.068,.12),(-.01,sign*.084,.12),.018,sides=40)
   self.strip('head','red',.121,sign*.025,.11,sign*.006,.065,.003)
  if dual:
   P('head','electric',.123,.129,[(-.055,.18),(-.004,.16),(-.004,.09),(-.034,.115)],.04)
   P('head','red',.123,.129,[(.004,.16),(.055,.18),(.034,.115),(.004,.09)],.04)
   # Separate geometric ring, part of the head visual; decorative only.
   for i in range(72):
    a=i*math.tau/72;b=(i+1)*math.tau/72
    C('head','porcelain' if i%8 else 'red',(.13*math.sin(a),.13*math.cos(a),.39),(.13*math.sin(b),.13*math.cos(b),.39),.003,sides=16)
  # TORSO: interlocking angular chest shells around a dark, tapered core.
  S('torso','onyx',(-.02,0,.17),(.083,.125,.16),36,20)
  P('torso','graphite',-.085,.074,[(-.125,.29),(-.095,.34),(.095,.34),(.125,.29),(.09,.15),(.065,.03),(-.065,.03),(-.09,.15)],.08)
  for z in (.052,.073,.094,.115,.136):C('torso','steel',(-.01,-.072,z),(-.01,.072,z),.006,sides=32)
  for sign in (-1,1):
   P('torso','onyx',.076,.09,[(sign*.005,.30),(sign*.10,.33),(sign*.13,.285),(sign*.10,.20),(sign*.035,.16),(sign*.005,.18)],.07)
   # Reference has sloping white armor wings, not a monolithic chest block.
   P('torso','porcelain',.092,.11,[(sign*.008,.30),(sign*.10,.34),(sign*.137,.30),(sign*.105,.255),(sign*.05,.26),(sign*.012,.25)],.07)
   P('torso','white',.112,.122,[(sign*.06,.252),(sign*.104,.255),(sign*.083,.205),(sign*.035,.177),(sign*.015,.185)],.07)
   P('torso','deepred',.124,.13,[(sign*.015,.23),(sign*.07,.25),(sign*.052,.21),(sign*.02,.19)],.06)
   P('torso','porcelain',.078,.108,[(sign*.04,.157),(sign*.078,.18),(sign*.075,.105),(sign*.042,.07),(sign*.02,.08)],.08)
   P('torso','red',.110,.117,[(sign*.039,.147),(sign*.063,.158),(sign*.057,.104),(sign*.035,.092)],.05)
   # Layered upper collar and thin diagonal seam details.
   P('torso','onyx',-.075,.045,[(sign*.09,.32),(sign*.15,.37),(sign*.14,.27),(sign*.105,.24)],.05)
   self.strip('torso','red',.132,sign*.018,.25,sign*.092,.287,.0025)
   for z in (.10,.125,.15):self.bolt('torso',.118,sign*.049,z,.002)
  # Geometric ORIGIN logotype on central neck/chest plate.
  B('torso','porcelain',(.112,0,.297),(.006,.062,.020))
  glyph={'O':['111','101','101','101','111'],'R':['110','101','110','101','101'],'I':['111','010','010','010','111'],'G':['111','100','101','101','111'],'N':['101','111','111','111','101']}
  for k,ch in enumerate('ORIGIN'):
   for row,line in enumerate(glyph[ch]):
    for col,bit in enumerate(line):
     if bit=='1':B('torso','onyx',(.117,-.028+(k*4+col)*.00235,.304-row*.0028),(.002,.0018,.0018))
  # PELVIS: narrow center and extended layered skirt armor.
  S('pelvis','onyx',(-.01,0,-.01),(.08,.125,.08),36,24)
  P('pelvis','graphite',-.07,.075,[(-.12,.07),(.12,.07),(.10,-.05),(0,-.12),(-.10,-.05)],.09)
  P('pelvis','porcelain',.077,.09,[(-.075,.055),(.075,.055),(.058,-.04),(0,-.10),(-.058,-.04)],.07)
  P('pelvis','red',.092,.099,[(-.028,.025),(0,-.05),(.028,.025),(0,.01)],.05)
  for sign in (-1,1):
   S('pelvis','steel',(0,sign*.105,-.055),(.055,.055,.058),32,20)
   # Long outer flaps move with the pelvis, separate from leg collision volumes.
   P('pelvis','onyx',-.095,.030,[(sign*.09,-.03),(sign*.175,-.01),(sign*.235,-.28),(sign*.19,-.39),(sign*.125,-.30)],.06)
   P('pelvis','deepred',.032,.043,[(sign*.13,-.08),(sign*.178,-.05),(sign*.225,-.28),(sign*.19,-.34),(sign*.15,-.27)],.07)
   P('pelvis','graphite',.045,.052,[(sign*.11,-.06),(sign*.135,-.055),(sign*.195,-.28),(sign*.17,-.30)],.05)
   P('pelvis','porcelain',.053,.057,[(sign*.12,-.06),(sign*.14,-.06),(sign*.185,-.25),(sign*.17,-.26)],.05)
   self.strip('pelvis','red',.059,sign*.155,-.12,sign*.20,-.31,.004)
   for zz in (-.11,-.18,-.25):self.bolt('pelvis',.06,sign*.16,zz,.0022)
   if dual:P('pelvis','electric' if sign<0 else 'red',-.02,.06,[(sign*.16,-.10),(sign*.255,-.12),(sign*.30,-.43),(sign*.22,-.35)],.05)
  for side,sign in [('left',1),('right',-1)]:
   upper=f'{side}_upper_arm';fore=f'{side}_forearm';thigh=f'{side}_thigh';shin=f'{side}_shin';foot=f'{side}_foot';toe=f'{side}_toe'
   # Angular shoulder pauldrons sit over round shoulder mechanisms.
   C(upper,'steel',(0,sign*-.025,-.025),(0,sign*.06,-.025),.043,sides=48)
   P(upper,'onyx',-.05,.05,[(sign*-.025,.035),(sign*.08,.09),(sign*.14,.025),(sign*.10,-.115),(sign*.04,-.23),(sign*-.03,-.20)],.06)
   P(upper,'porcelain',.052,.085,[(sign*-.02,.075),(sign*.09,.12),(sign*.145,.04),(sign*.122,-.065),(sign*.055,-.135),(sign*-.025,-.05)],.07)
   P(upper,'white',.086,.096,[(sign*.06,.105),(sign*.155,.18),(sign*.145,.025),(sign*.12,-.02)],.06)
   P(upper,'onyx',-.07,.025,[(sign*.06,.07),(sign*.17,.155),(sign*.15,-.015),(sign*.11,-.08)],.05)
   self.cross(upper,'red',.100,sign*.06,.015,.065)
   for y,z in [(sign*.015,.05),(sign*.1,.075),(sign*.105,-.04)]:self.bolt(upper,.104,y,z,.0025)
   C(upper,'steel',(0,-.04,-.235),(0,.04,-.235),.038,sides=48)
   # Forearm layered taper, with hard angled white outer shell and maroon panel.
   P(fore,'onyx',-.055,.045,[(-.045,-.015),(.045,-.015),(.055,-.19),(.033,-.245),(-.04,-.245),(-.055,-.19)],.08)
   P(fore,'porcelain',.047,.078,[(sign*-.05,-.025),(sign*.055,-.02),(sign*.08,-.18),(sign*.05,-.235),(sign*-.07,-.21)],.075)
   P(fore,'deepred',.080,.091,[(sign*.02,-.055),(sign*.052,-.05),(sign*.07,-.17),(sign*.043,-.19)],.07)
   P(fore,'red',.093,.098,[(sign*.031,-.07),(sign*.050,-.075),(sign*.059,-.16),(sign*.044,-.17)],.04)
   P(fore,'onyx',-.06,.035,[(sign*.05,-.03),(sign*.092,-.06),(sign*.11,-.20),(sign*.055,-.23)],.06)
   for n in range(6):self.strip(fore,'edge',.100,sign*-.035,-.075-n*.016,sign*-.014,-.086-n*.016,.0015)
   for z in (-.04,-.19):self.bolt(fore,.102,sign*.038,z,.0023)
   self.wire(fore,'gmetal',[(-.04,sign*.025,-.04),(-.05,sign*.052,-.095),(-.048,sign*.05,-.18),(-.035,sign*.03,-.22)],.0025)
   C(fore,'steel',(0,-.035,-.235),(0,.035,-.235),.032,sides=48)
   # THIGHS: narrow tapered core with slashed ivory and crimson armor.
   P(thigh,'onyx',-.06,.045,[(-.05,-.02),(.05,-.02),(.06,-.20),(.042,-.33),(-.042,-.33),(-.06,-.20)],.07)
   P(thigh,'graphite',-.045,.035,[(sign*.035,-.03),(sign*.085,-.055),(sign*.09,-.23),(sign*.05,-.30)],.05)
   P(thigh,'porcelain',.047,.073,[(-.05,-.03),(.048,-.03),(.06,-.19),(.022,-.29),(0,-.32),(-.052,-.22)],.08)
   P(thigh,'onyx',.075,.081,[(sign*.01,-.04),(sign*.05,-.065),(sign*.052,-.18),(sign*.018,-.255)],.05)
   P(thigh,'deepred',.083,.09,[(sign*.02,-.07),(sign*.05,-.085),(sign*.045,-.18),(sign*.022,-.22)],.05)
   self.strip(thigh,'porcelain',.092,sign*.004,-.06,sign*.025,-.25,.003)
   for z in (-.085,-.14,-.195):self.bolt(thigh,.094,sign*.04,z,.0022)
   C(thigh,'steel',(0,-.048,-.34),(0,.048,-.34),.052,sides=48)
   # SHINS: large dark sculpted greaves with angular diagonal white blades.
   P(shin,'onyx',-.065,.045,[(-.05,-.02),(.05,-.02),(.075,-.17),(.069,-.27),(.045,-.335),(-.045,-.335),(-.07,-.23)],.08)
   P(shin,'graphite',-.05,.04,[(sign*.045,-.04),(sign*.105,-.055),(sign*.13,-.23),(sign*.075,-.33),(sign*.055,-.26)],.06)
   P(shin,'deepred',.041,.055,[(sign*.06,-.07),(sign*.10,-.10),(sign*.115,-.23),(sign*.075,-.29)],.06)
   P(shin,'porcelain',.047,.077,[(sign*-.045,-.035),(sign*.04,-.045),(sign*.065,-.14),(sign*.04,-.22),(sign*-.025,-.32),(sign*-.053,-.29),(sign*-.065,-.17)],.06)
   P(shin,'onyx',.079,.086,[(sign*.005,-.08),(sign*.05,-.10),(sign*.05,-.22),(sign*.018,-.27)],.05)
   P(shin,'electric' if dual and sign<0 else 'red',.088,.095,[(sign*.019,-.11),(sign*.038,-.12),(sign*.04,-.205),(sign*.025,-.235)],.05)
   P(shin,'white',.097,.102,[(sign*-.04,-.12),(sign*-.02,-.135),(sign*.02,-.26),(sign*-.01,-.30),(sign*-.045,-.23)],.05)
   for z in (-.08,-.13,-.18,-.23,-.28):self.bolt(shin,.104,sign*.055,z,.0021)
   C(shin,'steel',(0,-.035,-.34),(0,.035,-.34),.04,sides=48)
   # Flared wedge boots and independently moving toe section.
   P(foot,'onyx',-.075,.14,[(-.052,-.005),(.052,-.005),(.064,-.075),(-.064,-.075)],.06)
   P(foot,'porcelain',.045,.148,[(-.054,-.025),(0,.014),(.054,-.025),(.05,-.075),(-.05,-.075)],.06)
   P(toe,'onyx',-.005,.075,[(-.059,-.04),(.059,-.04),(.06,-.084),(-.06,-.084)],.06)
   P(toe,'porcelain',.077,.11,[(-.06,-.05),(0,.0),(.06,-.05),(.055,-.085),(-.055,-.085)],.05)
   P(toe,'red',.112,.118,[(-.014,-.047),(0,-.012),(.014,-.047),(0,-.076)],.04)
   if dual:
    P(shin,'electric' if sign<0 else 'red',-.02,.065,[(sign*.075,-.065),(sign*.12,-.10),(sign*.11,-.24),(sign*.08,-.29)],.05)
  return self

def write(form):
 r=Sculpt(form).sculpt();assets=r.finish();name=f'vesper_{form}_sculpt.urdf'
 form_label='Dual' if form=='dual' else 'Original';label=f'VESPER 09 — {form_label} sculpt';out=OUT/f'Vesper-{form_label}-Sculpt.originproj'
 robot={'name':f'vesper_{form}_sculpt','links':r.links,'joints':r.joints,'rootLinkId':'pelvis','materials':{}}
 transform={'position':vec((0,0,0)),'rotation':{'r':0,'p':0,'y':0}}
 workspace={'name':label,'transform':transform,'components':{'vesper':{'id':'vesper','name':robot['name'],'sourceFile':name,'robot':robot,'transform':transform,'visible':True}},'bridges':{}}
 manifest={'version':'3.0','metadata':{'name':label,'lastModified':'2026-12-06T00:00:00.000Z'},'entries':{'workspace':'workspace/state.json','workspaceHistory':'history/workspace.json','assets':'assets/manifest.json','allFileContents':'library/all-file-contents.json','motorLibrary':'library/motor-library.json'}}
 amap={'availableFiles':[{'name':name,'format':'urdf'}],'selectedFileName':name,'packedFiles':[{'logicalPath':p,'archivePath':'assets/files/'+p} for p in assets]}
 triangles=sum(len(t) for t in r.mesh.values())
 note=f'''# Vesper 09 — {form_label} sculpt\n\nAn ORIGIN-modeled, multi-part 3D interpretation of the user-provided concept art, with 64 articulated revolute joints and approximately {triangles:,} triangles. Original and dual forms are independent project files, not a transforming physical robot. The sculpt is an approximation: the 2D reference does not specify exact dimensions, mechanisms or hidden surfaces.\n\nSIMULATION ONLY: The skin panels are visual meshes and are not an engineered outer shell or manufacturing CAD. Their shapes can overlap in motion. Mass, inertia, effort, damping, joint ranges and collision geometry are rough placeholders; the included animation is a hand-authored visual test, not balanced locomotion, a trained policy or a robot controller. The model does not specify motors, transmission, wiring, electrical, cooling, fasteners or structural design. Never use on hardware or around people without detailed engineering and independent safety validation.\n'''
 pose={'left_elbow_joint':.32,'right_elbow_joint':.32,'left_shoulder_pitch_joint':-.16,'right_shoulder_pitch_joint':-.16}
 for side in ('left','right'):
  for finger in ('index','middle','ring','little','thumb'):
   pose[f'{side}_{finger}_proximal_joint']=.25;pose[f'{side}_{finger}_middle_joint']=.3
 animation={'version':1,'frames':[{'time':0,'pose':{}},{'time':1,'pose':pose},{'time':2,'pose':{}}]}
 code={'format':'origincode','version':1,'language':'python','files':[{'path':'main.py','content':'print("Vesper visual concept: simulation only, no hardware output.")\n'},{'path':'README.md','content':note}],'entry':'main.py','buildSources':[],'includeDirs':[]}
 urdf=make_urdf(r);contents={name:urdf,'origin/animation.json':json.dumps(animation),'origin/code.origincode':json.dumps(code)}
 with ZipFile(out,'w',ZIP_DEFLATED,compresslevel=6) as z:
  for p,obj in [('manifest.json',manifest),('workspace/state.json',workspace),('history/workspace.json',{'past':[],'future':[],'activity':[]}),('assets/manifest.json',amap),('library/all-file-contents.json',contents),('library/motor-library.json',{})]:z.writestr(p,json.dumps(obj,indent=2))
  z.writestr('README.md',note);z.writestr('output/'+name,urdf);z.writestr('library/files/'+name,urdf)
  for p,b in assets.items():z.writestr('assets/files/'+p,b);z.writestr('output/'+p,b)
 print(out,'links',len(r.links),'joints',len(r.joints),'meshes',len(assets),'triangles',triangles)

if __name__=='__main__':write('original');write('dual')
