import { useState } from 'react';

export type DebugPause = { path: string; line: number; locals: Record<string, string>; stack: {path:string; line:number; function:string}[] };
export function DebugPanel({ path, breakpoints, onToggle, running, paused, available, onStart, onStep, onNext, onStepOut, onContinue, onStop }: { path:string; breakpoints:Record<string, number[]>; onToggle:(path:string,line:number)=>void; running:boolean; paused:DebugPause|null; available:boolean; onStart:()=>void; onStep:()=>void; onNext:()=>void; onStepOut:()=>void; onContinue:()=>void; onStop:()=>void }) {
  const [line, setLine] = useState('1');
  const value = Number(line), valid = Number.isSafeInteger(value) && value >= 1 && value <= 1000000;
  return <details className="origin-debug-panel"><summary>Debugger · Python</summary>
    <p>Python only. Click the editor gutter or enter a line to toggle breakpoints. Steps into project code and shows basic local values; no native debugger or expression evaluation. Pausing needs cross-origin isolation.</p>
    {!available && <p role="status">Shared memory is unavailable in this browser or page. Python debugging cannot start here.</p>}
    <div className="origin-debug-controls"><label>Line in {path} <input aria-label="Breakpoint line" type="number" min="1" max="1000000" value={line} onChange={event => setLine(event.target.value)} /></label><button type="button" disabled={!valid || running || !path.endsWith('.py')} onClick={() => onToggle(path, value)}>{(breakpoints[path] ?? []).includes(value) ? 'Remove breakpoint' : 'Add breakpoint'}</button></div>
    <ul>{Object.entries(breakpoints).flatMap(([file, nums]) => nums.map(number => <li key={`${file}:${number}`}><button type="button" disabled={running} onClick={() => onToggle(file, number)} aria-label={`Remove breakpoint ${file} line ${number}`}>×</button> {file}:{number}</li>))}</ul>
    <div className="origin-debug-controls"><button type="button" disabled={!available || running} onClick={onStart}>Start Python debug</button><button type="button" disabled={!paused} onClick={onStep}>Step into</button><button type="button" disabled={!paused} onClick={onNext}>Step over</button><button type="button" disabled={!paused} onClick={onStepOut}>Step out</button><button type="button" disabled={!paused} onClick={onContinue}>Continue</button><button type="button" disabled={!running} onClick={onStop}>Stop debug</button></div>
    {paused && <div role="status"><strong>Paused at {paused.path}:{paused.line}</strong><h4>Locals</h4><ul>{Object.entries(paused.locals).map(([name, val]) => <li key={name}><code>{name} = {val}</code></li>)}</ul><h4>Call stack</h4><ol>{paused.stack.map((frame,index) => <li key={`${frame.path}:${frame.line}:${index}`}>{frame.function} · {frame.path}:{frame.line}</li>)}</ol></div>}
  </details>;
}
