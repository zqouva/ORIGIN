import RAPIER from '@dimforge/rapier3d-compat';
import { TrainingEngine, type TrainingRequest } from './trainingEngine';

self.onmessage = async (event: MessageEvent<TrainingRequest>) => {
  try {
    await RAPIER.init();
    const engine = new TrainingEngine(event.data);
    for (let i=0; i<event.data.episodes; i++) {
      const progress = engine.runEpisode(i);
      self.postMessage({type:'progress',...progress});
    }
    self.postMessage({type:'done',policy:engine.policy});
  } catch (error) { self.postMessage({type:'error',message:error instanceof Error ? error.message : 'Training failed.'}); }
};
