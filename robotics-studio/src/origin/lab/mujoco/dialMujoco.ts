/** DIAL diffusion with MuJoCo dynamics and torque-limited virtual PD actuation.
 * The generic tracking cost, browser PRNG and small rollout budget are NOT the
 * upstream Go2/H1 MJX task implementations. Simulation only. */
import {optimizeDial} from '../controllers/dial/optimizer';
import {dialJointTargets,dialTorques} from '../controllers/dial/environmentMath';
import type {Trajectory} from '../controllers/dial/reverse';
import type {MujocoPhysics} from './physics';
export interface MujocoDialJoint {qpos:number;dof:number;lower:number;upper:number;effort:number}
export interface MujocoDialResult {targets:number[];cost:number;mean:Trajectory}
export function applyMujocoTargets(sim:MujocoPhysics,joints:MujocoDialJoint[],targets:number[]):void {
 const torque=dialTorques(targets,joints.map(j=>sim.data.qpos[j.qpos]),joints.map(j=>sim.data.qvel[j.dof]),joints.map(()=>30),joints.map(()=>1),joints.map(j=>[-j.effort,j.effort]));
 joints.forEach((j,i)=>{sim.data.qfrc_applied[j.dof]=torque[i];});
}
export function planMujocoDial(sim:MujocoPhysics,snapshot:number[],joints:MujocoDialJoint[],targetSpeed:number,seed:number,previous?:Trajectory):MujocoDialResult {
 if(!joints.length||joints.length>12||!Number.isFinite(targetSpeed)||Math.abs(targetSpeed)>1||!Number.isInteger(seed)||joints.some(j=>!Number.isInteger(j.qpos)||!Number.isInteger(j.dof)||j.qpos<7||j.qpos>=sim.model.nq||j.dof<6||j.dof>=sim.model.nv||![j.lower,j.upper,j.effort].every(Number.isFinite)||j.lower>=j.upper||j.effort<=0)||new Set(joints.map(j=>j.dof)).size!==joints.length) throw new Error('Invalid MuJoCo DIAL request.');
 const ranges=joints.map(j=>[j.lower,j.upper] as const), map=(a:number[])=>dialJointTargets(a,ranges,ranges);
 sim.restore(snapshot);
 const initial=joints.map(j=>Math.max(-1,Math.min(1,2*(sim.data.qpos[j.qpos]-j.lower)/(j.upper-j.lower)-1)));
 const canShift=!!previous&&previous.length===3&&previous.every(row=>row.length===joints.length&&row.every(Number.isFinite));
 const mean=canShift?previous!:Array.from({length:3},()=>[...initial]);
 let state=seed>>>0,spare:number|undefined;const uniform=()=>((state=(Math.imul(state,1664525)+1013904223)>>>0)+1)/4294967297;
 const normal=()=>{if(spare!==undefined){const v=spare;spare=undefined;return v;}const r=Math.sqrt(-2*Math.log(uniform())),t=2*Math.PI*uniform();spare=r*Math.sin(t);return r*Math.cos(t);};
 const substeps=Math.max(1,Math.min(20,Math.round(.02/sim.timestep)));
 try {
  const evaluate=(actions:Trajectory)=>{sim.restore(snapshot);const x0=sim.data.qpos[0],z0=sim.data.qpos[2];let effort=0;
   for(const action of actions){const targets=map(action);for(let k=0;k<substeps;k++){applyMujocoTargets(sim,joints,targets);sim.step();}effort+=action.reduce((s,v,i)=>s+(v-initial[i])**2,0);}
   const q=sim.data.qpos,forward=(q[0]-x0)/(actions.length*substeps*sim.timestep),tilt=2*(q[4]**2+q[5]**2);
   return -((forward-targetSpeed)**2+3*Math.max(0,z0-q[2])**2+tilt+.01*effort/actions.length);
  };
  const result=optimizeDial(mean,{samples:2,horizon:4,nodes:3,iterations:2,initialIterations:2,temperature:.2,horizonFactor:.9,trajectoryFactor:.5,sigma:.35},normal,evaluate,!canShift,canShift?1:0);
  return {targets:map(result.mean[0]),cost:-Math.max(...result.rewards),mean:result.mean};
 } finally {sim.restore(snapshot);}
}
