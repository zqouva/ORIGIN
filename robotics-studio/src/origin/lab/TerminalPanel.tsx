import { useState, type FormEvent } from 'react';
import type { CodeFile } from './codeProject';
import { resolveTerminalPath, terminalDirectoryExists, terminalList } from './terminal';

export function TerminalPanel({ files, output, running, canBuild, onRun, onBuild, onStop }: { files: CodeFile[]; output: string; running: boolean; canBuild: boolean; onRun: () => void; onBuild: () => void; onStop: () => void }) {
  const [cwd, setCwd] = useState(''), [input, setInput] = useState(''), [lines, setLines] = useState<string[]>(['Project terminal · virtual filesystem only. Type help.']);
  const [history, setHistory] = useState<string[]>([]), [historyIndex, setHistoryIndex] = useState(0);
  const print = (items: string[]) => setLines(current => [...current, ...items].slice(-200).map(line => line.slice(0, 8000)));
  const execute = (event: FormEvent) => {
    event.preventDefault(); const text = input.trim(); setInput(''); if (!text) return;
    const nextHistory = [...history, text].slice(-100); setHistory(nextHistory); setHistoryIndex(nextHistory.length);
    const [command, ...args] = text.split(/\s+/); const log = [`/${cwd} $ ${text}`];
    try {
      if (command === 'clear') { setLines([]); return; }
      if (command === 'help') log.push('help · pwd · ls [dir] · cd [dir] · cat <file> · run · build · stop · clear', 'This is not an OS shell. Paths refer only to this code project.');
      else if (command === 'pwd') log.push(`/${cwd}`);
      else if (command === 'ls') { const target = resolveTerminalPath(cwd, args[0] ?? '.'); if (!terminalDirectoryExists(files, target)) throw new Error('Directory not found.'); log.push(terminalList(files, target).join('  ') || '(empty)'); }
      else if (command === 'cd') { const target = resolveTerminalPath(cwd, args[0] ?? '/'); if (!terminalDirectoryExists(files, target)) throw new Error('Directory not found.'); setCwd(target); }
      else if (command === 'cat') { if (!args[0]) throw new Error('Usage: cat <file>'); const target = resolveTerminalPath(cwd, args[0]); const file = files.find(item => item.path === target); if (!file) throw new Error('File not found.'); log.push(file.content.slice(0, 8000) + (file.content.length > 8000 ? '\n… truncated' : '')); }
      else if (command === 'run') { if (running) throw new Error('A process is already running.'); onRun(); log.push('Started project; output appears below.'); }
      else if (command === 'build') { if (running) throw new Error('A process is already running.'); if (!canBuild) throw new Error('Build is available for C, C++ and WAT.'); onBuild(); log.push('Building WebAssembly; output appears below.'); }
      else if (command === 'stop') { if (!running) throw new Error('No process is running.'); onStop(); log.push('Stopped.'); }
      else log.push(`Unknown command: ${command}. Type help.`);
    } catch (error) { log.push(error instanceof Error ? error.message : 'Command failed.'); }
    print(log);
  };
  return <details className="origin-terminal"><summary>Terminal · project sandbox</summary><div className="origin-terminal-history" aria-live="polite">{lines.map((line, index) => <pre key={index}>{line}</pre>)}</div><form onSubmit={execute}><label htmlFor="origin-terminal-input">/{cwd} $</label><input id="origin-terminal-input" aria-label="Terminal command" value={input} autoComplete="off" spellCheck={false} onChange={event => setInput(event.target.value)} onKeyDown={event => {
    if (event.key === 'ArrowUp') { event.preventDefault(); const index = Math.max(0, historyIndex - 1); setHistoryIndex(index); setInput(history[index] ?? ''); }
    if (event.key === 'ArrowDown') { event.preventDefault(); const index = Math.min(history.length, historyIndex + 1); setHistoryIndex(index); setInput(history[index] ?? ''); }
  }} /><button type="submit">Enter</button></form><div className="origin-terminal-output"><small>Program output</small><pre aria-live="polite">{output || 'No output yet.'}</pre></div></details>;
}
