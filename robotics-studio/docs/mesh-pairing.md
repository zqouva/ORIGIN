# Mesh pairing and plane cuts (experimental)

Mesh pairing attaches rigid mesh surfaces from a self-contained local GLB to links in the active robot. It does **not** infer a skeleton or create joints, pivots, limits, motors, collision shapes, inertias, or controls.

1. Open or create a robot with links and joints, then import the self-contained `.glb` through File.
2. Open **Toolbox → Mesh pairing**, choose the GLB, and select **Inspect parts**.
3. For a single welded mesh, select the part, choose an X, Y or Z plane and enter a coordinate within the shown approximate range. Select **Split selected part**. The plane is in the original GLB scene coordinates, before the up-axis conversion. The selected part becomes two selectable parts. Repeat as needed. Each triangle is clipped at the plane and attributes, including UVs, are interpolated. Cut boundaries are **open**, not capped; the tool does not infer which cut isolates a limb, preview a cut plane, or split by connected components.
4. Select a piece and a target link. Choose the source up-axis: Y-up is standard glTF, Z-up is already in robot coordinates. Align the GLB and robot frames in the desired robot pose. **Add part to link** exports a separate textured GLB with its scene-relative transform, appending it to any existing visuals. Repeat for other pieces. Edit link offsets and joint origins separately.
5. Save an `.originproj` to retain paired assets and assignments. Unpaired cut pieces exist only during the current inspection; reinspecting the source starts over. The existing Animation tool can animate robot joints.

Only rigid triangle meshes are supported. Skinned, instanced and morph-target meshes are rejected; GLB animation clips are not imported. External files and network URLs are not loaded. Splitting can require substantial memory on large assets.

For the MuJoCo preview, self-contained rigid GLB meshes are automatically converted to sampled convex STL hulls. The physics mesh omits texture and concave detail; the viewer attempts to overlay the original textured GLB on the corresponding moving body, falling back to the hull if loading fails. A warning is shown. This is an approximation, not an accurate visual representation or validated collision shape. The preview can still reject degenerate/coplanar meshes and unsupported assets. Neither pairing nor animation validates balance, collision clearance, dynamics, manufacturability, or hardware safety.
