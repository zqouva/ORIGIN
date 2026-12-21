import {useEffect,useRef,useState} from 'react';
import * as THREE from 'three';
import {OrbitControls} from 'three/addons/controls/OrbitControls.js';
import type {RobotData} from '@/types';
import {useAssetsStore} from '@/store/assetsStore';
import {MujocoPhysics} from './physics';
import {loadMujocoRuntime} from './runtime';
import {groundFreeBase} from './groundSpawn';
import {createVesperStand,applyVesperStand,clearVesperStand,type VesperStandState} from './vesperStand';
import {buildMujocoProject, type MujocoGlbVisual} from './projectModel';
import {disposeObject3D} from '@/shared/utils/three/dispose';
import {applyMujocoTargets, type MujocoDialJoint} from './dialMujoco';
import {selectControlJointIndices} from './controlJointSelection';
import type {MujocoAsset} from './physics';

type AppliedControl={joints:MujocoDialJoint[];targets:number[]}|null;
function View({sim,running,onStatus,onError,controller,visuals,stand}:{sim:MujocoPhysics;running:boolean;onStatus:(s:string)=>void;onError:(s:string)=>void;controller:React.MutableRefObject<AppliedControl>;visuals:MujocoGlbVisual[];stand:React.MutableRefObject<VesperStandState|null>}) {
 const host=useRef<HTMLDivElement>(null), active=useRef(running), status=useRef(onStatus), error=useRef(onError);active.current=running;status.current=onStatus;error.current=onError;
 useEffect(()=>{
  if(!host.current)return;const element=host.current;
  let renderer:THREE.WebGLRenderer;try{renderer=new THREE.WebGLRenderer({antialias:true});}catch{error.current('WebGL is unavailable.');return;}
  renderer.setPixelRatio(Math.min(devicePixelRatio||1,1.5));renderer.setClearColor('#dce7f4');element.appendChild(renderer.domElement);
  const scene=new THREE.Scene(),camera=new THREE.PerspectiveCamera(45,1,.01,100);camera.up.set(0,0,1);camera.position.set(1.4,-1.9,1.35);
  const controls=new OrbitControls(camera,renderer.domElement);controls.target.set(0,0,.8);controls.update();scene.add(new THREE.HemisphereLight(0xffffff,0x53657e,2));
  const floor=new THREE.Mesh(new THREE.PlaneGeometry(20,20),new THREE.MeshStandardMaterial({color:'#b8c8d8',side:THREE.DoubleSide}));scene.add(floor);
  const grid=new THREE.GridHelper(20,20,'#8b9eb4','#9aaec0');grid.rotation.x=Math.PI/2;grid.position.z=.001;scene.add(grid);
  const {model,data}=sim, groups:Array<{index:number;object:THREE.Object3D}>=[], glbGroups:Array<{body:number;object:THREE.Object3D}>=[];
  const loadedScenes:THREE.Object3D[]=[];let alive=true;element.dataset.glbVisuals='0';
  const visualBodies=new Set<number>();for(let i=0;i<model.ngeom;i++)if(model.geom_group[i]===1)visualBodies.add(model.geom_bodyid[i]);
  for(let i=0;i<model.ngeom;i++) {
   const kind=model.geom_type[i],group=model.geom_group[i],body=model.geom_bodyid[i];
   if(kind===0 || body===0 || (group!==1 && (group!==3 || visualBodies.has(body))))continue;
   const x=model.geom_size[i*3],y=model.geom_size[i*3+1],z=model.geom_size[i*3+2];let geometry:THREE.BufferGeometry | undefined;
   if(kind===2)geometry=new THREE.SphereGeometry(x,16,12);
   else if(kind===3) {geometry=new THREE.CapsuleGeometry(x,2*y,6,12);geometry.rotateX(Math.PI/2);}
   else if(kind===4){geometry=new THREE.SphereGeometry(1,16,12);geometry.scale(x,y,z);}
   else if(kind===5){geometry=new THREE.CylinderGeometry(x,x,2*y,16);geometry.rotateX(Math.PI/2);}
   else if(kind===6)geometry=new THREE.BoxGeometry(2*x,2*y,2*z);
   else if(kind===7){
    const mesh=model.geom_dataid[i],va=model.mesh_vertadr[mesh],vn=model.mesh_vertnum[mesh],fa=model.mesh_faceadr[mesh],fn=model.mesh_facenum[mesh];
    geometry=new THREE.BufferGeometry();geometry.setAttribute('position',new THREE.Float32BufferAttribute(Array.from((model.mesh_vert as Float32Array).slice(3*va,3*(va+vn))),3));
    geometry.setIndex(Array.from((model.mesh_face as Int32Array).slice(3*fa,3*(fa+fn))));geometry.computeVertexNormals();
   }
   if(!geometry)continue;
   const rgba=model.geom_rgba as Float32Array,material=new THREE.MeshStandardMaterial({color:new THREE.Color(rgba[i*4],rgba[i*4+1],rgba[i*4+2]),roughness:.65,transparent:rgba[i*4+3]<1,opacity:rgba[i*4+3]});
   const mesh=new THREE.Mesh(geometry,material);scene.add(mesh);groups.push({index:i,object:mesh});
  }
  const draw=()=>{
   for(const item of groups){const i=item.index,p=data.geom_xpos,q=data.geom_xquat;item.object.position.set(p[3*i],p[3*i+1],p[3*i+2]);item.object.quaternion.set(q[4*i+1],q[4*i+2],q[4*i+3],q[4*i]);}
   for(const item of glbGroups){const i=item.body,p=data.xpos,q=data.xquat;item.object.position.set(p[3*i],p[3*i+1],p[3*i+2]);item.object.quaternion.set(q[4*i+1],q[4*i+2],q[4*i+3],q[4*i]);}
   renderer.render(scene,camera);
  };
  // Keep textured visual geometry independent from the simplified physics mesh.
  // Fall back to the MuJoCo hull if a GLB cannot be loaded.
  void (async()=>{
   const {GLTFLoader}=await import('three/examples/jsm/loaders/GLTFLoader.js');
   const manager=new THREE.LoadingManager();manager.setURLModifier(value=>{
    if(value.startsWith('blob:')||value.startsWith('data:'))return value;
    throw new Error('Only self-contained local GLBs are supported.');
   });
   const cache=new Map<string,THREE.Object3D>();
   for(const visual of visuals){
    if(!alive)return;
    const body=sim.mj.mj_name2id(model,sim.mj.mjtObj.mjOBJ_BODY.value,visual.body);
    const mesh=sim.mj.mj_name2id(model,sim.mj.mjtObj.mjOBJ_MESH.value,visual.mesh);
    if(body<1||mesh<0)continue;
    try{
     let glb=cache.get(visual.url);
     if(!glb){glb=(await new GLTFLoader(manager).loadAsync(visual.url)).scene;if(!alive){disposeObject3D(glb,true);return;}cache.set(visual.url,glb);loadedScenes.push(glb);}
     const frame=new THREE.Group(), local=new THREE.Group();
     local.position.fromArray(visual.pos);local.quaternion.set(visual.quat[1],visual.quat[2],visual.quat[3],visual.quat[0]);local.scale.fromArray(visual.scale);
     local.add(glb.clone(true));frame.add(local);scene.add(frame);glbGroups.push({body,object:frame});
     for(const item of groups) if(model.geom_group[item.index]===1 && model.geom_bodyid[item.index]===body && model.geom_type[item.index]===7 && model.geom_dataid[item.index]===mesh) item.object.visible=false;
     element.dataset.glbVisuals=String(glbGroups.length);draw();
    }catch(error){console.warn('MuJoCo visual GLB could not be loaded; using hull.',error);}
   }
  })().catch(error=>console.warn('MuJoCo visual loader failed; using hulls.',error));
  const resize=()=>{const w=Math.max(1,element.clientWidth),h=Math.max(1,element.clientHeight);renderer.setSize(w,h,false);camera.aspect=w/h;camera.updateProjectionMatrix();draw();};
  const observer=new ResizeObserver(resize);observer.observe(element);controls.addEventListener('change',draw);resize();
  let frame=0,previous:number|undefined,acc=0,last=0;
  const tick=(now:number)=>{if(active.current){try{if(previous!==undefined){acc+=Math.min((now-previous)/1000,.05);let steps=0;while(acc>=sim.timestep && steps<30){if(stand.current)applyVesperStand(sim,stand.current);else if(controller.current)applyMujocoTargets(sim,controller.current.joints,controller.current.targets);sim.step();acc-=sim.timestep;steps++;}if(steps)draw();if(now-last>250){status.current(`Time ${data.time.toFixed(2)} s · ${data.ncon} contacts`);last=now;}}previous=now;}catch(e){error.current(e instanceof Error?e.message:'MuJoCo step failed.');active.current=false;}}else{previous=undefined;acc=0;}frame=requestAnimationFrame(tick);};
  frame=requestAnimationFrame(tick);
  return()=>{alive=false;cancelAnimationFrame(frame);observer.disconnect();controls.removeEventListener('change',draw);controls.dispose();
   // GLB clones share their source resources; dispose each source only once.
   for(const item of glbGroups)scene.remove(item.object);
   loadedScenes.forEach(object=>disposeObject3D(object,true));
   scene.traverse(o=>{if(o instanceof THREE.Mesh){o.geometry.dispose();const m=Array.isArray(o.material)?o.material:[o.material];m.forEach(x=>x.dispose());}});renderer.dispose();renderer.domElement.remove();};
 },[sim,visuals]);
 return <div ref={host} className="origin-robot-sim-view" aria-label="MuJoCo robot preview"/>;
}

