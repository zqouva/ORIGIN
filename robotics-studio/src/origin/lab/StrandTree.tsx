import { useState } from 'react';
import type { RobotData } from '@/types';
import type { CodeFile } from './codeProject';

type Branch = { dirs: Map<string, Branch>; files: string[] };
function makeTree(files: CodeFile[]): Branch {
  const root: Branch = { dirs: new Map(), files: [] };
  for (const file of [...files].sort((a,b) => a.path.localeCompare(b.path))) {
    const parts = file.path.split('/'), name = parts.pop()!; let node = root;
    for (const part of parts) { if (!node.dirs.has(part)) node.dirs.set(part, { dirs: new Map(), files: [] }); node = node.dirs.get(part)!; }
    node.files.push(name);
  }
  return root;
}
function Files({ tree, prefix, active, onSelect }: {tree:Branch; prefix:string; active:string; onSelect:(path:string)=>void}) {
  return <ul>{[...tree.dirs].map(([name, child]) => <li key={name}><details open><summary>▸ {name}</summary><Files tree={child} prefix={`${prefix}${name}/`} active={active} onSelect={onSelect}/></details></li>)}{tree.files.map(name => <li key={name}><button type="button" aria-current={active === prefix + name ? 'page' : undefined} onClick={() => onSelect(prefix + name)}>{name}</button></li>)}</ul>;
}
function Body({ robot, id, seen, depth }: {robot:RobotData;id:string;seen:Set<string>;depth:number}) {
  if (seen.has(id) || depth > 100) return null;
  const next = new Set(seen); next.add(id);
  const links = Object.values(robot.joints).filter(j => j.parentLinkId === id && robot.links[j.childLinkId]);
  return <li><details open={depth < 2}><summary>{robot.links[id]?.name || id}</summary><ul>{links.map(j => <li key={j.id}><span className="origin-strand-joint">↳ {j.name}</span><Body robot={robot} id={j.childLinkId} seen={next} depth={depth+1}/></li>)}</ul></details></li>;
}
export function StrandTree({ robot, files, active, onSelect }: { robot: RobotData; files: CodeFile[]; active:string; onSelect:(path:string)=>void }) {
  const [view, setView] = useState<'code'|'body'>('code');
  return <aside className="origin-strand-tree" aria-label="Strands explorer"><header><b>STRANDS</b><div><button type="button" aria-pressed={view==='code'} onClick={()=>setView('code')}>Code</button><button type="button" aria-pressed={view==='body'} onClick={()=>setView('body')}>Body</button></div></header>
    {view === 'code' ? <Files tree={makeTree(files)} prefix="" active={active} onSelect={onSelect}/> : <ul>{robot.links[robot.rootLinkId] && <Body robot={robot} id={robot.rootLinkId} seen={new Set()} depth={0}/>}</ul>}
  </aside>;
}
