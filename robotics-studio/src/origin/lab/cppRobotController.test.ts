import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runClangProject } from './clangWorkspace';
import type { CodeProject } from './codeProject';
import type { RobotSnapshot } from './robotReferences';

const source = (name: string) => readFileSync(`scripts/projects/vesper_articulated/${name}`, 'utf8');
const names = ['neck_yaw_joint', 'left_shoulder_pitch_joint', 'right_shoulder_pitch_joint'];
const snapshot: RobotSnapshot = {name:'Vesper',links:[],joints:names.map(id => ({id,name:id,type:'revolute',parent:'a',child:'b',position:0,lower:-1,upper:1,controllable:true,reference:null}))};
const project: CodeProject = {format:'origincode',version:1,language:'cpp',entry:'main.cpp',buildSources:['main.cpp'],includeDirs:[],files:[{path:'main.cpp',content:source('main.cpp')},{path:'origin_robot.hpp',content:source('origin_robot.hpp')},{path:'vesper_network.hpp',content:source('vesper_network.hpp')}]};

test('Vesper C++ runs the ORIGIN evaluator and untrained neural network to emit bounded robot targets', {timeout:120000}, async () => {
  const wasm = readFileSync('public/origin-core/robotics-l0.wasm');
  const coreUrl = `data:application/wasm;base64,${wasm.toString('base64')}`;
  const targets: {id:string; position:number}[] = [];
  const result = await runClangProject(project, '', undefined, undefined, undefined, false, {snapshot, coreUrl, onPosition: (id, position) => targets.push({id,position})});
  assert.deepEqual(result.errors, []); assert.equal(result.exitCode, 0, result.output);
  assert.match(result.output, /ORIGIN virtual motion complete/);
  assert.equal(targets.length, 27);
  assert.ok(targets.some(target => target.id === 'left_shoulder_pitch_joint' && target.position > .1));
  assert.ok(targets.every(target => Number.isFinite(target.position) && Math.abs(target.position) <= .15000000001));
  const phaseOne = targets.slice(3, 6);
  const expected = .15 * Math.tanh(.5) / Math.tanh(1);
  assert.ok(Math.abs(phaseOne[1].position - expected) < 1e-10);
  assert.ok(Math.abs(phaseOne[2].position + expected) < 1e-10);
  assert.ok(targets.slice(-3).every(target => target.position === 0));
});
