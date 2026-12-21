import type {RobotData} from '@/types';
import type {MujocoPhysics} from './physics';

type Joint={qpos:number;dof:number;effort:number};
export type VesperStandState={joints:Joint[];anklePitch:number[];ankleRoll:number[];pelvis:number;targetX:number;targetY:number};
/** A narrow, simulation-only experiment tuned for Vesper's inferred body and
 * ground contacts. It is not a walking controller or a hardware controller. */
export function createVesperStand(sim:MujocoPhysics,robot:RobotData):VesperStandState {
 if(robot.name!=='vesper_glb_articulated' || sim.model.njnt<2 || sim.model.jnt_type[0]!==0) throw new Error('Standing assist is only tuned for the Vesper GLB prototype with a free base.');
 const byName=new Map(Object.values(robot.joints).map(j=>[j.name,j]));
 const joints:Joint[]=[],names:string[]=[];
 for(let i=1;i<sim.model.njnt;i++) {
  if(sim.model.jnt_type[i]!==3)throw new Error('Standing assist expects hinge joints.');
  const name=sim.mj.mj_id2name(sim.model,sim.mj.mjtObj.mjOBJ_JOINT.value,i);
  const effort=byName.get(name)?.limit?.effort;
  if(effort==null || !Number.isFinite(effort) || effort<=0)throw new Error(`Missing joint effort limit: ${name}`);
  names.push(name);joints.push({qpos:sim.model.jnt_qposadr[i],dof:sim.model.jnt_dofadr[i],effort});
 }
 const indices=(suffix:string)=>['left','right'].map(side=>names.indexOf(`${side}_${suffix}`));
 const anklePitch=indices('ankle_pitch_joint'),ankleRoll=indices('ankle_roll_joint');
 const pelvis=sim.mj.mj_name2id(sim.model,sim.mj.mjtObj.mjOBJ_BODY.value,'pelvis');
 if(pelvis<1 || [...anklePitch,...ankleRoll].some(i=>i<0))throw new Error('Standing assist requires both ankles and the pelvis.');
 return {joints,anklePitch,ankleRoll,pelvis,targetX:sim.data.qpos[0],targetY:sim.data.qpos[1]};
}
/** Joint-space PD and ankle feedback about the initial ground-plane location.
 * The root remains unactuated. This can fail under even small disturbances. */
export function applyVesperStand(sim:MujocoPhysics,state:VesperStandState):void {
 const {data}=sim,r=data.xmat,o=9*state.pelvis;
 const pitch=Math.atan2(-r[o+6],r[o+8]),roll=Math.atan2(r[o+7],r[o+8]);
 const x=data.qpos[0]-state.targetX,y=data.qpos[1]-state.targetY;
 const pitchFeedback=(100*pitch+8*data.qvel[4]+120*x+12*data.qvel[0])/2;
 const rollFeedback=(100*roll+8*data.qvel[3]-120*y-12*data.qvel[1])/2;
 for(let i=0;i<state.joints.length;i++){
  const joint=state.joints[i];let torque=-30*data.qpos[joint.qpos]-data.qvel[joint.dof];
  if(state.anklePitch.includes(i))torque+=pitchFeedback;
  if(state.ankleRoll.includes(i))torque+=rollFeedback;
  data.qfrc_applied[joint.dof]=Math.max(-joint.effort,Math.min(joint.effort,torque));
 }
}
export function clearVesperStand(sim:MujocoPhysics,state:VesperStandState):void {
 for(const joint of state.joints)sim.data.qfrc_applied[joint.dof]=0;
}
