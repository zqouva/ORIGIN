// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: WebAssembly text assembler worker
// @purpose: assemble WAT modules and optionally run their main export
// @timestamp: 2026-12-06
import wabtFactory from 'wabt';

self.onmessage = async (event: MessageEvent<{ code: string; run: boolean; path?: string }>) => {
  try {
    const wabt = await wabtFactory();
    const parsed = wabt.parseWat(event.data.path ?? 'main.wat', event.data.code);
    let bytes: Uint8Array;
    try { parsed.resolveNames(); parsed.validate(); bytes = parsed.toBinary({}).buffer; }
    finally { parsed.destroy(); }
    if (event.data.run) {
      const module = await WebAssembly.compile(bytes as BufferSource);
      if (WebAssembly.Module.imports(module).length) throw new Error('Running imported functions or WASI modules is not supported here. Assemble and download instead.');
      const { exports } = await WebAssembly.instantiate(module);
      if (typeof exports.main !== 'function') throw new Error('Export a no-argument function named main to run this module.');
      const result = exports.main();
      self.postMessage({ type: 'result', output: result === undefined ? 'main returned no value.' : `main returned: ${String(result)}` });
    } else {
      const buffer = bytes.slice().buffer;
      self.postMessage({ type: 'binary', buffer }, { transfer: [buffer] });
    }
  } catch (error) { self.postMessage({ type: 'error', message: error instanceof Error ? error.message : String(error) }); }
};
export {};
