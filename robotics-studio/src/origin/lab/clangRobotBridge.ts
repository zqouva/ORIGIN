import type { BrowserExecutionImportContext } from '@wasm-idle/llvm-core/clang';
import type { RobotSnapshot } from './robotReferences';

/** Isolated C ABI for virtual robot data and the real ORIGIN L0 WASM evaluator. */
export type ClangRobotBridge = { snapshot: RobotSnapshot; coreUrl: string; onPosition: (id: string, position: number) => void };
export async function createClangRobotImports(context: BrowserExecutionImportContext, bridge?: ClangRobotBridge): Promise<WebAssembly.Imports> {
  const imports = WebAssembly.Module.imports(context.module);
  const needsRobot = imports.some(item => item.module === 'origin_robot');
  const needsCore = imports.some(item => item.module === 'origin_core');
  if (!needsRobot && !needsCore) return {};
  if (!bridge) throw new Error('This program requires a writable robot model in ORIGIN Studio.');
  const snapshot = structuredClone(bridge.snapshot);
  let count = 0, slept = 0;
  const memory = () => {
    const mem = context.instance.current?.exports.memory;
    if (!(mem instanceof WebAssembly.Memory)) throw new Error('C++ program memory is unavailable.');
    return mem;
  };
  const bytes = (pointer: number, length: number) => {
    const mem = memory();
    if (!Number.isInteger(pointer) || !Number.isInteger(length) || pointer < 0 || length < 0 || pointer + length > mem.buffer.byteLength || length > 8192) throw new Error('Invalid robot API string buffer.');
    return new Uint8Array(mem.buffer, pointer, length);
  };
  const text = (ptr: number, length: number) => new TextDecoder('utf-8', {fatal:true}).decode(bytes(ptr, length));
  const parts = (kind: number) => kind === 0 ? snapshot.joints : kind === 1 ? snapshot.links : [];
  const robot = {
    part_count: (kind: number) => parts(kind).length,
    part_find: (kind: number, ptr: number, length: number) => {
      const ref = text(ptr, length), all = parts(kind);
      const exact = all.findIndex(part => part.id === ref);
      if (exact >= 0) return exact;
      const matches = all.map((part, index) => part.name === ref ? index : -1).filter(index => index >= 0);
      return matches.length === 1 ? matches[0] : -1;
    },
    part_text: (kind: number, index: number, field: number, ptr: number, capacity: number) => {
      const part = parts(kind)[index]; if (!part || !Number.isInteger(index)) return -1;
      const value = field === 0 ? part.id : field === 1 ? part.name : field === 2 ? part.reference?.hardwareId ?? '' : field === 3 ? part.reference?.notes ?? '' : null;
      if (value === null) return -1;
      const encoded = new TextEncoder().encode(value), destination = bytes(ptr, capacity);
      destination.set(encoded.subarray(0, capacity)); return encoded.length;
    },
    joint_value: (index: number, field: number) => {
      const joint = snapshot.joints[index]; if (!joint || !Number.isInteger(index)) return NaN;
      return field === 0 ? joint.position : field === 1 ? joint.lower ?? NaN : field === 2 ? joint.upper ?? NaN : NaN;
    },
    set_position: (index: number, value: number) => {
      const joint = snapshot.joints[index];
      if (!joint || !Number.isInteger(index) || !joint.controllable || !Number.isFinite(value) || (joint.lower !== null && value < joint.lower) || (joint.upper !== null && value > joint.upper)) return -1;
      if (++count > 10000) throw new Error('Robot command limit reached (10000 per run).');
      bridge.onPosition(joint.id, value); joint.position = value; return 0;
    },
    sleep_ms: (ms: number) => {
      if (!Number.isInteger(ms) || ms < 0 || ms > 1000 || (slept += ms) > 120000) throw new Error('Robot sleep limit exceeded.');
      if (typeof SharedArrayBuffer === 'undefined') throw new Error('C++ robot timing requires cross-origin isolated shared memory.');
      if (ms) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
      return 0;
    },
  };
  if (!needsCore) return { origin_robot: robot };
  const response = await fetch(bridge.coreUrl);
  if (!response.ok) throw new Error(`Could not load ORIGIN core: HTTP ${response.status}.`);
  const module = await WebAssembly.instantiate(await response.arrayBuffer());
  const motion = module.instance.exports.origin_motion;
  if (typeof motion !== 'function') throw new Error('ORIGIN core does not provide its motion primitive.');
  return { origin_robot: robot, origin_core: { motion } };
}
