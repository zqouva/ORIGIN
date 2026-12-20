/**
 * WeightedWbc task construction follows legged_control WbcBase.cpp and
 * WeightedWbc.cpp (BSD-3-Clause, see licenses/legged-control/LICENSE).
 * Browser QP backend: quadprog, Goldfarb-Idnani dual method (MIT), not qpOASES.
 * All model quantities must be supplied by a compatible dynamics provider;
 * this module has no robot or hardware interface.
 */
import { solveQP } from 'quadprog';
import { assembleConstraints, weightedObjective, type Matrix, type WbcModel, type WeightedTask } from './wbcTasks';

export interface WbcTargets {
  baseAcceleration: number[];
  contactForces: number[];
  swingPosition: number[];
  swingVelocity: number[];
  measuredPosition: number[];
  measuredVelocity: number[];
  swingKp: number;
  swingKd: number;
  weights: { base: number; swing: number; contactForce: number };
}

/** Construct the three least-squares tasks from WeightedWbc. Acceleration
 * and desired kinematics are supplied by the caller's dynamics/reference model. */
export function formulateWeightedTasks(model: WbcModel, targets: WbcTargets): WeightedTask[] {
  const constraints = assembleConstraints(model), nv = model.mass.length, nf = model.contacts.length * 3;
  const arrays = [targets.baseAcceleration, targets.contactForces, targets.swingPosition, targets.swingVelocity, targets.measuredPosition, targets.measuredVelocity];
  if (targets.baseAcceleration.length !== 6 || arrays.slice(1).some(a => a.length !== nf) || arrays.some(a => !a.every(Number.isFinite)) || ![targets.swingKp, targets.swingKd, ...Object.values(targets.weights)].every(x => Number.isFinite(x) && x >= 0)) throw new Error('Invalid WBC targets.');
  const makeRow = () => Array(constraints.variables).fill(0) as number[];
  const base: Matrix = [], swing: Matrix = [], force: Matrix = [], swingB: number[] = [];
  for (let i = 0; i < 6; i++) { const row = makeRow(); row[i] = 1; base.push(row); }
  for (let j = 0; j < nf; j++) {
    const forceRow = makeRow(); forceRow[nv + j] = 1; force.push(forceRow);
    if (!model.contacts[Math.floor(j / 3)]) {
      const row = makeRow();
      for (let i = 0; i < nv; i++) row[i] = model.jacobian[j][i];
      const jdotv = model.jacobianDot[j].reduce((sum, x, i) => sum + x * model.velocity[i], 0);
      swing.push(row);
      swingB.push(targets.swingKp * (targets.swingPosition[j] - targets.measuredPosition[j]) + targets.swingKd * (targets.swingVelocity[j] - targets.measuredVelocity[j]) - jdotv);
    }
  }
  return [
    { a: swing, b: swingB, weight: targets.weights.swing },
    { a: base, b: [...targets.baseAcceleration], weight: targets.weights.base },
    { a: force, b: [...targets.contactForces], weight: targets.weights.contactForce },
  ];
}

export interface WbcSolution { acceleration: number[]; forces: number[]; torques: number[]; objective: number; maxViolation: number }

/** Strictly convex regularized weighted QP with verified primal constraints.
 * Unlike upstream qpOASES, quadprog requires a positive definite Hessian. */
