# Mesh pairing (experimental)

The Mesh pairing tool attaches **rigid mesh objects** from a self-contained local GLB to links in the active ORIGIN robot. It does not create a robot automatically or infer a usable skeleton, joint pivots, axes, limits, motors, collision shapes, inertias, or controls.

1. Open or create a robot with links and joints. Import the self-contained `.glb` through File; it appears in the asset library.
2. Open **Toolbox → Mesh pairing**, choose the GLB, and select **Inspect parts**.
3. Select one rigid mesh object and the target link. Select the source up-axis: Y-up is the glTF convention; Z-up means the file already uses robot coordinates. Align the GLB and robot component frames and use the desired robot pose before pairing.
4. Choose **Add part to link**. ORIGIN writes a separate local GLB with that mesh's full scene-relative rest transform and its embedded materials; it appends the visual without removing existing visuals. Repeat for other pieces. Adjust link geometry offsets and joint origins in the normal editor when required.
5. Save an `.originproj` to keep the paired assets and link assignments. Robot joint animation can then be authored with the existing Animation tool.

The tool supports only mesh nodes with rigid geometry. It rejects skinned, instanced and morph-target meshes rather than silently discarding deformation. It does not import GLB animation clips, split a single welded mesh into meaningful limbs, guess joint locations, or pair actuators. A file with one mesh object is not automatically separable into robot parts. External files and network URLs are not loaded; use a self-contained GLB.

This is a visual pairing workflow. The current MuJoCo preview does not directly load GLB visual meshes; they need conversion to a supported mesh format for that preview. Neither pairing nor animation validates balance, collision clearance, dynamics, manufacturability, or hardware safety.
