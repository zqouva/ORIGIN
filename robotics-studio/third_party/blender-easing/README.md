# Blender easing functions

`easing.cc` is the unmodified upstream file from Blender commit
`d812e0543394c5b4ad2141769d70d7bdfa3e1eb0`,
`source/blender/blenlib/intern/easing.cc` (blob `6ca22d5747a3485f0c16acd781aa66f7bffbe2d6`).
Copyright 2001 Robert Penner, BSD-3-Clause; see LICENSE.

`src/origin/animation/blenderEasing.ts` translates the cubic and bounce functions
into TypeScript; JavaScript uses double rather than C++ single precision. The
rest of Blender's GPL animation editor, Bézier handles, and armature system is
not included. This BSD-licensed file does not change the studio's license.