export function solveWeightedWbc(model: WbcModel, targets: WbcTargets, regularization = 1e-8): WbcSolution {
  if (!Number.isFinite(regularization) || regularization <= 0 || regularization > 1) throw new Error('Invalid WBC regularization.');
  const constraints = assembleConstraints(model), n = constraints.variables;
  const { h, g } = weightedObjective(formulateWeightedTasks(model, targets), n);
  // quadprog uses 1-based arrays and A^T x >= b; ORIGIN stores rows D x <= f.
  const dmat: number[][] = [[], ...h.map((row, i) => [0, ...row.map((v, j) => v + (i === j ? regularization : 0))])];
  const dvec = [0, ...g.map(x => -x)];
  const rows = [...constraints.a, ...constraints.d.map(row => row.map(x => -x))];
  const rhs = [0, ...constraints.b, ...constraints.f.map(x => -x)];
  const amat: number[][] = [[], ...Array.from({length:n}, (_, i) => [0, ...rows.map(row => row[i])])];
  const result = solveQP(dmat, dvec, amat, rhs, constraints.a.length);
  if (result.message || !result.solution || result.solution.length < n + 1) throw new Error(`WBC QP failed: ${result.message || 'no solution'}`);
  const x = result.solution.slice(1, n + 1);
  if (!x.every(Number.isFinite)) throw new Error('WBC QP returned non-finite values.');
  const dot = (a: number[]) => a.reduce((sum, v, i) => sum + v * x[i], 0);
  const eq = constraints.a.map((row, i) => Math.abs(dot(row) - constraints.b[i]));
  const ineq = constraints.d.map((row, i) => Math.max(0, dot(row) - constraints.f[i]));
  const maxViolation = Math.max(0, ...eq, ...ineq);
  if (maxViolation > 1e-5) throw new Error(`WBC QP constraint violation: ${maxViolation}`);
  const nv = model.mass.length, nf = model.contacts.length * 3;
  const objective = 0.5 * x.reduce((sum, xi, i) => sum + xi * h[i].reduce((s, hij, j) => s + hij*x[j], 0), 0) + g.reduce((sum, gi, i) => sum + gi*x[i], 0);
  return { acceleration: x.slice(0,nv), forces: x.slice(nv,nv+nf), torques: x.slice(nv+nf), objective, maxViolation };
}

/** Centroidal base-acceleration target used by WbcBase::formulateBaseAccelTask.
 * The caller supplies the desired Pinocchio centroidal matrix A, its time
 * derivative, v and momentum rate. This solves Ab * baseAccel = hdot - Adot*v
 * - Aj*jointAccel rather than explicitly inverting Ab. */
export function centroidalBaseAcceleration(momentum: Matrix, momentumDot: Matrix, velocity: number[], momentumRate: number[], jointVelocity: number[], previousJointVelocity: number[], period: number): number[] {
  const nv = velocity.length, na = nv - 6;
  const validMatrix = (m: Matrix) => m.length === 6 && m.every(row => row.length === nv && row.every(Number.isFinite));
  if (na < 0 || nv > 106 || !validMatrix(momentum) || !validMatrix(momentumDot) || momentumRate.length !== 6 || jointVelocity.length !== na || previousJointVelocity.length !== na || ![...velocity,...momentumRate,...jointVelocity,...previousJointVelocity,period].every(Number.isFinite) || period <= 0) throw new Error('Invalid centroidal acceleration inputs.');
  const jointAccel=jointVelocity.map((v,i)=>(v-previousJointVelocity[i])/period);
  const aug=momentum.map((row,i)=>[...row.slice(0,6),momentumRate[i]-momentumDot[i].reduce((s,v,j)=>s+v*velocity[j],0)-row.slice(6).reduce((s,v,j)=>s+v*jointAccel[j],0)]);
  for(let col=0;col<6;col++) {
    let pivot=col; for(let r=col+1;r<6;r++) if(Math.abs(aug[r][col])>Math.abs(aug[pivot][col])) pivot=r;
    if(Math.abs(aug[pivot][col])<1e-12) throw new Error('Singular floating-base centroidal matrix.');
    [aug[col],aug[pivot]]=[aug[pivot],aug[col]];
    for(let r=col+1;r<6;r++) { const scale=aug[r][col]/aug[col][col]; for(let j=col;j<7;j++) aug[r][j]-=scale*aug[col][j]; }
  }
  const out=Array(6).fill(0) as number[];
  for(let i=5;i>=0;i--) { let value=aug[i][6]; for(let j=i+1;j<6;j++) value-=aug[i][j]*out[j]; out[i]=value/aug[i][i]; }
  return out;
}
