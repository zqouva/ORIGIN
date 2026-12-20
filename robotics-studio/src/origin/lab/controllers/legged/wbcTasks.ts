/**
 * Floating-base EOM, stance, torque and friction-pyramid task construction
 * adapted from legged_control legged_wbc/src/WbcBase.cpp and WeightedWbc.cpp,
 * BSD-3-Clause. See licenses/legged-control/LICENSE. This constructs matrices
 * only: rigid-body dynamics, task targets, and a QP solver must be supplied.
 */
export type Matrix = number[][];
export interface WbcModel {
  mass: Matrix; nonlinear: number[]; jacobian: Matrix; jacobianDot: Matrix;
  velocity: number[]; contacts: boolean[]; torqueLimits: number[]; friction: number;
}
export interface WeightedTask { a: Matrix; b: number[]; weight: number }
export interface Constraints { a: Matrix; b: number[]; d: Matrix; f: number[]; variables: number }
const finite = (v: number[]) => v.every(Number.isFinite);
const rows = (m: Matrix, n: number, width: number) => m.length === n && m.every(row => row.length === width && finite(row));
const dot = (a: number[], b: number[]) => a.reduce((s, v, i) => s + v*b[i], 0);

/** Decision variables are [generalized accelerations, contact forces, joint torques]. */
export function assembleConstraints(model: WbcModel): Constraints {
  const nv = model.mass.length, ncontact = model.contacts.length, na = nv - 6, nf = 3*ncontact;
  if (nv < 6 || nv > 106 || ncontact > 12 || na !== model.torqueLimits.length || !rows(model.mass,nv,nv) || !rows(model.jacobian,nf,nv) || !rows(model.jacobianDot,nf,nv) || model.nonlinear.length !== nv || model.velocity.length !== nv || !finite(model.nonlinear) || !finite(model.velocity) || !finite(model.torqueLimits) || model.torqueLimits.some(x=>x<0) || !Number.isFinite(model.friction) || model.friction < 0) throw new Error('Invalid WBC model.');
  const variables = nv+nf+na, a: Matrix = [], b: number[] = [], d: Matrix = [], f: number[] = [];
  const row = () => Array(variables).fill(0) as number[];
  for (let i=0;i<nv;i++) {
    const r=row();
    for(let j=0;j<nv;j++) r[j]=model.mass[i][j];
    for(let k=0;k<nf;k++) r[nv+k]=-model.jacobian[k][i];
    if(i>=6) r[nv+nf+i-6]=-1;
    a.push(r); b.push(-model.nonlinear[i]);
  }
  // Swing feet have zero contact force; stance feet have zero acceleration.
  for(let foot=0;foot<ncontact;foot++) for(let k=0;k<3;k++) {
    const r=row(), j=3*foot+k;
    if(model.contacts[foot]) { for(let i=0;i<nv;i++) r[i]=model.jacobian[j][i]; b.push(-dot(model.jacobianDot[j],model.velocity)); }
    else { r[nv+j]=1; b.push(0); }
    a.push(r);
  }
  for(let i=0;i<na;i++) for(const sign of [1,-1]) { const r=row(); r[nv+nf+i]=sign; d.push(r); f.push(model.torqueLimits[i]); }
  const mu=model.friction, pyramid=[[0,0,-1],[1,0,-mu],[-1,0,-mu],[0,1,-mu],[0,-1,-mu]];
  for(let foot=0;foot<ncontact;foot++) if(model.contacts[foot]) for(const constraint of pyramid) {
    const r=row(); constraint.forEach((v,i)=>{r[nv+3*foot+i]=v;}); d.push(r); f.push(0);
  }
  return {a,b,d,f,variables};
}

/** WeightedWbc solves 1/2 x^T H x + g^T x, H=A^T A, g=-A^T b. */
export function weightedObjective(tasks: WeightedTask[], variables: number): {h: Matrix; g: number[]} {
  if (!Number.isInteger(variables) || variables < 1 || variables > 250) throw new Error('Invalid variable count.');
  const h=Array.from({length:variables},()=>Array(variables).fill(0) as number[]), g=Array(variables).fill(0) as number[];
  for(const task of tasks) {
    if(!Number.isFinite(task.weight) || task.weight < 0 || task.a.length !== task.b.length || !finite(task.b) || !rows(task.a,task.b.length,variables)) throw new Error('Invalid WBC task.');
    const w=task.weight**2;
    task.a.forEach((r,k)=>{ for(let i=0;i<variables;i++) { g[i]-=w*r[i]*task.b[k]; for(let j=0;j<variables;j++) h[i][j]+=w*r[i]*r[j]; } });
  }
  return {h,g};
}
