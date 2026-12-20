import {test} from 'node:test';
import assert from 'node:assert/strict';
import {SwingTrajectoryPlanner} from './swingTrajectory';
const config={liftOffVelocity:.2,touchDownVelocity:-.1,swingHeight:.1,swingTimeScale:.4};
test('swing spline uses start/mid/end heights and scaled endpoint velocities',()=>{
 const planner=new SwingTrajectoryPlanner({eventTimes:[1,1.2],contacts:[[true],[false],[true]],liftOffHeights:[[0,0,.03]],touchDownHeights:[[0,.03,.03]]},config);
 const start=planner.sample(0,1), mid=planner.sample(0,1.1), nearEnd=planner.sample(0,1.2-1e-8), end=planner.sample(0,1.2);
 assert.ok(Math.abs(start.position)<1e-12); assert.ok(Math.abs(start.velocity-.1)<1e-12);
 assert.ok(Math.abs(mid.position-.08)<1e-12); assert.ok(Math.abs(mid.velocity)<1e-12);
 assert.ok(Math.abs(nearEnd.position-.03)<1e-8); assert.ok(Math.abs(nearEnd.velocity+.05)<1e-6); assert.equal(end.position,.03);
});
test('multi-phase swings share a trajectory and reject unbounded swings',()=>{
 const schedule={eventTimes:[1,1.1,1.4],contacts:[[true],[false],[false],[true]],liftOffHeights:[[0,0,0,0]],touchDownHeights:[[0,0,0,0]]};
 const planner=new SwingTrajectoryPlanner(schedule,config);
 const before=planner.sample(0,1.1-1e-9), after=planner.sample(0,1.1);
 assert.ok(Math.abs(before.position-after.position)<1e-8); assert.ok(Math.abs(before.velocity-after.velocity)<1e-7);
 assert.throws(()=>new SwingTrajectoryPlanner({...schedule,contacts:[[false],[false],[false],[true]]},config),/requires both/);
});
