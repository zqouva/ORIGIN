/** DIAL-MPC BaseEnv act2joint/act2tau and get_foot_step, Apache-2.0.
 * These are pure environment helpers, not a MuJoCo dynamics implementation. */
type Range = readonly [number, number];
export function dialJointTargets(actions: number[], jointRange: Range[], physicalRange: Range[], actionScale = 1): number[] {
  if (!Number.isFinite(actionScale) || actions.length !== jointRange.length || actions.length !== physicalRange.length || actions.some(x => !Number.isFinite(x)) || [...jointRange, ...physicalRange].some(r => r.length !== 2 || !r.every(Number.isFinite) || r[0] > r[1])) throw new Error('Invalid DIAL action or ranges.');
  return actions.map((x, i) => {
    const range=jointRange[i], physical=physicalRange[i];
    const target=range[0]+((x*actionScale+1)/2)*(range[1]-range[0]);
    return Math.max(physical[0],Math.min(physical[1],target));
  });
}
export function dialTorques(targets: number[], positions: number[], velocities: number[], kp: number[], kd: number[], torqueRange: Range[]): number[] {
  const n=targets.length;
  if ([positions,velocities,kp,kd,torqueRange].some(a=>a.length!==n) || [...targets,...positions,...velocities,...kp,...kd].some(x=>!Number.isFinite(x)) || kp.some(x=>x<0) || kd.some(x=>x<0) || torqueRange.some(r=>r.length!==2 || !r.every(Number.isFinite) || r[0]>r[1])) throw new Error('Invalid DIAL torque input.');
  return targets.map((x,i)=>Math.max(torqueRange[i][0],Math.min(torqueRange[i][1],kp[i]*(x-positions[i])-kd[i]*velocities[i])));
}
export function footStepHeights(dutyRatio: number, cadence: number, amplitude: number, phases: number[], time: number): number[] {
  if (![dutyRatio,cadence,amplitude,time,...phases].every(Number.isFinite) || dutyRatio<0 || dutyRatio>1 || cadence<0 || amplitude<0) throw new Error('Invalid DIAL gait parameters.');
  const tau=2*Math.PI, t=time*tau*cadence+Math.PI;
  return phases.map(phase=>{
    let angle=((t+Math.PI-tau*phase)%tau+tau)%tau-Math.PI;
    if (dutyRatio < 1) angle*=.5/(1-dutyRatio);
    const v=dutyRatio<1 ? Math.cos(Math.max(-Math.PI/2,Math.min(Math.PI/2,angle))) : 0;
    return amplitude*(Math.abs(v)>=1e-6 ? Math.abs(v) : 0);
  });
}
