import type { CodeFile } from './codeProject';
export type SourceDiagnostic = { path: string; line: number; column: number; message: string };
/** Extract only locations that refer to an actual project file. Output is untrusted text. */
export function findSourceDiagnostics(output: string, files: readonly CodeFile[]): SourceDiagnostic[] {
  const results: SourceDiagnostic[] = [], seen = new Set<string>(), paths = new Set(files.map(file => file.path));
  for (const raw of output.split('\n').slice(0, 4000)) {
    const lineText = raw.slice(0, 2000);
    const match = lineText.match(/(?:^|[\s"'(])((?:\/?[\w.-]+\/)*[\w.-]+):(\d+)(?::(\d+))?/) ?? lineText.match(/File ["']([^"']+)["'], line (\d+)/);
    if (!match) continue;
    // Strip known leading runtime directories by finding the longest existing suffix.
    let path = match[1].replace(/^\//, '');
    while (!paths.has(path) && path.includes('/')) path = path.slice(path.indexOf('/') + 1);
    if (!paths.has(path)) continue;
    const line = Number(match[2]), column = Number(match[3] ?? 1);
    if (!Number.isSafeInteger(line) || line < 1 || line > 1000000 || !Number.isSafeInteger(column) || column < 1 || column > 1000000) continue;
    const key = `${path}:${line}:${column}:${lineText}`;
    if (!seen.has(key)) { results.push({path,line,column,message:lineText.trim()}); seen.add(key); }
    if (results.length >= 100) break;
  }
  return results;
}
