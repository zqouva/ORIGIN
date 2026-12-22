# Workspace navigation

The left sidebar has Hierarchy, Layers and Code controls. Layers are visual-object groups, not Photoshop compositing or paint layers; reordering them only changes the list. The Code button opens the browser coding workspace. It uses Monaco and a project explorer with open-file tabs; it is not VSCodium and does not support its extension host, native terminal, debugger, or full desktop IDE services. Code must be attached to the robot and the robot project saved for it to persist there, or exported as a separate code project.

The animation panel now displays per-joint rows for existing pose keys. Select a diamond to edit that joint's value at that time. Pose keys can be retimed or deleted as whole keys; capture records the current supported single-axis joint pose. Interpolation is linear, and preview affects the viewer only. There are no independent per-channel key insertion/deletion, F-curves, Bezier handles, NLA, skeletal animation or Blender file compatibility.

On screens narrower than 640px, the Hierarchy, Properties and Viewport controls switch between mutually exclusive side panels and the unobstructed viewport without changing the saved desktop sidebar layout. Tool panels use a scrollable bottom sheet; the code workspace uses the full screen. Touch workflows and small layouts are still an incremental improvement, not a complete mobile redesign.
