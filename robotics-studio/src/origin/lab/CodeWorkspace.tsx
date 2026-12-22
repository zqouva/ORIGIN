import { GlassScene, GlassSurface } from '@moerat/liquid-glass/react';
import { useWorkspaceStore } from '@/store/workspaceStore';
import { RobotReferencesPanel } from './RobotReferencesPanel';
import { REFERENCES_PATH, readReferences, snapshotRobot, validateJointTarget } from './robotReferences';
import { useCodeTargets, type CodeTarget } from './codeTargets';
import { useCodeRunner } from './codeRunner';
import { SerialMonitor } from './SerialMonitor';
import watLicense from '../../../third_party/wat-lsp/LICENSE?raw';
import treeSitterLicense from '../../../third_party/wat-lsp/LICENSE-tree-sitter?raw';
// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: multi-file browser programming workspace
// @purpose: edit, save, compile and run trusted language projects locally
// @timestamp: 2026-12-06
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type ChangeEvent } from 'react';
import type { RobotData } from '@/types';
import { StrandTree } from './StrandTree';
import { TerminalPanel } from './TerminalPanel';
import { DebugPanel, type DebugPause } from './DebugPanel';
import { SnippetPanel } from './SnippetPanel';
import { findSourceDiagnostics } from './diagnostics';
import { browserResumeRequest, resumeSignal, type ResumeCommand } from './debugProtocol';
const LiveEditor = lazy(() => import('./LiveEditor'));
import crcHeader, { sdkLicense } from './unitree/crcSource';
import { downloadFile } from './sourceFiles';
import { executeRustPlayground, listRustCrates, rustCExample } from './rustPlayground';
import { useAssetsStore } from '@/store/assetsStore';
import { EMBEDDED_CODE_PATH, readEmbeddedCode } from './embeddedCode';
import { FILE_BYTE_LIMIT, PROJECT_BYTE_LIMIT, PROJECT_FILE_LIMIT, isSupportedProjectTextFile, isTranslationUnit, renameProjectFile, replaceProjectText, searchProjectFiles, validateCodeProject, type CodeFile, type CodeLanguage, type CodeProject } from './codeProject';

const makeProject = (language: CodeLanguage, entry: string, files: CodeFile[], buildSources: string[] = []): CodeProject => ({ format: 'origincode', version: 1, language, entry, files, buildSources });
const defaults: Record<CodeLanguage, CodeProject> = {
  cpp: makeProject('cpp', 'src/main.cpp', [
    { path: 'src/main.cpp', content: '#include <iostream>\n#include "report.h"\nint main() { std::cout << "Unitree sample checksum: " << sample_checksum() << "\\n"; }\n' },
    { path: 'src/report.h', content: '#pragma once\nunsigned sample_checksum();\n' },
    { path: 'src/report.cpp', content: '#include "report.h"\n#include <vendor/unitree/crc.h>\nunsigned sample_checksum() { const unsigned char data[] = {1, 2, 3}; return crc16_core(data, 3); }\n' },
    { path: 'vendor/unitree/crc.h', content: crcHeader },
    { path: 'vendor/unitree/LICENSE', content: sdkLicense },
  ], ['src/main.cpp', 'src/report.cpp']),
  c: makeProject('c', 'main.c', [{ path: 'main.c', content: '#include <stdio.h>\n#include "maths.h"\nint main(void) { printf("value: %d\\n", twice(21)); }\n' }, { path: 'maths.h', content: 'int twice(int value);\n' }, { path: 'maths.c', content: '#include "maths.h"\nint twice(int value) { return value * 2; }\n' }], ['main.c', 'maths.c']),
  python: makeProject('python', 'main.py', [{ path: 'main.py', content: 'from motion_math import twice\nprint("value:", twice(21))\n' }, { path: 'motion_math.py', content: 'def twice(value):\n    return value * 2\n' }]),
  rust: makeProject('rust', 'src/main.rs', [{ path: 'src/main.rs', content: 'mod math;\nfn main() { println!("value: {}", math::twice(21)); }\n' }, { path: 'src/math.rs', content: 'pub fn twice(value: i32) -> i32 { value * 2 }\n' }]),
  wat: makeProject('wat', 'main.wat', [{ path: 'main.wat', content: '(module (func (export "main") (result i32) i32.const 42))\n' }]),
};
const pythonWatExample: CodeProject = { format: 'origincode', version: 1, language: 'python', entry: 'main.py', buildSources: [], pythonWat: 'math.wat', files: [
  { path: 'main.py', content: 'from origin_wasm import twice\nprint("Python called WAT:", twice(21))\n' },
  { path: 'math.wat', content: '(module (func (export "twice") (param i32) (result i32) local.get 0 i32.const 2 i32.mul))\n' },
] };
const mixedCppExample = makeProject('cpp', 'main.cpp', [
  { path: 'main.cpp', content: '#include <iostream>\nextern "C" int twice(int);\nint main() { std::cout << "C++ called C: " << twice(21) << "\\n"; }\n' },
  { path: 'math.c', content: 'int twice(int n) { return n * 2; }\n' },
], ['main.cpp', 'math.c']);
type Reply = { type: string; value?: number; loaded?: number; total?: number; message?: string; line?: string; output?: string; errors?: string[]; exitCode?: number | null; stdout?: string; stderr?: string; trap?: string | null; buffer?: ArrayBuffer; binary?: ArrayBuffer | null; path?: string; state?: string; debugLine?: number; jointId?: string; position?: number };
const outputLimit = 32000;

