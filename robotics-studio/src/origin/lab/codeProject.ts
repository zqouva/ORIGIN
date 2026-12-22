// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: validated multi-file browser programming projects
// @purpose: keep user-owned source, entry points and build selections together
// @timestamp: 2026-12-06
export type CodeLanguage = 'cpp' | 'c' | 'python' | 'rust' | 'wat';
export type CodeFile = { path: string; content: string };
export type CodeProject = { format: 'origincode'; version: 1; language: CodeLanguage; entry: string; files: CodeFile[]; buildSources: string[]; includeDirs?: string[]; pythonWat?: string };
export const PROJECT_FILE_LIMIT = 1200, PROJECT_BYTE_LIMIT = 8 * 1024 * 1024, FILE_BYTE_LIMIT = 1024 * 1024;
const encoder = new TextEncoder();
export function isSupportedProjectTextFile(path: string): boolean {
  const name = path.split('/').at(-1) ?? '';
  return /\.(?:c|cc|cpp|cxx|h|hh|hpp|hxx|inc|inl|ipp|tpp|py|pyi|rs|wat|txt|md|rst|json|jsonc|ya?ml|toml|xml|idl|cmake|sh|cfg|ini|csv|proto|msg|srv|action)$/i.test(name) || /^(?:CMakeLists\.txt|Makefile|Dockerfile|LICENSE(?:\..*)?|NOTICE(?:\..*)?|README(?:\..*)?|COPYING(?:\..*)?|package\.xml)$/i.test(name);
}
export function validCodePath(path: string): boolean {
  return path.length > 0 && path.length <= 200 && /^[a-zA-Z0-9_.\-/]+$/.test(path) &&
    path.split('/').every((part) => !!part && part !== '.' && part !== '..') &&
    !['tmp', 'sysroot', '__wasm_idle_build'].includes(path.split('/')[0]) && !path.startsWith('lib/clang/');
}
export function validateCodeProject(value: unknown): CodeProject {
  if (!value || typeof value !== 'object') throw new Error('Invalid code project.');
  const project = value as Partial<CodeProject>;
  if (project.format !== 'origincode' || project.version !== 1 || !['cpp', 'c', 'python', 'rust', 'wat'].includes(project.language ?? '')) throw new Error('Unrecognized code project format or language.');
  if (!Array.isArray(project.files) || project.files.length < 1 || project.files.length > PROJECT_FILE_LIMIT) throw new Error(`Project must contain 1–${PROJECT_FILE_LIMIT} files.`);
  const seen = new Set<string>(); let total = 0;
  const files = project.files.map((file) => {
    if (!file || typeof file.path !== 'string' || !validCodePath(file.path) || typeof file.content !== 'string') throw new Error('A file has an invalid path or content.');
    const size = encoder.encode(file.content).byteLength;
    if (size > FILE_BYTE_LIMIT) throw new Error(`File ${file.path} is larger than 1 MiB.`);
    if (seen.has(file.path)) throw new Error(`Duplicate file: ${file.path}`);
    seen.add(file.path); total += size;
    return { path: file.path, content: file.content };
  });
  if (total > PROJECT_BYTE_LIMIT) throw new Error('Project source exceeds 8 MiB.');
  for (const path of seen) {
    const parts = path.split('/');
    for (let i = 1; i < parts.length; i++) if (seen.has(parts.slice(0, i).join('/'))) throw new Error(`File conflicts with directory: ${path}`);
  }
  if (typeof project.entry !== 'string' || !seen.has(project.entry)) throw new Error('Select an existing entry file.');
  if (!Array.isArray(project.buildSources) || project.buildSources.some((path) => typeof path !== 'string' || !seen.has(path)) || new Set(project.buildSources).size !== project.buildSources.length) throw new Error('Invalid build source selection.');
  const includeDirs = project.includeDirs ?? [];
  if (!Array.isArray(includeDirs) || includeDirs.length > 64 || includeDirs.some((dir) => typeof dir !== 'string' || (dir !== '.' && !validCodePath(dir))) || new Set(includeDirs).size !== includeDirs.length) throw new Error('Invalid include directories.');
  if (project.pythonWat !== undefined && (project.language !== 'python' || typeof project.pythonWat !== 'string' || !seen.has(project.pythonWat) || !project.pythonWat.endsWith('.wat'))) throw new Error('Select an existing WAT file for Python.');
  return { format: 'origincode', version: 1, language: project.language!, entry: project.entry, files, buildSources: [...project.buildSources], includeDirs: [...includeDirs], ...(project.pythonWat ? { pythonWat: project.pythonWat } : {}) };
}
export function isTranslationUnit(path: string): boolean { return /\.(c|cc|cpp|cxx)$/.test(path); }

