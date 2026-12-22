# Workspace navigation

The left sidebar has Hierarchy, Layers and Code controls. Layers are visual-object groups, not Photoshop compositing or paint layers; reordering them only changes the list. The Code button opens the built-in browser coding workspace, with open-file tabs, project-wide literal search and replace, and file rename. Replace All is confirmed and applies to the whole project; it does not have cross-file undo. Ctrl/Cmd+Shift+F opens project search; Ctrl/Cmd+S attaches code in memory, but the robot project still needs to be exported to save it. Closing warns about edited, unattached language projects. Renaming updates entry/build metadata but does not rewrite source imports. It uses Monaco, not VSCodium, and does not support its extension host, native terminal, or full desktop IDE services. See the browser terminal, Python debugger, and limited snippet-pack extension format below. Code must be attached to the robot and the robot project saved for it to persist there, or exported as a separate code project.

The animation panel now displays per-joint rows for existing pose keys. Select a diamond to edit that joint's value at that time. Pose keys can be retimed or deleted as whole keys; capture records the current supported single-axis joint pose. Interpolation is linear, and preview affects the viewer only. There are no independent per-channel key insertion/deletion, F-curves, Bezier handles, NLA, skeletal animation or Blender file compatibility.

On screens narrower than 640px, the Hierarchy, Properties and Viewport controls switch between mutually exclusive side panels and the unobstructed viewport without changing the saved desktop sidebar layout. Tool panels use a scrollable bottom sheet; the code workspace uses the full screen. Touch workflows and small layouts are still an incremental improvement, not a complete mobile redesign.

## Browser terminal, debugging and snippets

Open **Terminal · project sandbox** for `help`, `pwd`, `ls`, `cd`, `cat`, `run`, `build`, `stop`, and `clear`, with up/down command history. Paths refer only to the current in-memory code project; this is not an OS shell, has no pipes, interactive stdin, package manager or system filesystem, and program output is shown separately. Build produces WebAssembly for C, C++ and WAT. Rust remote mode still sends code to Rust Playground if explicitly selected.

**Debugger · Python** supports line breakpoints, step into, continue, stop, a call stack and a limited snapshot of local variables for Python project files. It initially pauses on the first project line; line breakpoints are entered manually for the active Python file and exist only in the current workspace session. Breakpoints are not automatically moved when lines or files are edited or renamed. Locals show primitive values and type names, not arbitrary expressions or object inspection. C, C++, Rust and WAT debugging, conditional breakpoints, step over/out and VS Code debug extensions are not supported. Debugging requires browser cross-origin isolation and shared memory; otherwise the debugger displays an unavailable message. Execution between pauses is time-limited and a single pause expires after five minutes. Python code is trusted code and can access browser APIs and network.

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
