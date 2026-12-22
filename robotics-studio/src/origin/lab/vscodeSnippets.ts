import rawCppSnippets from '../../../third_party/vscode-debug/cpp.code-snippets?raw';
import type * as Monaco from 'monaco-editor';

type Snippet = { prefix: string; body: string[]; description: string };
const snippets = Object.entries(JSON.parse(rawCppSnippets) as Record<string, Snippet>);

/** Register the bundled Code-OSS C/C++ snippets for ORIGIN project models only. */
export function registerVscodeCppSnippets(monaco: typeof Monaco) {
  return monaco.languages.registerCompletionItemProvider('cpp', {
    triggerCharacters: ['#'],
    provideCompletionItems(model, position) {
      if (!model.uri.toString().startsWith('file:///origin/')) return { suggestions: [] };
      const word = model.getWordUntilPosition(position);
      const hash = word.startColumn > 1 && model.getLineContent(position.lineNumber)[word.startColumn - 2] === '#';
      const range = { startLineNumber: position.lineNumber, endLineNumber: position.lineNumber, startColumn: word.startColumn - (hash ? 1 : 0), endColumn: word.endColumn };
      return { suggestions: snippets.map(([name, snippet]) => ({ label: snippet.prefix, detail: snippet.description, documentation: name, kind: monaco.languages.CompletionItemKind.Snippet, insertText: snippet.body.join('\n'), insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet, range })) };
    },
  });
}