export default function MujocoSimulator({robot}:{robot:RobotData}) {
 const [sim,setSim]=useState<MujocoPhysics|null>(null),[running,setRunning]=useState(false),[loading,setLoading]=useState(false),[err,setErr]=useState(''),[stats,setStats]=useState(''),[warnings,setWarnings]=useState<string[]>([]);
 const [source,setSource]=useState<{xml:string;assets:MujocoAsset[];visuals:MujocoGlbVisual[]}|null>(null),[controlOn,setControlOn]=useState(false),[controlStatus,setControlStatus]=useState('');
 const controller=useRef<AppliedControl>(null);
 const stand=useRef<VesperStandState|null>(null);
 const [standOn,setStandOn]=useState(robot.name==='vesper_glb_articulated');
 const generation=useRef(0);useEffect(()=>()=>{generation.current++;},[]);useEffect(()=>()=>{sim?.close();},[sim]);
 const prepare=async()=>{const id=++generation.current;setRunning(false);setControlOn(false);setLoading(true);setErr('');setStats('');
  try{const model=await buildMujocoProject(structuredClone(robot),useAssetsStore.getState().assets), mj=await loadMujocoRuntime(), next=MujocoPhysics.create(mj,model.xml,model.assets);
   if(id!==generation.current){next.close();return;}
   // Spawn just above the floor instead of dropping the robot from one metre.
   groundFreeBase(next);
   setWarnings(model.warnings);setSource({xml:model.xml,assets:model.assets,visuals:model.visuals});setSim(next);setRunning(true);
  }catch(e){if(id===generation.current){setSource(null);setSim(null);setErr(e instanceof Error?e.message:'MuJoCo model could not be loaded.');}}finally{if(id===generation.current)setLoading(false);}
 };
 useEffect(()=>{
  if(!sim||!standOn)return;
  let state:VesperStandState;
  try{state=createVesperStand(sim,robot);stand.current=state;}
  catch(error){setErr(error instanceof Error?error.message:'Standing assist unavailable.');setStandOn(false);return;}
  return()=>{stand.current=null;if(!sim.isClosed)clearVesperStand(sim,state);};
 },[sim,standOn,robot]);
 useEffect(()=>{
  if(!sim||!source||!running||!controlOn)return;
  if(!sim.model.njnt||sim.model.jnt_type[0]!==0){setControlStatus('DIAL requires a free base.');setControlOn(false);return;}
  const byName=new Map(Object.values(robot.joints).map(j=>[j.name,j]));const candidates:Array<{name:string;joint:MujocoDialJoint}>=[];
  for(let id=0;id<sim.model.njnt;id++){
   if(![2,3].includes(sim.model.jnt_type[id])||!sim.model.jnt_limited[id])continue;
   const name=sim.mj.mj_id2name(sim.model,sim.mj.mjtObj.mjOBJ_JOINT.value,id),joint=byName.get(name),effort=joint?.limit?.effort;
   const lower=sim.model.jnt_range[id*2],upper=sim.model.jnt_range[id*2+1],qpos=sim.model.jnt_qposadr[id],dof=sim.model.jnt_dofadr[id];
   if(effort!=null&&Number.isFinite(effort)&&effort>0&&upper>lower&&qpos>=7&&dof>=6)candidates.push({name,joint:{qpos,dof,lower,upper,effort}});
  }
  const joints=selectControlJointIndices(candidates.map(c=>c.name)).map(index=>candidates[index].joint);
  if(!joints.length){setControlStatus('No limited joints with an authored effort limit.');setControlOn(false);return;}
  let alive=true,pending=false,seed=1;let timer:number|undefined;
  let worker:Worker;try{worker=new Worker(new URL('./dial.worker.ts',import.meta.url),{type:'module'});}catch{setControlStatus('MuJoCo controller worker unavailable.');setControlOn(false);return;}
  controller.current={joints,targets:joints.map(j=>Math.max(j.lower,Math.min(j.upper,sim.data.qpos[j.qpos])))};
  setControlStatus('Starting MuJoCo DIAL…');
  const tick=()=>{if(!alive||pending)return;pending=true;try{worker.postMessage({kind:'plan',snapshot:sim.snapshot(),joints,targetSpeed:.2,seed:seed++});}catch{pending=false;setControlStatus('Could not snapshot MuJoCo.');setControlOn(false);}};
  worker.onmessage=event=>{if(!alive)return;
   if(event.data.error){pending=false;setControlStatus(event.data.error);setControlOn(false);return;}
   if(event.data.ready){tick();timer=window.setInterval(tick,700);return;}
   pending=false;const result=event.data.result as {targets?:number[];cost:number};
   if(!result?.targets||result.targets.length!==joints.length||!result.targets.every(Number.isFinite)||!Number.isFinite(result.cost)){setControlStatus('Invalid MuJoCo controller output.');setControlOn(false);return;}
   controller.current={joints,targets:result.targets};setControlStatus(`MuJoCo rollout cost ${result.cost.toFixed(2)} · ${joints.length} joints`);
  };
  worker.onerror=()=>{if(alive){setControlStatus('MuJoCo controller worker failed.');setControlOn(false);}};
  worker.postMessage({kind:'init',xml:source.xml,assets:source.assets});
  return()=>{alive=false;if(timer!==undefined)window.clearInterval(timer);worker.terminate();controller.current=null;if(!sim.isClosed)for(const j of joints)sim.data.qfrc_applied[j.dof]=0;};
 },[sim,source,running,controlOn,robot]);
 return <>
  <div className="origin-sim-toolbar"><h3>MuJoCo</h3><span>Experimental · virtual only</span></div>
  <div className="origin-sim-controls">{!sim?<button type="button" disabled={loading} onClick={()=>void prepare()}>{loading?'Preparing…':'Start MuJoCo'}</button>:<><button type="button" onClick={()=>setRunning(!running)}>{running?'Pause':'Run simulation'}</button><button type="button" disabled={loading} onClick={()=>void prepare()}>Reset</button></>}{robot.name==='vesper_glb_articulated'&&<label><input type="checkbox" disabled={!sim} checked={standOn} onChange={e=>{setStandOn(e.target.checked);if(e.target.checked)setControlOn(false);}}/> Vesper standing assist · experimental</label>}<label><input type="checkbox" disabled={!sim||!running||standOn} checked={controlOn} onChange={e=>{setControlOn(e.target.checked);if(!e.target.checked)setControlStatus('');}}/> DIAL · torque rollout</label></div>
  {standOn&&sim&&<small>Simulation-only balance experiment. It can fall; walking and disturbance recovery are not validated.</small>}
  {(controlOn||controlStatus)&&<small className="origin-controller-status" aria-live="polite">{controlStatus||'Paused'}</small>}
  {err&&<p role="alert">{err}</p>}
  {sim&&<><View stand={stand} visuals={source?.visuals ?? []} sim={sim} running={running} controller={controller} onStatus={setStats} onError={message=>{setErr(message);setRunning(false);}}/><p>{stats||'Paused · drag to orbit.'}</p><small>{sim.model.nv} velocity coordinates · {sim.model.ngeom} geometry objects</small></>}
  <details className="origin-runtime-details"><summary>MuJoCo limitations{warnings.length?` · ${warnings.length} warnings`:''}</summary><p>Runs a generated MJCF snapshot in MuJoCo WebAssembly, with a floating base initially placed above the ground using collision bounds. It is not the upstream MJX environment. DIAL uses a reduced rollout and simplified reward, not the upstream MJX tasks. Animation and combat are not connected in this mode; unsupported assets or invalid inertia are rejected. Not a hardware safety check.</p>{warnings.length>0&&<ul>{warnings.map((w,i)=><li key={i}>{w}</li>)}</ul>}</details>
 </>;
}
