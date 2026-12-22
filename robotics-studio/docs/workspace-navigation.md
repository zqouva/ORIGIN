# Workspace navigation

The left sidebar has Hierarchy, Layers and Code controls. Layers are visual-object groups, not Photoshop compositing or paint layers; reordering them only changes the list. The Code button opens the built-in browser coding workspace, with a hierarchy-style explorer, open-file tabs, project-wide literal search and replace, and file rename. The Appearance selector switches between the app appearance and Tokyo Night for this code workspace; the choice is stored locally in the browser. Replace All is confirmed and applies to the whole project; it does not have cross-file undo. Ctrl/Cmd+Shift+F opens project search; Ctrl/Cmd+S attaches code in memory, but the robot project still needs to be exported to save it. Closing warns about edited, unattached language projects. Renaming updates entry/build metadata but does not rewrite source imports. It uses Monaco, not VSCodium, and does not support its extension host, native terminal, or full desktop IDE services. See the browser terminal, Python debugger, and limited snippet-pack extension format below. Code must be attached to the robot and the robot project saved for it to persist there, or exported as a separate code project.

The animation panel now displays per-joint rows for existing pose keys. Select a diamond to edit that joint's value at that time. Pose keys can be retimed or deleted as whole keys; capture records the current supported single-axis joint pose. Each pose key can set the outgoing segment to constant, linear, cubic or bounce easing; cubic and bounce formulas are translated from Blender’s BSD-licensed easing implementation. The setting applies to all joints at that pose key, and preview affects the viewer only. There are no independent per-channel key insertion/deletion, F-curves, Bezier handles, NLA, skeletal animation or Blender file compatibility.

On screens narrower than 640px, the Hierarchy, Properties and Viewport controls switch between mutually exclusive side panels and the unobstructed viewport without changing the saved desktop sidebar layout. Tool panels use a scrollable bottom sheet; the code workspace uses the full screen. Touch workflows and small layouts are still an incremental improvement, not a complete mobile redesign.

## Browser terminal, debugging and snippets

Open **Terminal · project sandbox** for `help`, `pwd`, `ls`, `cd`, `cat`, `run`, `build`, `stop`, and `clear`, with up/down command history. Paths refer only to the current in-memory code project; this is not an OS shell, has no pipes, interactive stdin, package manager or system filesystem, and program output is shown separately. Build produces WebAssembly for C, C++ and WAT. Rust remote mode still sends code to Rust Playground if explicitly selected.

**Debugger · Python** supports line breakpoints, step into, step over, step out, continue, stop, a call stack and a limited snapshot of local variables for Python project files. It initially pauses on the first project line; line breakpoints can be toggled in the rich editor gutter or entered manually for the active Python file, and exist only in the current workspace session. The current execution line is highlighted in the rich editor. Breakpoints are not automatically moved when lines or files are edited or renamed. Locals show primitive values and type names, not arbitrary expressions or object inspection. The Diagnostics panel links recognized source locations in output for C, C++, Python, Rust and WAT to project files; output without a recognizable location is not linked. Source-linked diagnostics are not a debugger: C, C++, Rust and WAT breakpoints and stepping, conditional breakpoints and VS Code debug extensions are not supported. Debugging requires browser cross-origin isolation and shared memory; otherwise the debugger displays an unavailable message. Execution between pauses is time-limited and a single pause expires after five minutes. Python code is trusted code and can access browser APIs and network.

**Extensions · snippet packs** loads one bounded, declarative JSON snippet pack into the current session. Choose **Append to file** to append a matching-language snippet to the current source file. Loading a pack does not persist it, execute its contents, install a package, or provide a VS Code extension host. Snippet text becomes project source and can execute when you run the project, so only use trusted packs. Save or attach the edited code as usual. Example format:

```json
{
  "format": "origin-snippets",
  "version": 1,
  "name": "Robot examples",
  "snippets": [
    { "name": "Report", "language": "python", "text": "\nprint('ready')\n" }
  ]
}
```

Supported language identifiers are `c`, `cpp`, `python`, `rust` and `wat`. Packs are limited to 64 KB and 100 snippets. This is an initial data-only extension point, not VSIX or marketplace compatibility.

## Upstream code and compatibility

The workspace uses Monaco and includes two unmodified Code-OSS C/C++ region snippets and VS Code's Debug Adapter Protocol declarations, pinned and licensed in `third_party/vscode-debug`. The browser Python worker maps a small subset of DAP-style resume requests to its own trace implementation; this is not a complete Debug Adapter Protocol server or an extension host. The Microsoft Python extension delegates debugging to the separately distributed debugpy extension. CodeLLDB targets native LLDB processes; rust-analyzer supplies Rust language analysis rather than debugging. None of those three projects is bundled or running in ORIGIN yet. Supporting them without an external server requires compatible browser builds and an extension/adapter host.

**WAT language service:** The rich editor starts a local browser worker for the current `.wat` file using `@emnudge/wat-lsp` (MIT) and web-tree-sitter. It provides live parser diagnostics, hover, same-file definition and references, and upstream static completions. It does not understand other project files; WABT remains the authority when assembling/running. Upstream 0.10.0 has a semantic-highlight query incompatibility, so semantic highlighting is not enabled. Python, Rust and C/C++ language servers are not yet integrated.
