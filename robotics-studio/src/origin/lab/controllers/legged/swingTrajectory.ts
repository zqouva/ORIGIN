/**
 * SwingTrajectoryPlanner from legged_control, with CubicSpline and SplineCpg
 * from OCS2 (BSD-3-Clause, licenses/legged-control/OCS2-LICENSE).
 * Cubic/SplineCpg reference: OCS2 26386754b8bf31ab78b503971d0cbf4fdbcd7cb4.
 * Contact modes are supplied explicitly, rather than through OCS2's mode IDs.
 */
export interface SwingConfig { liftOffVelocity:number; touchDownVelocity:number; swingHeight:number; swingTimeScale:number }
export interface SwingSchedule { eventTimes:number[]; contacts:boolean[][]; liftOffHeights:number[][]; touchDownHeights:number[][]; maxHeights?:number[][] }
export interface SwingPoint { position:number; velocity:number; acceleration:number }
type Node = {time:number; position:number; velocity:number};
type Segment = {start:Node; middle:Node; end:Node} | {stance:number};
function cubic(start:Node,end:Node,time:number):SwingPoint {
  const dt=end.time-start.time, t=(time-start.time)/dt, dp=end.position-start.position, dv=end.velocity-start.velocity;
  const c0=start.position, c1=start.velocity*dt, c2=-(3*start.velocity+dv)*dt+3*dp, c3=(2*start.velocity+dv)*dt-2*dp;
  return {position:((c3*t+c2)*t+c1)*t+c0,velocity:(3*c3*t*t+2*c2*t+c1)/dt,acceleration:(6*c3*t+2*c2)/(dt*dt)};
}
/** One explicit contact vector per phase; eventTimes length is phases minus one. */
export class SwingTrajectoryPlanner {
  private readonly segments:Segment[][]; private readonly events:number[];
  constructor(schedule:SwingSchedule, config:SwingConfig) {
    const phases=schedule.contacts.length, feet=schedule.contacts[0]?.length ?? 0;
    if(phases<1 || feet<1 || feet>12 || schedule.eventTimes.length!==phases-1 || schedule.eventTimes.some((t,i)=>!Number.isFinite(t)||(i>0&&t<=schedule.eventTimes[i-1])) || schedule.contacts.some(p=>p.length!==feet||p.some(v=>typeof v!=='boolean')) || !Object.values(config).every(Number.isFinite) || config.swingHeight<0 || config.swingTimeScale<=0) throw new Error('Invalid swing schedule.');
    const validate=(m:number[][]) => m.length===feet && m.every(row=>row.length===phases && row.every(Number.isFinite));
    if(!validate(schedule.liftOffHeights)||!validate(schedule.touchDownHeights)||(schedule.maxHeights && !validate(schedule.maxHeights))) throw new Error('Invalid swing heights.');
    this.events=[...schedule.eventTimes];
    this.segments=Array.from({length:feet},(_,foot)=>schedule.contacts.map((phase,p):Segment=>{
      if(phase[foot]) return {stance:schedule.liftOffHeights[foot][p]};
      let start=p-1; while(start>=0&&!schedule.contacts[start][foot]) start--;
      let end=p+1; while(end<phases&&!schedule.contacts[end][foot]) end++;
      if(start<0 || end===phases) throw new Error(`Swing for foot ${foot} requires both lift-off and touch-down events.`);
      const t0=this.events[start], t1=this.events[end-1], scale=Math.min(1,(t1-t0)/config.swingTimeScale);
      const z0=schedule.liftOffHeights[foot][p], z1=schedule.touchDownHeights[foot][p];
      const max=schedule.maxHeights?.[foot][p] ?? Math.max(z0,z1);
      return {start:{time:t0,position:z0,velocity:scale*config.liftOffVelocity},middle:{time:(t0+t1)/2,position:max+scale*config.swingHeight,velocity:0},end:{time:t1,position:z1,velocity:scale*config.touchDownVelocity}};
    }));
  }
  sample(foot:number,time:number):SwingPoint {
    if(!Number.isInteger(foot)||foot<0||foot>=this.segments.length||!Number.isFinite(time)) throw new Error('Invalid swing sample.');
    let phase=0; while(phase<this.events.length && time>=this.events[phase]) phase++;
    const segment=this.segments[foot][phase];
    if('stance' in segment) return {position:segment.stance,velocity:0,acceleration:0};
    return time<segment.middle.time ? cubic(segment.start,segment.middle,time) : cubic(segment.middle,segment.end,time);
  }
}
