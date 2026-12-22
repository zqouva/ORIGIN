# VS Code Debug Adapter Protocol declarations

`debugProtocol.d.ts`, `cpp.code-snippets` and `LICENSE.txt` are copied from Microsoft VS Code (with trailing blank lines trimmed from the declaration),
commit `4603dd4b2538154134f7e77039699946c6879590`, MIT licensed:
https://github.com/microsoft/vscode/blob/4603dd4b2538154134f7e77039699946c6879590/src/vs/workbench/contrib/debug/common/debugProtocol.d.ts

https://github.com/microsoft/vscode/blob/4603dd4b2538154134f7e77039699946c6879590/extensions/cpp/snippets/cpp.code-snippets

ORIGIN's browser Python adapter uses the request shapes for a small subset of the
protocol. This does not include VS Code's workbench or debugger extension host,
CodeLLDB, debugpy, or rust-analyzer; their execution requires separate integration. The C/C++ region snippets are registered as Monaco completions from the upstream `extensions/cpp/snippets/cpp.code-snippets` file.
