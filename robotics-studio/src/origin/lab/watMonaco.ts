import type * as Monaco from 'monaco-editor';
import type { CompletionItem, Diagnostic, DefinitionResult, HoverResult, ReferenceResult, Range } from '@emnudge/wat-lsp';

type Method = 'diagnostics' | 'hover' | 'definition' | 'references' | 'completion';
const isWat = (model: Monaco.editor.ITextModel | null): model is Monaco.editor.ITextModel => !!model && model.uri.scheme === 'file' && model.uri.path.startsWith('/origin/wat/') && model.uri.path.endsWith('.wat');
const range = (r: Range) => ({startLineNumber:r.start.line+1,startColumn:r.start.character+1,endLineNumber:r.end.line+1,endColumn:r.end.character+1});
/** Single-document WAT language service. Worker receives snapshots, never other project files. */
export function registerWatMonaco(monaco: typeof Monaco, editor: Monaco.editor.IStandaloneCodeEditor, status: (text:string)=>void) {
  let worker: Worker | null = null, next = 0, timer: ReturnType<typeof setTimeout> | undefined, disposed = false;
  const pending = new Map<number, {resolve:(value:unknown)=>void;reject:(reason:Error)=>void;timer:ReturnType<typeof setTimeout>}>();
  function fail(error: Error) { for (const p of pending.values()) { clearTimeout(p.timer); p.reject(error); } pending.clear(); }
  function request(model: Monaco.editor.ITextModel, method: Method, position?: Monaco.Position, includeDeclaration = false): Promise<unknown> {
    if (!isWat(model) || disposed) return Promise.resolve(null);
    if (!worker) {
      status('Starting'); worker = new Worker(new URL('./watLanguageWorker.ts', import.meta.url), {type:'module'});
      worker.onmessage = (event: MessageEvent<{id:number;result?:unknown;error?:string}>) => { const p = pending.get(event.data.id); if (!p) return; clearTimeout(p.timer); pending.delete(event.data.id); if (event.data.error) { status(`Unavailable: ${event.data.error}`); p.reject(new Error(event.data.error)); } else { status('Ready'); p.resolve(event.data.result); } };
      worker.onerror = event => { status(`Unavailable: ${event.message || 'worker error'}`); fail(new Error(event.message || 'WAT worker error')); };
    }
    const id = ++next;
    return new Promise((resolve,reject) => { const timeout = setTimeout(() => { pending.delete(id); status('Unavailable: startup timed out'); reject(new Error('WAT language service timed out.')); },30000); pending.set(id,{resolve,reject,timer:timeout}); worker!.postMessage({id,text:model.getValue(),method,line:(position?.lineNumber ?? 1)-1,column:(position?.column ?? 1)-1,includeDeclaration}); });
  }
  const safe = async (model: Monaco.editor.ITextModel, method: Method, position?: Monaco.Position, includeDeclaration = false) => { try { return await request(model,method,position,includeDeclaration); } catch { return null; } };
  function check() {
    clearTimeout(timer); const model = editor.getModel(); if (!isWat(model)) { status('Off'); return; }
    const version = model.getVersionId();
    timer = setTimeout(() => { void safe(model,'diagnostics').then(result => {
      if (disposed || editor.getModel() !== model || model.isDisposed() || model.getVersionId() !== version || !Array.isArray(result)) return;
      monaco.editor.setModelMarkers(model,'origin-wat-lsp',(result as Diagnostic[]).map(item => ({...range(item.range),message:item.message,source:'WAT language server',severity:item.severity === 1 ? monaco.MarkerSeverity.Error : item.severity === 2 ? monaco.MarkerSeverity.Warning : item.severity === 3 ? monaco.MarkerSeverity.Info : monaco.MarkerSeverity.Hint})));
    }); },300);
  }
  const subscriptions: Monaco.IDisposable[] = [editor.onDidChangeModel(check), editor.onDidChangeModelContent(check),
    monaco.languages.registerHoverProvider('origin-wat',{async provideHover(model,position) { if (!isWat(model)) return null; const result = await safe(model,'hover',position) as HoverResult | null; return result?.contents ? {contents:[{value:result.contents.value}],...(result.range ? {range:range(result.range)} : {})} : null; }}),
    monaco.languages.registerDefinitionProvider('origin-wat',{async provideDefinition(model,position) { if (!isWat(model)) return null; const result = await safe(model,'definition',position) as DefinitionResult | null; return result?.range ? {uri:model.uri,range:range(result.range)} : null; }}),
    monaco.languages.registerReferenceProvider('origin-wat',{async provideReferences(model,position,context) { if (!isWat(model)) return []; const result = await safe(model,'references',position,context.includeDeclaration) as ReferenceResult[] | null; return Array.isArray(result) ? result.map(item => ({uri:model.uri,range:range(item.range)})) : []; }}),
    monaco.languages.registerCompletionItemProvider('origin-wat',{async provideCompletionItems(model,position) { if (!isWat(model)) return {suggestions:[]}; const items = await safe(model,'completion',position) as CompletionItem[] | null, word = model.getWordUntilPosition(position); const r = {startLineNumber:position.lineNumber,endLineNumber:position.lineNumber,startColumn:word.startColumn,endColumn:word.endColumn}; return {suggestions:(Array.isArray(items) ? items : []).map(item => ({label:item.label,kind:monaco.languages.CompletionItemKind.Keyword,detail:item.detail,documentation:item.documentation,insertText:item.insertText ?? item.label,range:r}))}; }})];
  check();
  return {dispose() { disposed=true; clearTimeout(timer); for (const item of subscriptions) item.dispose(); worker?.terminate(); fail(new Error('WAT language service stopped.')); const model=editor.getModel(); if (isWat(model)) monaco.editor.setModelMarkers(model,'origin-wat-lsp',[]); }};
}
