// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: topology boundary tests
// @purpose: verify behavior of the robot to sutura finite-state adapter
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { analyzeTopology } from './robotBoundary';

test('refines a declared link chain', () => {
 const out=analyzeTopology({a:{},b:{},c:{}},{ab:{parentLinkId:'a',childLinkId:'b'},bc:{parentLinkId:'b',childLinkId:'c'}});
 assert.equal(out?.links,3);assert.equal(out?.classes,3); assert.equal(new Set(Object.values(out!.classByLink)).size,3);
});
test('empty, unknown edges, and oversized inputs are bounded', () => {
 assert.equal(analyzeTopology({},{}),null);
 assert.equal(analyzeTopology({a:{}},{bad:{parentLinkId:'a',childLinkId:'missing'}})?.classes,1);
 assert.throws(()=>analyzeTopology(Object.fromEntries(Array.from({length:501},(_,i)=>[String(i),{}])),{}),RangeError);
});
