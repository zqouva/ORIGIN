import RAPIER from '@dimforge/rapier3d-compat';
import { sampleVelocities, type SamplingRequest } from './sampling';

const ready = RAPIER.init();
self.onmessage = async (event: MessageEvent<SamplingRequest>) => {
  try { await ready; self.postMessage({ result: sampleVelocities(event.data) }); }
  catch (error) { self.postMessage({ error: error instanceof Error ? error.message : 'Controller failed.' }); }
};
