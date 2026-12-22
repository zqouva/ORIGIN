import Editor from '@monaco-editor/react';
import { useEffect, useRef } from 'react';
import type { editor } from 'monaco-editor';
import '@/features/code-editor/utils/monacoLoader';
import 'monaco-editor/esm/vs/basic-languages/cpp/cpp.contribution';
import 'monaco-editor/esm/vs/basic-languages/python/python.contribution';
import 'monaco-editor/esm/vs/basic-languages/rust/rust.contribution';
import 'monaco-editor/esm/vs/basic-languages/markdown/markdown.contribution';
import { useUIStore } from '@/store/uiStore';

function languageFor(path: string): string {
  if (/\.(c|h|cpp|hpp|cc|cxx)$/.test(path)) return 'cpp';
  if (/\.pyi?$/.test(path)) return 'python';
  if (/\.rs$/.test(path)) return 'rust';
  if (/\.(md|markdown)$/.test(path)) return 'markdown';
  if (/\.(xml|urdf|xacro)$/.test(path)) return 'xml';
  return 'plaintext';
}
export default function LiveEditor({ path, value, disabled, onChange, jump }: { path: string; value: string; disabled: boolean; onChange: (text: string) => void; jump?: { line: number; column: number; id: number } }) {
  const theme = useUIStore(s => s.theme);
  const editorRef = useRef<editor.IStandaloneCodeEditor | null>(null);
  useEffect(() => { if (jump && editorRef.current) { editorRef.current.setPosition({lineNumber: jump.line, column: jump.column}); editorRef.current.revealLineInCenter(jump.line); editorRef.current.focus(); } }, [jump, path]);
  return <div className="origin-monaco"><Editor height="100%" path={`file:///origin/${path}`} language={languageFor(path)} value={value} onMount={instance => { editorRef.current = instance; if (jump) { instance.setPosition({lineNumber: jump.line, column: jump.column}); instance.revealLineInCenter(jump.line); instance.focus(); } }} theme={theme === 'dark' ? 'vs-dark' : 'light'} onChange={value => onChange(value ?? '')} loading={<span>Loading editor…</span>} options={{ ariaLabel: 'Source code', readOnly: disabled, minimap: { enabled: false }, automaticLayout: true, fontSize: 13, scrollBeyondLastLine: false, tabSize: 2, wordWrap: 'off' }} /></div>;
}
