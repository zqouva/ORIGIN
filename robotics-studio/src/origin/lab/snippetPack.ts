import type { CodeLanguage } from './codeProject';

export type SnippetPack = { name: string; snippets: { name: string; language: CodeLanguage; text: string }[] };
const languages = new Set(['c', 'cpp', 'python', 'rust', 'wat']);
/** Declarative data only: never evaluate code from a pack. */
export function parseSnippetPack(text: string): SnippetPack {
  if (new TextEncoder().encode(text).length > 65536) throw new Error('Snippet pack exceeds 64 KB.');
  const value: unknown = JSON.parse(text);
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw new Error('Expected a snippet pack object.');
  const pack = value as Record<string, unknown>;
  if (pack.format !== 'origin-snippets' || pack.version !== 1 || typeof pack.name !== 'string' || !pack.name.trim() || pack.name.length > 100 || !Array.isArray(pack.snippets) || pack.snippets.length < 1 || pack.snippets.length > 100) throw new Error('Invalid snippet pack metadata.');
  const snippets = pack.snippets.map((item: unknown) => {
    if (!item || typeof item !== 'object' || Array.isArray(item)) throw new Error('Invalid snippet.');
    const snippet = item as Record<string, unknown>;
    if (typeof snippet.name !== 'string' || !snippet.name.trim() || snippet.name.length > 100 || typeof snippet.language !== 'string' || !languages.has(snippet.language) || typeof snippet.text !== 'string' || snippet.text.length > 10000) throw new Error('Invalid snippet.');
    return { name: snippet.name, language: snippet.language as CodeLanguage, text: snippet.text };
  });
  return { name: pack.name, snippets };
}
