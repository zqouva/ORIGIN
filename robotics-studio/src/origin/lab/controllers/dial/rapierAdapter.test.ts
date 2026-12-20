import {test} from 'node:test';
import assert from 'node:assert/strict';
import {DEFAULT_LINK, DEFAULT_JOINT, type RobotData} from '@/types';
import {createRapierSimulation} from '../../rapierPhysics';
import {planDial} from './rapierAdapter';

test('DIAL reverse drives bounded motor targets from independent Rapier snapshots', async()=>{
  const base={...structuredClone(DEFAULT_LINK),id:'base',name:'base'}, arm={...structuredClone(DEFAULT_LINK),id:'arm',name:'arm'};
  const joint={...structuredClone(DEFAULT_JOINT),id:'joint',name:'joint',parentLinkId:'base',childLinkId:'arm'};
  const robot: RobotData={name:'test',rootLinkId:'base',links:{base,arm},joints:{joint}};
  const sim=await createRapierSimulation(robot);
  try {
    const request={snapshot:sim.world.takeSnapshot(),rootHandle:sim.bodies.get('base')!.handle,joints:[{handle:sim.joints.get('joint')!.handle,lower:-.5,upper:.5,neutral:0}],targetSpeed:.2,seed:7};
    const before=sim.bodies.get('base')!.translation(), result=planDial(request);
    assert.deepEqual(planDial(request),result); assert.ok(Number.isFinite(result.cost)); assert.ok(result.positions[0]>=-.5 && result.positions[0]<=.5);
    assert.deepEqual(sim.bodies.get('base')!.translation(),before);
    const second=planDial(request,result.mean);
    assert.ok(Number.isFinite(second.positions[0]));
    assert.ok(Math.abs(second.positions[0]) > 1e-8, 'shifted plan should update the target');
  } finally {sim.world.free();}
});
