import Editor from '@monaco-editor/react';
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
export default function LiveEditor({ path, value, disabled, onChange }: { path: string; value: string; disabled: boolean; onChange: (text: string) => void }) {
  const theme = useUIStore(s => s.theme);
  return <div className="origin-monaco"><Editor height="100%" path={`file:///origin/${path}`} language={languageFor(path)} value={value} theme={theme === 'dark' ? 'vs-dark' : 'light'} onChange={value => onChange(value ?? '')} loading={<span>Loading editor…</span>} options={{ ariaLabel: 'Source code', readOnly: disabled, minimap: { enabled: false }, automaticLayout: true, fontSize: 13, scrollBeyondLastLine: false, tabSize: 2, wordWrap: 'off' }} /></div>;
}
