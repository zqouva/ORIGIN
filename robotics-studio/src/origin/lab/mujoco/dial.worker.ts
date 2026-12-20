import {loadMujocoRuntime} from './runtime';
import {MujocoPhysics,type MujocoAsset} from './physics';
import {planMujocoDial,type MujocoDialJoint} from './dialMujoco';
import type {Trajectory} from '../controllers/dial/reverse';
let sim:MujocoPhysics|undefined, mean:Trajectory|undefined;
type Request={kind:'init';xml:string;assets:MujocoAsset[]}|{kind:'plan';snapshot:number[];joints:MujocoDialJoint[];targetSpeed:number;seed:number};
self.onmessage=async(event:MessageEvent<Request>)=>{
 try {
  const req=event.data;
  if(req.kind==='init'){const mj=await loadMujocoRuntime();sim?.close();sim=MujocoPhysics.create(mj,req.xml,req.assets);mean=undefined;self.postMessage({ready:true});}
  else {if(!sim)throw new Error('MuJoCo controller is not initialized.');const result=planMujocoDial(sim,req.snapshot,req.joints,req.targetSpeed,req.seed,mean);mean=result.mean;self.postMessage({result});}
 }catch(error){self.postMessage({error:error instanceof Error?error.message:'MuJoCo controller failed.'});}
};
