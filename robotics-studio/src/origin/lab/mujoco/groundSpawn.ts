import type {MujocoPhysics} from './physics';

/** Place the initial free-base collision shapes just above z=0. This does not
 * balance the robot. Visual meshes are excluded, as are world/static geoms. */
export function groundFreeBase(sim:MujocoPhysics, clearance=0.002):boolean {
 const {model,data,mj}=sim;
 if (!model.njnt || model.jnt_type[0]!==0 || !Number.isFinite(clearance) || clearance<0) return false;
 mj.mj_forward(model,data);
 let lowest=Infinity;
 for(let i=0;i<model.ngeom;i++) {
  if(model.geom_bodyid[i]===0 || (!model.geom_contype[i]&&!model.geom_conaffinity[i]))continue;
  const type=model.geom_type[i],s=model.geom_size,rot=data.geom_xmat;
  const a=Math.abs(rot[9*i+6]),b=Math.abs(rot[9*i+7]),c=Math.abs(rot[9*i+8]);
  const x=s[3*i],y=s[3*i+1],z=s[3*i+2];let radius:number;
  if(type===2)radius=x;
  else if(type===3)radius=x+c*y;
  else if(type===4)radius=Math.hypot(a*x,b*y,c*z);
  else if(type===5)radius=Math.hypot(a,b)*x+c*y;
  else if(type===6)radius=a*x+b*y+c*z;
  else radius=model.geom_rbound[i]; // conservative fallback for other supported geom types
  const bottom=data.geom_xpos[3*i+2]-radius;
  if(Number.isFinite(bottom)&&Number.isFinite(radius)&&radius>=0&&radius<100)lowest=Math.min(lowest,bottom);
 }
 if(!Number.isFinite(lowest))return false;
 data.qpos[2]+=clearance-lowest;mj.mj_forward(model,data);return true;
}
