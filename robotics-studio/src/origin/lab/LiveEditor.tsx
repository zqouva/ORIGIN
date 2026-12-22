import Editor from '@monaco-editor/react';
import { useEffect, useMemo, useRef } from 'react';
import type { editor } from 'monaco-editor';
import '@/features/code-editor/utils/monacoLoader';
import 'monaco-editor/esm/vs/basic-languages/cpp/cpp.contribution';
import 'monaco-editor/esm/vs/basic-languages/python/python.contribution';
import 'monaco-editor/esm/vs/basic-languages/rust/rust.contribution';
import 'monaco-editor/esm/vs/basic-languages/markdown/markdown.contribution';
import { useUIStore } from '@/store/uiStore';
import { useResolvedTheme } from '@/shared/hooks/useTheme';
import { registerVscodeCppSnippets } from './vscodeSnippets';
import { registerWatMonaco } from './watMonaco';

function languageFor(path: string): string {
  if (/\.(c|h|cpp|hpp|cc|cxx)$/.test(path)) return 'cpp';
  if (/\.pyi?$/.test(path)) return 'python';
  if (/\.wat$/.test(path)) return 'origin-wat';
  if (/\.rs$/.test(path)) return 'rust';
  if (/\.(md|markdown)$/.test(path)) return 'markdown';
  if (/\.(xml|urdf|xacro)$/.test(path)) return 'xml';
  return 'plaintext';
}
export default function LiveEditor({ path, value, disabled, onChange, jump, codeTheme = 'origin', breakpointLines = [], pausedLine, onToggleBreakpoint, onWatStatus }: { path: string; value: string; disabled: boolean; onChange: (text: string) => void; jump?: { line: number; column: number; id: number }; codeTheme?: 'origin' | 'tokyo-night'; breakpointLines?: number[]; pausedLine?: number; onToggleBreakpoint?: (line: number) => void; onWatStatus?: (status:string)=>void }) {
  const watStatusRef = useRef(onWatStatus); watStatusRef.current = onWatStatus;
  const theme = useResolvedTheme(useUIStore(s => s.theme));
  const toggleRef = useRef(onToggleBreakpoint); toggleRef.current = onToggleBreakpoint;
  const disabledRef = useRef(disabled); disabledRef.current = disabled;
  const decorationsRef = useRef<editor.IEditorDecorationsCollection | null>(null);
  const decorations = useMemo(() => [...breakpointLines.map(line => ({range:{startLineNumber:line,startColumn:1,endLineNumber:line,endColumn:1},options:{glyphMarginClassName:'origin-breakpoint-glyph',glyphMarginHoverMessage:{value:'Breakpoint'}}})), ...(pausedLine ? [{range:{startLineNumber:pausedLine,startColumn:1,endLineNumber:pausedLine,endColumn:1},options:{isWholeLine:true,className:'origin-debug-current-line'}}] : [])], [breakpointLines, pausedLine]);
  useEffect(() => { decorationsRef.current?.set(decorations); }, [decorations, path]);
  const editorRef = useRef<editor.IStandaloneCodeEditor | null>(null);
  useEffect(() => { if (jump && editorRef.current) { editorRef.current.setPosition({lineNumber: jump.line, column: jump.column}); editorRef.current.revealLineInCenter(jump.line); editorRef.current.focus(); } }, [jump, path]);
  return <div className="origin-monaco"><Editor beforeMount={monaco => { if (!monaco.languages.getLanguages().some((item: {id:string}) => item.id === 'origin-wat')) monaco.languages.register({id:'origin-wat'}); monaco.editor.defineTheme('origin-tokyo-night', { base:'vs-dark', inherit:true, rules:[{token:'comment',foreground:'565f89',fontStyle:'italic'},{token:'keyword',foreground:'bb9af7'},{token:'string',foreground:'9ece6a'},{token:'number',foreground:'ff9e64'},{token:'type',foreground:'2ac3de'},{token:'function',foreground:'7aa2f7'}], colors:{'editor.background':'#1a1b26','editor.foreground':'#c0caf5','editorLineNumber.foreground':'#565f89','editorLineNumber.activeForeground':'#a9b1d6','editorCursor.foreground':'#c0caf5','editor.selectionBackground':'#33467c','editor.lineHighlightBackground':'#24283b','editorIndentGuide.background1':'#292e42','editorGutter.background':'#1a1b26'} }); }} height="100%" path={`file:///origin/${path}`} language={languageFor(path)} value={value} onMount={(instance, monaco) => { editorRef.current = instance; const snippets = registerVscodeCppSnippets(monaco); const wat = registerWatMonaco(monaco, instance, status => watStatusRef.current?.(status)); instance.onDidDispose(() => {snippets.dispose(); wat.dispose();}); decorationsRef.current = instance.createDecorationsCollection(decorations); instance.onMouseDown(event => { if (!disabledRef.current && (event.target.type === monaco.editor.MouseTargetType.GUTTER_GLYPH_MARGIN || event.target.type === monaco.editor.MouseTargetType.GUTTER_LINE_NUMBERS) && event.target.position) toggleRef.current?.(event.target.position.lineNumber); }); if (jump) { instance.setPosition({lineNumber: jump.line, column: jump.column}); instance.revealLineInCenter(jump.line); instance.focus(); } }} theme={codeTheme === 'tokyo-night' ? 'origin-tokyo-night' : theme === 'dark' ? 'vs-dark' : 'light'} onChange={value => onChange(value ?? '')} loading={<span>Loading editor…</span>} options={{ ariaLabel: 'Source code', readOnly: disabled, glyphMargin: !!onToggleBreakpoint, minimap: { enabled: false }, automaticLayout: true, fontSize: 13, scrollBeyondLastLine: false, tabSize: 2, wordWrap: 'off' }} /></div>;
}
