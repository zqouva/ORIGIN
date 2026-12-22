import { useState, type ChangeEvent } from 'react';
import type { CodeLanguage } from './codeProject';
import { parseSnippetPack, type SnippetPack } from './snippetPack';

export function SnippetPanel({ language, running, onAppend }: { language: CodeLanguage; running: boolean; onAppend: (text: string) => void }) {
  const [pack, setPack] = useState<SnippetPack | null>(null), [error, setError] = useState('');
  const load = async (event: ChangeEvent<HTMLInputElement>) => {
    const input = event.currentTarget, file = input.files?.[0]; input.value = '';
    if (!file) return;
    try { if (file.size > 65536) throw new Error('Snippet pack exceeds 64 KB.'); setPack(parseSnippetPack(await file.text())); setError(''); }
    catch (cause) { setError(cause instanceof Error ? cause.message : 'Invalid snippet pack.'); }
  };
  return <details className="origin-debug-panel"><summary>Extensions · snippet packs</summary>
    <p>Load a declarative ORIGIN snippet pack for this session. This does not run extension code or install VS Code extensions.</p>
    <label>Open snippet pack <input type="file" accept=".json,application/json" aria-label="Open snippet pack" onChange={event => void load(event)} /></label>
    {error && <p role="alert">{error}</p>}
    {pack && <><p>{pack.name} · {pack.snippets.length} snippets <button type="button" onClick={() => setPack(null)}>Unload pack</button></p><ul>{pack.snippets.filter(item => item.language === language).map((snippet, index) => <li key={index}>{snippet.name} <button type="button" disabled={running} onClick={() => onAppend(snippet.text)}>Append to file</button></li>)}</ul></>}
  </details>;
}
