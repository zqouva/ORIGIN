import loadMujoco from '@mujoco/mujoco';
import wasmUrl from '@mujoco/mujoco/mujoco.wasm?url';
import type { MainModule } from '@mujoco/mujoco';
let pending:Promise<MainModule> | undefined;
/** Load once, lazily. Emscripten resources are managed by each physics session. */
export function loadMujocoRuntime():Promise<MainModule> {
  pending ??= loadMujoco({locateFile:(path:string)=>path.endsWith('.wasm')?wasmUrl:path}).catch(error=>{pending=undefined;throw error;});
  return pending;
}
