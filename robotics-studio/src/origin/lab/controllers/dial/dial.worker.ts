import RAPIER from '@dimforge/rapier3d-compat';
import {planDial, type DialRequest} from './rapierAdapter';
import type {Trajectory} from './reverse';
const ready = RAPIER.init();
let mean: Trajectory | undefined;
self.onmessage = async (event: MessageEvent<DialRequest>) => {
  try { await ready; const result = planDial(event.data,mean); mean = result.mean; self.postMessage({result}); }
  catch (error) { self.postMessage({error:error instanceof Error ? error.message : 'DIAL rollout failed.'}); }
};