/** Rename only workspace metadata. Source imports/includes must be updated by the author. */
export function renameProjectFile(project: CodeProject, from: string, to: string): CodeProject {
  const current = validateCodeProject(project);
  if (!current.files.some(file => file.path === from)) throw new Error('The selected file no longer exists.');
  const mapPath = (path: string) => path === from ? to : path;
  return validateCodeProject({
    ...current,
    entry: mapPath(current.entry),
    files: current.files.map(file => ({ ...file, path: mapPath(file.path) })),
    buildSources: current.buildSources.map(mapPath),
    ...(current.pythonWat ? { pythonWat: mapPath(current.pythonWat) } : {}),
  });
}

export type ProjectSearchResult = { path: string; line: number; column: number; preview: string };
/** Bounded literal search; no user-supplied regular expressions. */
export function searchProjectFiles(files: readonly CodeFile[], query: string, caseSensitive = false, limit = 200): { results: ProjectSearchResult[]; truncated: boolean } {
  const results: ProjectSearchResult[] = [];
  if (!query || limit < 1) return { results, truncated: false };
  const needle = caseSensitive ? query : query.toLowerCase();
  for (const file of files) {
    const lines = file.content.split('\n');
    for (let line = 0; line < lines.length; line++) {
      const haystack = caseSensitive ? lines[line] : lines[line].toLowerCase();
      let offset = 0, position: number;
      while ((position = haystack.indexOf(needle, offset)) !== -1) {
        if (results.length >= limit) return { results, truncated: true };
        results.push({ path: file.path, line: line + 1, column: position + 1, preview: lines[line].trim().slice(0, 180) });
        offset = position + Math.max(needle.length, 1);
      }
    }
  }
  return { results, truncated: false };
}

/** Replace literal matches transactionally with bounded work and source-size checks. */
export function replaceProjectText(project: CodeProject, query: string, replacement: string, caseSensitive = false): { project: CodeProject; count: number } {
  const current = validateCodeProject(project);
  if (!query || query.length > 200 || replacement.length > 10000) throw new Error('Enter a search term of up to 200 characters and a replacement of up to 10,000 characters.');
  const expression = new RegExp(query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'), caseSensitive ? 'g' : 'gi');
  const replacementBytes = encoder.encode(replacement).byteLength;
  let totalBytes = 0, count = 0;
  const files = current.files.map(file => {
    const originalBytes = encoder.encode(file.content).byteLength;
    let fileBytes = originalBytes, localCount = 0;
    for (const match of file.content.matchAll(expression)) {
      if (++count > 10000) throw new Error('Too many matches to replace at once (maximum 10,000).');
      localCount++;
      fileBytes += replacementBytes - encoder.encode(match[0]).byteLength;
      if (fileBytes > FILE_BYTE_LIMIT) throw new Error(`Replacement would make ${file.path} larger than 1 MiB.`);
    }
    totalBytes += fileBytes;
    if (totalBytes > PROJECT_BYTE_LIMIT) throw new Error('Replacement would exceed the project size limit.');
    return localCount ? { ...file, content: file.content.replace(expression, () => replacement) } : file;
  });
  return { project: validateCodeProject({ ...current, files }), count };
}
