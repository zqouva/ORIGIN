import type { CodeFile } from './codeProject';

/** A virtual project-only shell; never accesses the host filesystem or launches system commands. */
export function resolveTerminalPath(cwd: string, path: string): string {
  const parts = path.startsWith('/') ? [] : cwd.split('/').filter(Boolean);
  for (const part of path.split('/')) {
    if (!part || part === '.') continue;
    if (part === '..') { if (!parts.length) throw new Error('Already at the project root.'); parts.pop(); }
    else parts.push(part);
  }
  return parts.join('/');
}
export function terminalList(files: readonly CodeFile[], directory: string): string[] {
  const prefix = directory ? `${directory}/` : '';
  return [...new Set(files.filter(file => file.path.startsWith(prefix)).map(file => {
    const rest = file.path.slice(prefix.length), slash = rest.indexOf('/');
    return slash === -1 ? rest : `${rest.slice(0, slash)}/`;
  }))].sort((a, b) => a.localeCompare(b));
}
export function terminalDirectoryExists(files: readonly CodeFile[], directory: string): boolean {
  return directory === '' || files.some(file => file.path.startsWith(`${directory}/`));
}
