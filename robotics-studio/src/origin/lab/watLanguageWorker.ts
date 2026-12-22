import { createWatLSP } from '@emnudge/wat-lsp';
import treeSitterUrl from '@emnudge/wat-lsp/wasm/tree-sitter.wasm?url';
import watLspUrl from '@emnudge/wat-lsp/wasm/wat_lsp_rust_bg.wasm?url';

const ready = createWatLSP({treeSitterWasmPath:treeSitterUrl, watLspWasmPath:watLspUrl});
let documentText: string | undefined;
type Method = 'diagnostics' | 'hover' | 'definition' | 'references' | 'completion';
self.onmessage = async (event: MessageEvent<{id:number;text:string;method:Method;line:number;column:number;includeDeclaration?:boolean}>) => {
  const {id,text,method,line,column,includeDeclaration} = event.data;
  try {
    const server = await ready;
    if (text !== documentText) { server.parse(text); documentText = text; }
    const result = method === 'diagnostics' ? server.provideDiagnostics() : method === 'hover' ? server.provideHover(line,column) : method === 'definition' ? server.provideDefinition(line,column) : method === 'references' ? server.provideReferences(line,column,!!includeDeclaration) : server.provideCompletion(line,column);
    self.postMessage({id,result});
  } catch (error) { self.postMessage({id,error:error instanceof Error ? error.message : 'WAT language service failed.'}); }
};
export {};
