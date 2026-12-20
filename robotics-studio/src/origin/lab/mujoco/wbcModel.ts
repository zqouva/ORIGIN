import type {WbcModel} from '../controllers/legged/wbcTasks';
import type {MujocoPhysics} from './physics';
/** Build a flat-ground WBC model using MuJoCo generalized velocities. The
 * floating-base angular velocity is MuJoCo's local angular velocity, NOT the
 * ZYX Euler derivative used by legged_control's Pinocchio model. Desired base
 * acceleration and all other inputs to the solver must use this same frame.
 * This requires a single free base and scalar, fully-actuated joints. External
 * applied forces/torques are not folded into nonlinear effects. */
export function mujocoWbcModel(sim:MujocoPhysics,sites:string[],contacts:boolean[],torqueLimits:number[],friction:number):WbcModel {
 const m=sim.model,n=m.nv;
 if(sim.isClosed||m.njnt!==n-5||m.jnt_type[0]!==0||torqueLimits.length!==n-6||sites.length!==contacts.length||sites.some(x=>!x)||new Set(sites).size!==sites.length||contacts.some(x=>typeof x!=='boolean')||torqueLimits.some(v=>!Number.isFinite(v)||v<0)||!Number.isFinite(friction)||friction<0) throw new Error('Unsupported MuJoCo WBC model.');
 for(let i=1;i<m.njnt;i++) if(![2,3].includes(m.jnt_type[i])||m.jnt_dofadr[i]!==5+i) throw new Error('WBC requires scalar fully-actuated joints after a single free base.');
 const d=sim.dynamics(sites);
 return {mass:d.mass,nonlinear:d.bias.map((v,i)=>v-d.passive[i]),jacobian:d.jacobian,jacobianDot:d.jacobianDot,velocity:d.velocity,contacts:[...contacts],torqueLimits:[...torqueLimits],friction};
}