export default function CodeWorkspace({ robot, componentId, readOnly = false, onDirtyChange, embedded = false }: { robot: RobotData; componentId?: string; readOnly?: boolean; onDirtyChange?: (dirty: boolean) => void; embedded?: boolean }) {
  const binding = useRef({ componentId, readOnly }); binding.current = { componentId, readOnly };
  const [plainEditor, setPlainEditor] = useState(typeof Worker === 'undefined');
  const [codeTheme, setCodeTheme] = useState<'origin'|'tokyo-night'>(() => {
    try { return localStorage.getItem('origin-code-theme') === 'tokyo-night' ? 'tokyo-night' : 'origin'; } catch { return 'origin'; }
  });
  const changeCodeTheme = (value: 'origin'|'tokyo-night') => { setCodeTheme(value); try { localStorage.setItem('origin-code-theme', value); } catch { /* storage is optional */ } };
  const embeddedText = useAssetsStore((state) => state.allFileContents[EMBEDDED_CODE_PATH]);
  const selectedFileName = useAssetsStore((state) => state.selectedFile?.name ?? null);
  const currentWorkspace = useWorkspaceStore(state => state.workspace);
  useEffect(() => { useCodeTargets.getState().clear(); }, [componentId, selectedFileName, currentWorkspace]);
  const [initialEmbedded] = useState(() => readEmbeddedCode(embeddedText));
  const [attachedLanguage, setAttachedLanguage] = useState<CodeLanguage | null>(initialEmbedded?.language ?? null);
  const lastEmbeddedText = useRef(embeddedText);
  const [language, setLanguage] = useState<CodeLanguage>(initialEmbedded?.language ?? 'cpp');
  const [projects, setProjects] = useState(() => initialEmbedded ? { ...defaults, [initialEmbedded.language]: initialEmbedded } : defaults), [active, setActive] = useState(initialEmbedded?.entry ?? defaults.cpp.entry);
  const [newPath, setNewPath] = useState(''), [includeText, setIncludeText] = useState((initialEmbedded?.includeDirs ?? []).join('\n')), [input, setInput] = useState(''), [output, setOutput] = useState('');
  const [sidebar, setSidebar] = useState<'files' | 'search'>('files');
  const [search, setSearch] = useState(''), [matchCase, setMatchCase] = useState(false), [replacement, setReplacement] = useState('');
  const [jump, setJump] = useState<{path:string; line:number; column:number; id:number} | undefined>();
  const jumpCounter = useRef(0);
  const [dirtyLanguages, setDirtyLanguages] = useState<Set<CodeLanguage>>(() => new Set());
  // Keep detached drafts recoverable if a different robot project is loaded.
  const [draftBackups, setDraftBackups] = useState<CodeProject[]>([]);
  const draftSnapshot = useRef({ projects, dirtyLanguages });
  draftSnapshot.current = { projects, dirtyLanguages };
  useEffect(() => { onDirtyChange?.(dirtyLanguages.size > 0); }, [dirtyLanguages, onDirtyChange]);
  const plainRef = useRef<HTMLTextAreaElement>(null);
  const [rustBackend, setRustBackend] = useState<'local' | 'playground'>('local');
  const [rustChannel, setRustChannel] = useState<'stable' | 'beta' | 'nightly'>('stable');
  const [rustMode, setRustMode] = useState<'debug' | 'release'>('debug');
  const [rustEdition, setRustEdition] = useState<'2021' | '2024'>('2021');
  const [rustTests, setRustTests] = useState(false);
  const remote = useRef<AbortController | null>(null);
  const [running, setRunning] = useState(false), [binary, setBinary] = useState<ArrayBuffer | null>(null);
  const [breakpoints, setBreakpoints] = useState<Record<string, number[]>>({});
  const [paused, setPaused] = useState<DebugPause | null>(null);
  const debugControl = useRef<Int32Array | null>(null);
  const debugSequence = useRef(0);
  const debugAvailable = typeof SharedArrayBuffer !== 'undefined' && globalThis.crossOriginIsolated === true;
  const worker = useRef<Worker | null>(null), timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const pendingTargets = useRef(new Map<string, CodeTarget>()), targetFrame = useRef<number | null>(null);
  const discardPendingTargets = () => { if (targetFrame.current !== null) cancelAnimationFrame(targetFrame.current); targetFrame.current = null; pendingTargets.current.clear(); };
  const flushTargets = (owner: string) => { if (targetFrame.current !== null) cancelAnimationFrame(targetFrame.current); targetFrame.current = null; const targets = [...pendingTargets.current.values()]; pendingTargets.current.clear(); if (targets.length) useCodeTargets.getState().setTargets(owner, targets); };
  const [watStatus, setWatStatus] = useState('Off');
  const project = projects[language], file = project.files.find((item) => item.path === active) ?? project.files[0];
  const searchResults = useMemo(() => searchProjectFiles(project.files, search, matchCase), [project.files, search, matchCase]);
  const diagnostics = useMemo(() => findSourceDiagnostics(output, project.files), [output, project.files]);
  useEffect(() => { if (!jump || jump.path !== file.path || !plainRef.current || !plainEditor) return; const lines = plainRef.current.value.split('\n'); const start = lines.slice(0, jump.line - 1).reduce((length, line) => length + line.length + 1, 0) + jump.column - 1; plainRef.current.focus(); plainRef.current.setSelectionRange(start, start); }, [jump, plainEditor, file.path]);
  const [openFiles, setOpenFiles] = useState<string[]>([active]);
  useEffect(() => { setOpenFiles(current => { const valid = current.filter(path => project.files.some(item => item.path === path)); return valid.includes(file.path) ? valid : [...valid, file.path]; }); }, [file.path, project.files]);
  const dispose = () => { discardPendingTargets(); debugControl.current = null; setPaused(null); remote.current?.abort(); remote.current = null; worker.current?.terminate(); worker.current = null; if (timer.current) clearTimeout(timer.current); timer.current = null; };
  useEffect(() => () => { remote.current?.abort(); worker.current?.terminate(); if (timer.current) clearTimeout(timer.current); if (targetFrame.current !== null) cancelAnimationFrame(targetFrame.current); }, []);
  const stop = () => { dispose(); setRunning(false); };
  const runnerActions = useRef({ run: () => {}, stop: () => {} });
  runnerActions.current = { run: () => start(), stop };
  useEffect(() => {
    if (!componentId || readOnly) return;
    const runner = { componentId, language, run: () => runnerActions.current.run(), stop: () => runnerActions.current.stop() };
    useCodeRunner.getState().register(runner);
    return () => { if (useCodeRunner.getState().runner === runner) useCodeRunner.getState().register(null); };
  }, [componentId, language, readOnly]);
  useEffect(() => { useCodeRunner.getState().setRunning(running); return () => { useCodeRunner.getState().setRunning(false); }; }, [running]);
  const writeEmbedded = (value: CodeProject) => { const text = JSON.stringify(value); lastEmbeddedText.current = text; useAssetsStore.getState().addFileContent(EMBEDDED_CODE_PATH, text); };
  useEffect(() => {
    if (embeddedText === lastEmbeddedText.current) return;
    lastEmbeddedText.current = embeddedText;
    const incoming = readEmbeddedCode(embeddedText);
    const { projects: previous, dirtyLanguages: dirty } = draftSnapshot.current;
    if (dirty.size) setDraftBackups(backups => [...backups, ...[...dirty].map(key => previous[key])]);
    setAttachedLanguage(incoming?.language ?? null);
    setDirtyLanguages(new Set());
    if (!incoming) { setProjects(defaults); setLanguage('cpp'); setActive(defaults.cpp.entry); setIncludeText(''); setBinary(null); setOutput(''); return; }
    setProjects({ ...defaults, [incoming.language]: incoming }); setLanguage(incoming.language); setActive(incoming.entry); setIncludeText((incoming.includeDirs ?? []).join('\n')); setBinary(null); setOutput('Loaded code from robot project.');
  }, [embeddedText]);
  const update = (next: CodeProject) => { try { const valid = validateCodeProject(next); setProjects((current) => ({ ...current, [language]: valid })); if (language === attachedLanguage) writeEmbedded(valid); else setDirtyLanguages(current => new Set(current).add(language)); setBinary(null); return true; } catch (error) { setOutput(error instanceof Error ? error.message : 'Invalid project.'); return false; } };
  const attach = () => { if (embeddedText && attachedLanguage !== language && !window.confirm('Replace the code attached to this robot project?')) return; const checked = validateCodeProject(project); writeEmbedded(checked); setAttachedLanguage(language); setDirtyLanguages(current => { const next = new Set(current); next.delete(language); return next; }); setOutput('Code attached. Save the robot project to keep your changes.'); };
  const changeLanguage = (next: CodeLanguage) => { setOpenFiles([projects[next].entry]); setLanguage(next); setActive(projects[next].entry); setIncludeText((projects[next].includeDirs ?? []).join('\n')); setOutput(''); setBinary(null); };
  const append = (text: string) => setOutput((current) => (current + '\n' + text).slice(-outputLimit));
  const start = (buildOnly = false, debug = false) => {
    if (debug && (language !== 'python' || !debugAvailable)) { setOutput('Python debugging requires cross-origin isolated shared memory.'); return; }
    let snapshot: CodeProject;
    try { snapshot = validateCodeProject(project); } catch (error) { setOutput(String(error)); return; }
    dispose(); setRunning(true); setBinary(null);
    const targetComponent = componentId;
    const targetFile = useAssetsStore.getState().selectedFile?.name ?? null;
    const workspaceAtStart = useWorkspaceStore.getState().workspace;
    const selectedRobot = targetComponent ? workspaceAtStart.components[targetComponent]?.robot : undefined;
    const robotSnapshot = targetComponent && selectedRobot && !readOnly ? snapshotRobot(selectedRobot, readReferences(useAssetsStore.getState().allFileContents[REFERENCES_PATH]), targetComponent) : undefined;
    if (language === 'python' || language === 'cpp' || language === 'c') useCodeTargets.getState().clear();
    const control = debug ? new Int32Array(new SharedArrayBuffer(Int32Array.BYTES_PER_ELEMENT)) : null; debugControl.current = control;
    if (language === 'rust' && rustBackend === 'playground') {
      const controller = new AbortController(); remote.current = controller; setOutput('Sending project to Rust Playground…');
      timer.current = setTimeout(() => { if (remote.current === controller) { setOutput('Stopped: remote request timed out.'); stop(); } }, 90000);
      void executeRustPlayground(snapshot, { channel: rustChannel, mode: rustMode, edition: rustEdition, tests: rustTests }, input, controller.signal).then((result) => {
        if (remote.current !== controller) return;
        setOutput([result.stdout, result.stderr, result.exitDetail, result.success ? 'Finished.' : 'Execution failed.'].filter(Boolean).join('\n').slice(0, outputLimit)); stop();
      }).catch((error: unknown) => {
        if (remote.current !== controller) return;
        setOutput(error instanceof Error ? error.message : 'Rust Playground request failed.'); stop();
      });
      return;
    }
    setOutput('Loading local runtime…');
    const base = new URL(import.meta.env.BASE_URL, window.location.href); let instance: Worker;
    try {
      instance = language === 'rust' ? new Worker(new URL('./rustWorker.ts', import.meta.url), { type: 'module' }) : language === 'python' ? new Worker(new URL('./pythonWorker.ts', import.meta.url), { type: 'module' }) : language === 'wat' ? new Worker(new URL('./watWorker.ts', import.meta.url), { type: 'module' }) : new Worker(new URL('./clangWorker.ts', import.meta.url), { type: 'module' });
    } catch (error) { setOutput(error instanceof Error ? error.message : 'Could not start worker.'); setRunning(false); return; }
    worker.current = instance;
    const failAfter = (ms: number) => { if (timer.current) clearTimeout(timer.current); timer.current = setTimeout(() => { setOutput('Stopped: time limit reached.'); if (language === 'python' || language === 'cpp' || language === 'c') useCodeTargets.getState().clear(); stop(); }, ms); };
    failAfter(language === 'wat' ? 20000 : 180000);
    let robotCommands = 0;
    const bindingValid = () => binding.current.componentId === targetComponent && !binding.current.readOnly && (useAssetsStore.getState().selectedFile?.name ?? null) === targetFile && useWorkspaceStore.getState().workspace === workspaceAtStart;
    instance.onmessage = (event: MessageEvent<Reply>) => {
      if (worker.current !== instance) return;
      const data = event.data;
      if (data.type === 'progress') setOutput(`Loading local runtime: ${data.total ? `${data.loaded ?? 0}/${data.total} files` : `${Math.round((data.value ?? 0) * 100)}%`}`);
      else if (data.type === 'ready') { setOutput('Running Rust…'); failAfter(30000); instance.postMessage({ type: 'run', project: snapshot, input }); }
      else if (data.type === 'started') { setOutput(language === 'python' ? '' : 'Compiling and running…'); failAfter(debug ? 30000 : language === 'python' || language === 'cpp' || language === 'c' ? 120000 : 45000); }
      else if (data.type === 'debug-paused' && data.path && typeof data.debugLine === 'number' && data.state) {
        try { const info = JSON.parse(data.state) as Pick<DebugPause, 'locals'|'stack'>; if (timer.current) clearTimeout(timer.current); timer.current = null; setPaused({path:data.path, line:data.debugLine, ...info}); setActive(data.path); setJump({path:data.path,line:data.debugLine,column:1,id:++jumpCounter.current}); } catch { setOutput('Invalid debug state.'); stop(); }
      }
      else if (data.type === 'robot-position') {
        try {
          if (++robotCommands > 10000) throw new Error('Robot command limit reached (10000 per run).');
          const component = targetComponent && useWorkspaceStore.getState().workspace.components[targetComponent];
          if (!component || !bindingValid()) throw new Error('Robot changed during execution; controller stopped.');
          const target = validateJointTarget(component.robot, data.jointId, data.position);
          pendingTargets.current.set(target.id, target);
          if (targetFrame.current === null) targetFrame.current = requestAnimationFrame(() => { if (!bindingValid()) { useCodeTargets.getState().clear(); setOutput('Robot changed during execution; controller stopped.'); stop(); return; } flushTargets(targetComponent!); });
        } catch (error) { useCodeTargets.getState().clear(); setOutput(error instanceof Error ? error.message : 'Robot command failed.'); stop(); }
      }
      else if (data.type === 'output') append(data.line ?? '');
      else if (data.type === 'done') { if (targetComponent && pendingTargets.current.size && !bindingValid()) { useCodeTargets.getState().clear(); setOutput('Robot changed during execution; controller stopped.'); stop(); return; } if (targetComponent) flushTargets(targetComponent); append('Finished.'); stop(); }
      else if (data.type === 'result') {
        if (targetComponent && pendingTargets.current.size && !bindingValid()) { useCodeTargets.getState().clear(); setOutput('Robot changed during execution; controller stopped.'); stop(); return; }
        if (targetComponent && data.exitCode === 0) flushTargets(targetComponent); else if (language === 'cpp' || language === 'c') useCodeTargets.getState().clear();
        const diagnostics = data.errors?.join('\n') ?? '';
        const text = [data.output ?? data.stdout, data.output == null ? data.stderr : '', diagnostics, data.trap ? `Trap: ${data.trap}` : '', data.exitCode == null ? '' : `Exit code: ${data.exitCode}`].filter(Boolean).join('\n');
        setOutput((text || 'Finished.').slice(0, outputLimit));
        if (data.binary) { setBinary(data.binary); if (buildOnly) downloadFile(data.binary, 'program.wasm', 'application/wasm'); }
        stop();
      } else if (data.type === 'binary' && data.buffer) { downloadFile(data.buffer, 'program.wasm', 'application/wasm'); setOutput('Assembled program.wasm.'); stop(); }
      else if (data.type === 'error') { if (language === 'python' || language === 'cpp' || language === 'c') useCodeTargets.getState().clear(); setOutput((data.message ?? 'Runtime failed.').slice(0, outputLimit)); stop(); }
    };
    instance.onerror = (event) => { if (worker.current === instance) { if (language === 'python' || language === 'cpp' || language === 'c') useCodeTargets.getState().clear(); setOutput(`Runtime failed: ${event.message || 'worker could not start.'}`); stop(); } };
    if (language === 'rust') instance.postMessage({ type: 'init', base: new URL('origin-rust/', base).href });
    else if (language === 'wat') instance.postMessage({ code: snapshot.files.find((item) => item.path === snapshot.entry)!.content, path: snapshot.entry, run: !buildOnly });
    else if (language === 'python') instance.postMessage({ project: snapshot, input, base: new URL('origin-python/', base).href, ...(robotSnapshot ? {robot: robotSnapshot} : {}), ...(control ? {debug: {control: control.buffer, breakpoints}} : {}) });
    else instance.postMessage({ project: snapshot, input, base: new URL('origin-clang/', base).href, compileOnly: buildOnly, ...(robotSnapshot ? {robot: robotSnapshot, coreUrl: new URL('origin-core/robotics-l0.wasm', base).href} : {}) });
  };
  const resumeDebug = (command: ResumeCommand) => {
    const control = debugControl.current; if (!control || !paused) return;
    setPaused(null); Atomics.store(control, 0, resumeSignal(browserResumeRequest(++debugSequence.current, command))); Atomics.notify(control, 0);
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => { setOutput('Stopped: debug execution time limit reached.'); stop(); }, 30000);
  };
  const toggleBreakpoint = (path: string, line: number) => setBreakpoints(current => {
    const existing = current[path] ?? [], next = existing.includes(line) ? existing.filter(item => item !== line) : [...existing, line].sort((a,b) => a-b);
    const updated = { ...current }; if (next.length) updated[path] = next; else delete updated[path]; return updated;
  });
  const showCrates = () => {
    dispose(); const controller = new AbortController(); remote.current = controller; setRunning(true); setOutput('Loading the Playground crate list…');
    timer.current = setTimeout(() => { if (remote.current === controller) { setOutput('Crate list request timed out.'); stop(); } }, 30000);
    void listRustCrates(controller.signal).then((crates) => { if (remote.current === controller) { setOutput(`Available Playground crates (${crates.length}; list may be truncated):\n${crates.join('\n')}`.slice(0, outputLimit)); stop(); } }).catch((error: unknown) => { if (remote.current === controller) { setOutput(error instanceof Error ? error.message : 'Could not load crates.'); stop(); } });
  };
  const addFile = () => { const path = newPath.trim(); const files = [...project.files, { path, content: '' }]; if (update({ ...project, files, buildSources: isTranslationUnit(path) ? [...project.buildSources, path] : project.buildSources })) { setActive(path); setNewPath(''); } };
  const replaceAll = () => {
    try {
      const result = replaceProjectText(project, search, replacement, matchCase);
      if (!result.count) { setOutput('No matches to replace.'); return; }
      if (!window.confirm(`Replace ${result.count} matches across this project? This cannot be undone.`)) return;
      if (update(result.project)) setOutput(`Replaced ${result.count} matches across the project.`);
    } catch (error) { setOutput(error instanceof Error ? error.message : 'Could not replace text.'); }
  };
  const renameFile = () => {
    const next = window.prompt('New file path (source imports are not rewritten)', file.path)?.trim();
    if (!next || next === file.path) return;
    try {
      const renamed = renameProjectFile(project, file.path, next);
      if (update(renamed)) { setOpenFiles(current => current.map(path => path === file.path ? next : path)); setActive(next); setOutput('File renamed. Update any imports or includes that refer to its old name.'); }
    } catch (error) { setOutput(error instanceof Error ? error.message : 'Could not rename file.'); }
  };
  const removeFile = () => {
    if (project.files.length === 1 || file.path === project.entry || file.path === project.pythonWat) { setOutput('Keep at least one file; change the entry or Python WAT module before removing it.'); return; }
    if (!window.confirm(`Remove ${file.path}? This cannot be undone.`)) return;
    const files = project.files.filter((item) => item.path !== file.path);
    if (update({ ...project, files, buildSources: project.buildSources.filter((item) => item !== file.path) })) setActive(files[0].path);
  };
  const importSources = async (event: ChangeEvent<HTMLInputElement>) => {
    const source = event.target; const list = Array.from(source.files ?? []); const folder = source.hasAttribute('webkitdirectory'); source.value = '';
    try {
      if (list.length + project.files.length > PROJECT_FILE_LIMIT) throw new Error('Files exceed project count limit.');
      let skipped = 0, size = 0; const incoming: CodeFile[] = [];
      for (const item of list) {
        const path = item.webkitRelativePath || item.name;
        if (folder && !isSupportedProjectTextFile(path)) { skipped++; continue; }
        if (item.size > FILE_BYTE_LIMIT || size + item.size > PROJECT_BYTE_LIMIT) throw new Error('Files exceed project size limits.');
        const bytes = new Uint8Array(await item.arrayBuffer());
        try {
          if (bytes.includes(0)) throw new Error('Not a text file');
          incoming.push({ path, content: new TextDecoder('utf-8', { fatal: true }).decode(bytes) }); size += item.size;
        } catch { if (folder) skipped++; else throw new Error(`Binary or non-UTF-8 file: ${item.name}`); }
      }
      if (!incoming.length) throw new Error('No supported UTF-8 text files found.');
      const next = { ...project, files: [...project.files, ...incoming], buildSources: project.buildSources };
      if (update(next)) { setActive(incoming[0].path); setOutput(`Imported ${incoming.length} files${skipped ? `; skipped ${skipped} binary or unsupported files` : ''}.`); }
    } catch (error) { setOutput(error instanceof Error ? error.message : 'Could not read source files.'); }
  };
  const openProject = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0]; event.target.value = ''; if (!file) return;
    try {
      if (file.size > 50 * 1024 * 1024) throw new Error('Project archive exceeds 50 MiB.');
      const incoming = validateCodeProject(JSON.parse(await file.text()));
      if ((dirtyLanguages.has(incoming.language) || attachedLanguage === incoming.language) && !window.confirm(`Replace the ${incoming.language} project with this file? This cannot be undone.`)) return;
      setProjects((current) => ({ ...current, [incoming.language]: incoming })); setLanguage(incoming.language); setActive(incoming.entry); setIncludeText((incoming.includeDirs ?? []).join('\n')); if (incoming.language === attachedLanguage) writeEmbedded(incoming); else setDirtyLanguages(current => new Set(current).add(incoming.language)); setBinary(null); setOutput('Project opened.');
    } catch (error) { setOutput(error instanceof Error ? error.message : 'Could not open project.'); }
  };
  return <section className={`origin-code-workspace${embedded ? ' origin-code-workspace--embedded' : ''}`} data-code-theme={codeTheme} onKeyDownCapture={event => {
    if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === 'f') {
      event.preventDefault(); event.stopPropagation(); setSidebar('search');
      requestAnimationFrame(() => document.querySelector<HTMLInputElement>('[aria-label="Search project files"]')?.focus());
    } else if ((event.ctrlKey || event.metaKey) && !event.shiftKey && event.key.toLowerCase() === 's') {
      event.preventDefault(); event.stopPropagation(); if (!running) attach();
    }
  }}>
    <div className="origin-code-heading"><div><span className="origin-code-eyebrow">WORKSPACE / {robot.name || 'ROBOT'}</span><h4>Code</h4><p>{language === attachedLanguage ? 'Attached to the robot project · save the robot project to keep edits' : 'Multi-file projects · not attached to this robot project'}</p></div><div className="origin-code-heading-actions"><label>Appearance <select aria-label="Code workspace theme" value={codeTheme} onChange={event => changeCodeTheme(event.target.value as 'origin'|'tokyo-night')}><option value="origin">Origin</option><option value="tokyo-night">Tokyo Night</option></select></label><span className="origin-code-status">{running ? "Running" : "Ready"}</span></div></div>
    <GlassScene className="origin-glass-code-scene" appearance="auto"><GlassSurface className="origin-code-toolbar origin-liquid-toolbar" radius={12} floating><label>Language <select aria-label="Programming language" value={language} disabled={running} onChange={(event) => changeLanguage(event.target.value as CodeLanguage)}><option value="cpp">C++20</option><option value="c">C17</option><option value="python">Python</option><option value="rust">Rust</option><option value="wat">WebAssembly text</option></select></label>{language === 'wat' && <span role="status">WAT language service · {plainEditor ? 'Rich editor required' : watStatus}</span>}<div className="origin-code-toolbar-actions"><button type="button" className="origin-code-run" disabled={running} onClick={() => start()}>{language === 'rust' && rustBackend === 'playground' ? 'Send & run on Rust Playground' : 'Run project'}</button><button type="button" disabled={!running} onClick={() => { stop(); useCodeTargets.getState().clear(); setOutput('Stopped.'); }}>Stop</button><button type="button" disabled={running} onClick={attach}>{language === attachedLanguage ? 'Update attached code' : 'Attach code to robot project'}</button></div></GlassSurface></GlassScene>
    <div className="origin-code-layout">
      <aside className="origin-ide-sidebar"><nav aria-label="Code workspace views"><button type="button" aria-pressed={sidebar === 'files'} onClick={() => setSidebar('files')}>Files</button><button type="button" aria-pressed={sidebar === 'search'} onClick={() => setSidebar('search')}>Search</button></nav>
        {sidebar === 'files' ? <StrandTree robot={robot} files={project.files} active={file.path} onSelect={setActive} /> : <div className="origin-code-search"><label>Search files<input aria-label="Search project files" value={search} maxLength={200} onChange={event => setSearch(event.target.value)} /></label><label><input type="checkbox" checked={matchCase} onChange={event => setMatchCase(event.target.checked)} /> Match case</label><label>Replace with<input aria-label="Replace project text" value={replacement} maxLength={10000} disabled={running} onChange={event => setReplacement(event.target.value)} /></label><button type="button" disabled={!search || running} onClick={replaceAll}>Replace all</button><small>{search ? `${searchResults.results.length}${searchResults.truncated ? '+' : ''} results` : 'Search this project'}</small><ul>{searchResults.results.map(result => <li key={`${result.path}:${result.line}:${result.column}`}><button type="button" onClick={() => { setActive(result.path); setJump({ path: result.path, line: result.line, column: result.column, id: ++jumpCounter.current }); }}><b>{result.path}:{result.line}</b><span>{result.preview}</span></button></li>)}</ul></div>}</aside>
      <div className="origin-code-editor"><div className="origin-code-tabs" role="tablist" aria-label="Open source files">{openFiles.filter(path => project.files.some(item => item.path === path)).map(path => <div key={path} className={file.path === path ? 'active' : ''}><button type="button" role="tab" aria-selected={file.path === path} onClick={() => setActive(path)} title={path}>{path.split('/').at(-1)}</button><button type="button" aria-label={`Close ${path}`} onClick={() => { const remaining = openFiles.filter(item => item !== path && project.files.some(candidate => candidate.path === item)); if (file.path === path && remaining.length) setActive(remaining[remaining.length - 1]); if (file.path !== path || remaining.length) setOpenFiles(remaining); }}>×</button></div>)}</div><header>{embedded ? <label className="origin-inline-file">File <select aria-label="Project file" value={file.path} disabled={running} onChange={event => setActive(event.target.value)}>{project.files.map(item => <option key={item.path}>{item.path}</option>)}</select></label> : <strong>{file.path}</strong>}<button type="button" onClick={() => setPlainEditor(!plainEditor)}>{plainEditor ? 'Rich editor' : 'Plain editor'}</button></header>
        {plainEditor ? <textarea ref={plainRef} aria-label="Source code" disabled={running} value={file.content} onChange={event => update({ ...project, files: project.files.map(item => item.path === file.path ? {...item, content: event.target.value} : item) })} /> : <Suspense fallback={<div>Loading editor…</div>}><LiveEditor onWatStatus={setWatStatus} codeTheme={codeTheme} breakpointLines={language === 'python' ? breakpoints[file.path] : undefined} pausedLine={paused?.path === file.path ? paused.line : undefined} onToggleBreakpoint={language === 'python' ? line => toggleBreakpoint(file.path, line) : undefined} path={`${language}/${file.path}`} jump={jump?.path === file.path ? jump : undefined} value={file.content} disabled={running} onChange={content => update({ ...project, files: project.files.map(item => item.path === file.path ? {...item, content} : item) })} /></Suspense>}
      </div>
    </div>
    <TerminalPanel files={project.files} output={output} running={running} canBuild={language === 'cpp' || language === 'c' || language === 'wat'} onRun={() => start()} onBuild={() => start(true)} onStop={() => { stop(); setOutput('Stopped.'); }} />
    <details className="origin-diagnostics" open={diagnostics.length > 0 || undefined}><summary>Diagnostics <span>{diagnostics.length}</span></summary><p>{language === 'python' ? 'Python breakpoints and stepping are available below.' : 'Compiler and runtime output can link to project files. Breakpoints and stepping are not yet supported by this language runtime.'}</p>{diagnostics.length > 0 ? <ul>{diagnostics.map((item,index) => <li key={`${item.path}:${item.line}:${index}`}><button type="button" onClick={() => { setActive(item.path); setJump({path:item.path,line:item.line,column:item.column,id:++jumpCounter.current}); }}><strong>{item.path}:{item.line}:{item.column}</strong><span>{item.message}</span></button></li>)}</ul> : <small>Run the project to see source-linked diagnostics when available.</small>}</details>
    {language === 'wat' && <details className="origin-runtime-details"><summary>WAT language service licenses</summary><pre style={{whiteSpace:'pre-wrap'}}>{watLicense}{'\n\n'}{treeSitterLicense}</pre></details>}
    {language === 'python' && <DebugPanel path={file.path} breakpoints={breakpoints} onToggle={toggleBreakpoint} running={running} paused={paused} available={debugAvailable} onStart={() => start(false, true)} onStep={() => resumeDebug('stepIn')} onNext={() => resumeDebug('next')} onStepOut={() => resumeDebug('stepOut')} onContinue={() => resumeDebug('continue')} onStop={() => { stop(); setOutput('Debugging stopped.'); }} />}
    <SnippetPanel language={language} running={running} onAppend={text => update({ ...project, files: project.files.map(item => item.path === file.path ? {...item, content: item.content + text} : item) })} />
    <p className="origin-code-notice">Run trusted code only. No hardware connection.</p>

    {language === 'rust' && rustBackend === 'playground' && <p className="origin-code-notice">Your project is sent to Rust Playground. Don’t send private code.</p>}
    <details className="origin-runtime-details"><summary>Runtime details</summary>
    <p>{language === 'rust' ? (rustBackend === 'local' ? 'Local Miri interprets Rust 2021 modules; no Cargo, external crates, threads or native firmware. Miri safety checks are disabled; first load about 57 MB.' : 'Remote mode sends every project file to play.rust-lang.org to compile and run on its servers. Only its preinstalled crates are available; its network, resource and manifest restrictions apply. Do not send private code. Standard input is not supported by this HTTP mode.') : language === 'python' ? 'Python uses Pyodide; installed browser runtime modules only. First load about 12 MB. Code can access browser APIs and network.' : language === 'wat' ? 'WAT is WebAssembly text, not ARM or x86 assembly. Run calls the main export of the selected entry module without imports.' : 'Clang builds WebAssembly/WASI, not native Linux or firmware. First load about 28 MB. Only selected C/C++ source files are linked. Imported SDK headers can require native-only dependencies.'}</p>
    </details>
    {language === 'rust' && <><label>Rust execution <select aria-label="Rust execution" value={rustBackend} disabled={running} onChange={(event) => setRustBackend(event.target.value as 'local' | 'playground')}><option value="local">Local browser (Miri)</option><option value="playground">Remote Rust Playground (native + curated crates)</option></select></label>{rustBackend === 'playground' && <><label>Channel <select aria-label="Rust channel" value={rustChannel} disabled={running} onChange={(event) => setRustChannel(event.target.value as typeof rustChannel)}><option value="stable">Stable</option><option value="beta">Beta</option><option value="nightly">Nightly</option></select></label><label>Mode <select aria-label="Rust build mode" value={rustMode} disabled={running} onChange={(event) => setRustMode(event.target.value as typeof rustMode)}><option value="debug">Debug</option><option value="release">Release</option></select></label><label>Edition <select aria-label="Rust edition" value={rustEdition} disabled={running} onChange={(event) => setRustEdition(event.target.value as typeof rustEdition)}><option value="2021">2021</option><option value="2024">2024</option></select></label><label><input type="checkbox" checked={rustTests} disabled={running} onChange={(event) => setRustTests(event.target.checked)} /> Run tests</label><button type="button" disabled={running} onClick={showCrates}>List available crates</button><button type="button" disabled={running} onClick={() => { if (window.confirm('Replace the current Rust project with the example?') && update(rustCExample)) { setActive(rustCExample.entry); setOutput('Loaded Rust + C + serde_json example; run remotely to compile.'); } }}>Load Rust + C example (replaces project)</button></>}</>}
    {language === 'python' && <details className="origin-runtime-details"><summary>Python + WAT</summary><label>Optional WAT module for Python <select aria-label="Python WAT module" value={project.pythonWat ?? ''} disabled={running} onChange={(event) => update({ ...project, pythonWat: event.target.value || undefined })}><option value="">None</option>{project.files.filter((item) => item.path.endsWith('.wat')).map((item) => <option key={item.path}>{item.path}</option>)}</select></label><button type="button" disabled={running} onClick={() => { if (window.confirm('Replace the current Python project with the example?') && update(pythonWatExample)) { setActive(pythonWatExample.entry); setOutput('Loaded Python + WAT example.'); } }}>Load Python + WAT example (replaces project)</button></details>}
    <div className="origin-lab-actions">{(language === 'wat' || language === 'cpp' || language === 'c') && <button type="button" disabled={running} onClick={() => start(true)}>Build &amp; download .wasm</button>}{binary && <button type="button" onClick={() => downloadFile(binary, 'program.wasm', 'application/wasm')}>Download last build</button>}<button type="button" onClick={() => downloadFile(JSON.stringify(project, null, 2), 'project.origincode', 'application/json')}>Save code project</button><label>Open code project <input type="file" aria-label="Open code project" accept=".origincode,application/json" disabled={running} onChange={(event) => void openProject(event)} /></label></div>
    {!embedded && <label className="origin-code-file-select">Project file <select aria-label="Project file" value={file.path} disabled={running} onChange={(event) => setActive(event.target.value)}>{project.files.map((item) => <option key={item.path}>{item.path}</option>)}</select></label>}

    {draftBackups.length > 0 && <details className="origin-runtime-details"><summary>Unsaved drafts from previous projects ({draftBackups.length})</summary><p>Download these drafts before closing the editor.</p>{draftBackups.map((draft, index) => <button type="button" key={index} onClick={() => downloadFile(JSON.stringify(draft, null, 2), `draft-${index + 1}-${draft.language}.origincode`, 'application/json')}>Download {draft.language} draft {index + 1}</button>)}</details>}
    {componentId && <details className="origin-runtime-details"><summary>Robot code API</summary><button type="button" onClick={() => useCodeTargets.getState().clear()}>Reset code pose</button><p>Python and C++ can inspect model parts and command single-axis virtual joints. The C++ ABI also exposes the real ORIGIN L0 motion primitive. Workspace motion is a temporary visual pose; it does not change the saved model. Positions are radians or meters; reads are snapshots, not sensors. Runs stop after two minutes or 10,000 robot commands.</p><pre>{`import origin_robot as robot\nprint(robot.list_joints())\nprint(robot.link("base_link"))\nrobot.set_position("joint_name", 0.2)`}</pre><p>In Rapier simulation, open Code once, start the simulation, then choose Run code. MuJoCo and hardware are not connected to this API. C++ programs use origin_robot.hpp and require cross-origin isolation for timed motion.</p></details>}
    {componentId && <RobotReferencesPanel robot={robot} componentId={componentId} readOnly={readOnly} />}
    <SerialMonitor />
    <details className="origin-runtime-details origin-build-details"><summary>Build settings</summary>
    <label>Entry file <select aria-label="Entry file" value={project.entry} disabled={running} onChange={(event) => { const entry = event.target.value; update({ ...project, entry, buildSources: isTranslationUnit(entry) && !project.buildSources.includes(entry) ? [...project.buildSources, entry] : project.buildSources }); }}>{project.files.map((item) => <option key={item.path}>{item.path}</option>)}</select></label>
    {(language === 'c' || language === 'cpp') && isTranslationUnit(file.path) && <label><input type="checkbox" checked={project.buildSources.includes(file.path)} disabled={running} onChange={(event) => update({ ...project, buildSources: event.target.checked ? [...project.buildSources, file.path] : project.buildSources.filter((item) => item !== file.path) })} /> Compile this source file</label>}
    {(language === 'c' || language === 'cpp') && <><label>Include directories, one relative path per line<textarea aria-label="Include directories" rows={2} value={includeText} disabled={running} onChange={(event) => setIncludeText(event.target.value)} style={{ width: '100%', fontFamily: 'monospace' }} /></label><button type="button" disabled={running} onClick={() => { if (update({ ...project, includeDirs: includeText.split(/\r?\n/).map((value) => value.trim()).filter(Boolean) })) setOutput('Include directories applied.'); }}>Apply include directories</button></>}
    </details>
    {language === 'cpp' && <details className="origin-runtime-details"><summary>Examples and SDK notes</summary>
    {language === 'cpp' && <button type="button" disabled={running} onClick={() => { if (window.confirm('Replace the current C++ project with the example?') && update(mixedCppExample)) { setActive(mixedCppExample.entry); setIncludeText(''); setOutput('Loaded C++ + C example.'); } }}>Load C++ + C example (replaces project)</button>}
    {language === 'cpp' && <p>The starter includes Unitree SDK2’s unmodified CRC header as a local offline data example. The SDK’s native DDS libraries, networking and robot controls do not run here.</p>}
    </details>}
    <div className="origin-lab-actions"><label>New path <input aria-label="New file path" value={newPath} disabled={running} onChange={(event) => setNewPath(event.target.value)} placeholder="src/helper.cpp" /></label><button type="button" disabled={running} onClick={addFile}>Add file</button><button type="button" disabled={running} onClick={renameFile}>Rename file</button><button type="button" disabled={running} onClick={removeFile}>Remove file</button><label>Import files <input aria-label="Import source files" type="file" multiple disabled={running} onChange={(event) => void importSources(event)} /></label><label>Import folder <input aria-label="Import source folder" type="file" multiple {...{ webkitdirectory: "" }} disabled={running} onChange={(event) => void importSources(event)} /></label></div>
    {language !== 'wat' && <label>Standard input<textarea aria-label="Standard input" rows={2} disabled={running} value={input} maxLength={8000} onChange={(event) => setInput(event.target.value)} style={{ width: '100%', fontFamily: 'monospace' }} /></label>}
    <p className="origin-code-footnote">Ctrl/Cmd+Shift+F searches files · Ctrl/Cmd+S attaches code (export the robot project to save it) · {language === attachedLanguage ? 'Save the robot project to keep code edits.' : 'Save or attach your code before closing.'} · 1,200 files / 8 MiB maximum</p>
    <pre aria-live="polite" style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{output}</pre>
  </section>;
}
