import {test} from 'node:test';
import assert from 'node:assert/strict';
import {quadraticSpline} from './quadraticSpline';
import {diffusionScales, interpolateNodes, reverseOnce, shiftNodes} from './reverse';
const near = (a: number, b: number, tolerance = 2e-6) => assert.ok(Math.abs(a-b) < tolerance, `${a} != ${b}`);

test('quadratic spline matches jax-cosmo k=2 on pinned fixture', () => {
  const expected = [0.20000002,-0.13714278,-0.33285716,-0.38714287,-0.29999998,-0.07142854,0.2985714,0.6442857,0.8000001,0.76571417,0.54142857,0.27142856,0.09999999,0.02714288,0.0528571,0.17714283,0.4];
  const actual = quadraticSpline([0,.25,.5,.75,1],[.2,-.3,.8,.1,.4],expected.map((_,i)=>i/16));
  actual.forEach((value,i)=>near(value,expected[i]));
  quadraticSpline([0,.1,.4,1],[1,-.2,.5,.2],[-.1,0,.05,.2,.75,1,1.1]).forEach((v,i)=>near(v,[3.11714339,1.00000012,.28535724,-.48285723,.99027789,.20000005,-.38222235][i]));
  assert.throws(()=>quadraticSpline([0,0,1],[0,1,2],[0]));
});

test('reverse update matches JAX fixed-noise reference and keeps first node', () => {
  const noise = [.7,.5,-.3,-.2,-.4,.6]; let i=0;
  const result = reverseOnce([[.1],[-.2],[.4]], {samples:2,horizon:4,temperature:.7,noiseScale:[.5,.8,1]}, () => noise[i++], actions => -actions.reduce((sum,row)=>sum+(row[0]-.25)**2,0)/actions.length);
  [0.6805256009,0.0236415118,0.2958328724].forEach((x,i)=>near(result.weights[i],x));
  [0.1,0.0646449625,0.2100272179].forEach((x,i)=>near(result.mean[i][0],x));
  [-0.01175,-0.3568325,-0.0973125].forEach((x,i)=>near(result.rewards[i],x));
});

test('schedule, shift, and equal-reward fallback are bounded', () => {
  assert.deepEqual(diffusionScales(3,.5,.5,1,1),[.125,.25,.5]);
  const result = reverseOnce([[0],[.1],[.2]], {samples:2,horizon:4,temperature:1,noiseScale:[1,1,1]}, () => 0, () => 1);
  result.weights.forEach(weight=>near(weight,1/3));
  const shifted = shiftNodes([[0],[.5],[1]], 4);
  near(shifted[0][0], interpolateNodes([[0],[.5],[1]],4)[1][0]);
  near(shifted.at(-1)![0],0);
});
