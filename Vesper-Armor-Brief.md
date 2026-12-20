# Vesper: art shells + articulated inner frame

## The division
The ORIGIN project is a **simulation-only fitting rig**, not a manufactured
or hardware-validated drivetrain. The geometry represents the envelope of a
possible inner frame. The small circular details are visual placeholders,
not engineered hole patterns. Masses, inertia, joint limits, effort values,
collision shapes and link dimensions are provisional estimates.

Tencent's model should produce the exterior sculpt only. It should not be
expected to generate an armature, real motors, mechanisms, mounting interfaces,
accurate clearances or working joints. The generated mesh must be reviewed,
segmented and fitted to the inner rig; simply importing an unmodified full-body
mesh will not make the armor move with the joints.

## Main prompt — original black / white / crimson Vesper
Use the supplied original Vesper character sheet as the primary visual reference.
Create a detailed 3D exterior armor sculpt for Vesper, a humanoid combat-sport
robot. Match the reference's long athletic silhouette, sharply layered black and
white armor, deep crimson accents, pointed asymmetrical plate edges, angular
helmet with a narrow white faceplate and crimson facial mark, prominent shoulder
plates with small red crosses, layered waist skirt, large angular forearm armor,
long tapered armored shins, and mechanical-looking fingers. Put a restrained
ORIGIN wordmark on the chest if readable; it can be added after generation.

The result is **exterior art only**, not an engineering model: no internal
skeleton, motors, shafts, rig, real fasteners or simulated joints. Neutral
standing pose with both feet flat, looking forward, straight arms hanging close
to the body with a small gap at the sides, and hands open. Keep the left and right hands, arms and legs distinguishable.
Leave visible separation at the neck, waist, shoulders, elbows, wrists, hips,
knees, ankles and fingers; do not sculpt a continuous solid body across those
joint lines. The stylized plates should visually cover the inner structure without
filling the spaces reserved for it. Preserve thickness visually but do not add
unverifiable interior hardware. Clean textured 3D model, not a drawing, base,
background, floor, extra characters or text panels. No halo, no blue, no wings.

## Dual-form variation
Use the second reference instead: split crimson/blue facial mask and asymmetrical
crimson/blue accents, the delicate ring above the head, and longer trailing skirt
armor. Keep the exact same neutral pose, body proportions, exterior segment
boundaries and inner-frame fit as the original so both forms can be fitted to one
rig. Generate the halo as a separate visual object if the tool supports it.

## Negative prompt (if supported)
Solid fused joints, fused fingers, one-piece solid infill, invented motors,
weapons, extra limbs, extra people, scenic base, clothing fabric, smooth rounded
cartoon proportions, replacement logo, blue accents or halo in the original form.

## What to send back
Export GLB / GLTF with textures if available, otherwise OBJ + MTL + textures in
a ZIP. Keep each visible shell separate when the tool allows it. If it outputs a
single mesh that is fine: send the original file and we will need to segment,
repair and refit it before attaching it to links. Do not rely on generated object
names, pivot placement, real-world scale or automatic joint clearance being right.
Confirm that you have rights to use the reference and generated output under the
model service's terms before publication.

## Fitting reference in this kit
`Vesper-Inner-Frame.originproj` is an articulated 64-joint ORIGIN rig.
`Vesper-Inner-Reference.obj` / `.mtl` is a static neutral-pose frame reference,
not a rig or an actuator design. `Vesper-Joint-Landmarks.json` contains the
rig's joint topology, neutral pivots and axes. Coordinates are in meters,
right-handed: X forward, Y left, Z up, pelvis origin (0, 0, 0). Neutral feet
sit approximately 0.85 m below the pelvis. OBJ local link groups correspond to
ORIGIN link names. The reference's neutral frame is upright with arms down;
AI-generated output must be aligned or re-posed during fitting.

The pivot and motor positions are preliminary; do not manufacture parts from
these files. After receiving the armor, align its scale/pose, segment it by link,
assign a pivot from the landmarks, and check joint motion and mesh intersections.
Rendering-only shells are not collision or inertial geometry. Decide separately
which collision shapes are needed, then validate ranges, clearances, masses,
stability, actuator sizing, electrical/thermal systems and all safety features.
