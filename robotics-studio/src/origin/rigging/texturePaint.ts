import * as THREE from 'three';

const ownedMaterials = new WeakSet<THREE.Material>();
const ownedTextures = new WeakSet<THREE.Texture>();
export const isPaintMaterial = (material: THREE.Material) => ownedMaterials.has(material);
export const isPaintTexture = (texture: THREE.Texture) => ownedTextures.has(texture);
export type TextureBrushPoint = { u: number; v: number; breakBefore?: boolean };
type PaintMaterial = THREE.MeshStandardMaterial | THREE.MeshBasicMaterial;
type PaintTarget = { geometry: THREE.BufferGeometry; uv: THREE.BufferAttribute; count: number; image: CanvasImageSource & {width: number; height: number}; texture: THREE.Texture; material: PaintMaterial };

function paintTarget(mesh: THREE.Mesh, color: string, opacity: number): PaintTarget {
  const geometry = mesh.geometry, uv = geometry.getAttribute('uv'), position = geometry.getAttribute('position'), index = geometry.index;
  if ((mesh as THREE.SkinnedMesh).isSkinnedMesh || (mesh as THREE.InstancedMesh).isInstancedMesh || Object.keys(geometry.morphAttributes).length) throw new Error('Texture painting supports rigid meshes only.');
  if (!position || !uv || !(uv instanceof THREE.BufferAttribute) || uv.itemSize !== 2 || uv.count !== position.count) throw new Error('Texture painting requires non-interleaved UV coordinates.');
  const count = index?.count ?? position.count;
  if (count % 3 || geometry.drawRange.start !== 0 || Number.isFinite(geometry.drawRange.count)) throw new Error('Unsupported triangle list or restricted draw range.');
  if (!/^#[0-9a-f]{6}$/i.test(color) || !Number.isFinite(opacity) || opacity <= 0 || opacity > 1) throw new Error('Choose a valid color and opacity greater than 0 and at most 1.');
  if (Array.isArray(mesh.material)) throw new Error('Texture painting currently supports one material per mesh.');
  const material = mesh.material as PaintMaterial;
  if (!(material instanceof THREE.MeshStandardMaterial) && !(material instanceof THREE.MeshBasicMaterial)) throw new Error('Texture painting requires a standard or basic material.');
  const texture = material.map;
  if (!texture || texture.mapping !== THREE.UVMapping || texture.channel !== 0 || texture.flipY || texture.rotation !== 0 || !texture.offset.equals(new THREE.Vector2(0, 0)) || !texture.repeat.equals(new THREE.Vector2(1, 1)) || !texture.center.equals(new THREE.Vector2(0, 0)) || !texture.matrixAutoUpdate) throw new Error('Texture painting requires an untransformed glTF base-color texture using UV0.');
  const image = texture.image as CanvasImageSource & {width: number; height: number};
  if (!image || !Number.isInteger(image.width) || !Number.isInteger(image.height) || image.width < 1 || image.height < 1 || image.width > 2048 || image.height > 2048) throw new Error('Texture painting requires a drawable texture no larger than 2048 × 2048.');
  return { geometry, uv, count, image, texture, material };
}

function paintMask(mesh: THREE.Mesh, target: PaintTarget, color: string, opacity: number, draw: (ctx: CanvasRenderingContext2D) => void): THREE.Mesh {
  const { image, texture, material } = target;
  const canvas = document.createElement('canvas'), mask = document.createElement('canvas');
  canvas.width = mask.width = image.width; canvas.height = mask.height = image.height;
  const ctx = canvas.getContext('2d'), maskCtx = mask.getContext('2d');
  if (!ctx || !maskCtx) throw new Error('Could not create the texture paint canvas.');
  try { ctx.drawImage(image, 0, 0); ctx.getImageData(0, 0, 1, 1); }
  catch { throw new Error('The texture cannot be read for painting. Use a local, self-contained GLB.'); }
  maskCtx.fillStyle = '#ffffff'; maskCtx.strokeStyle = '#ffffff'; draw(maskCtx);
  maskCtx.globalCompositeOperation = 'source-in'; maskCtx.globalAlpha = opacity; maskCtx.fillStyle = color; maskCtx.fillRect(0, 0, image.width, image.height);
  ctx.globalCompositeOperation = 'source-atop'; ctx.drawImage(mask, 0, 0);
  const nextTexture = texture.clone(); nextTexture.source = new THREE.Source(canvas); nextTexture.userData.mimeType = 'image/png'; nextTexture.needsUpdate = true; ownedTextures.add(nextTexture);
  const nextMaterial = material.clone(); nextMaterial.map = nextTexture; nextMaterial.needsUpdate = true; ownedMaterials.add(nextMaterial);
  const result = mesh.clone(false); result.material = nextMaterial; return result;
}

/** Paint selected triangles into a private copy of the existing base-color texture. */
export function paintSelectedTexture(mesh: THREE.Mesh, selected: ReadonlySet<number>, color: string, opacity: number): THREE.Mesh {
  const target = paintTarget(mesh, color, opacity), { geometry, uv, count, image } = target, index = geometry.index;
  if (!selected.size || selected.size > 50_000) throw new Error('Select between 1 and 50,000 faces to paint.');
  for (const face of selected) if (!Number.isInteger(face) || face < 0 || face >= count / 3) throw new Error('Selection contains an invalid face.');
  const triangles: number[][] = [];
  for (const face of selected) {
    const points: number[] = [];
    for (let corner = 0; corner < 3; corner++) {
      const vertex = index ? index.getX(face * 3 + corner) : face * 3 + corner;
      if (!Number.isInteger(vertex) || vertex < 0 || vertex >= uv.count) throw new Error('Mesh contains an invalid index.');
      const x = uv.getX(vertex), y = uv.getY(vertex);
      if (!Number.isFinite(x) || !Number.isFinite(y) || x < 0 || x > 1 || y < 0 || y > 1) throw new Error('Selected faces contain UVs outside 0–1; tiled textures are not supported.');
      points.push(x * image.width, y * image.height);
    }
    triangles.push(points);
  }
  return paintMask(mesh, target, color, opacity, ctx => {
    for (const [ax, ay, bx, by, cx, cy] of triangles) { ctx.beginPath(); ctx.moveTo(ax, ay); ctx.lineTo(bx, by); ctx.lineTo(cx, cy); ctx.closePath(); ctx.fill(); }
  });
}

/** Paint a sampled surface stroke in UV pixels; large UV jumps are treated as seams. */
export function paintTextureStroke(mesh: THREE.Mesh, points: readonly TextureBrushPoint[], color: string, opacity: number, radius: number): THREE.Mesh {
  const target = paintTarget(mesh, color, opacity), { image } = target;
  if (!points.length || points.length > 512) throw new Error('A brush stroke needs between 1 and 512 samples.');
  if (!Number.isFinite(radius) || radius < 1 || radius > 128) throw new Error('Texture brush radius must be between 1 and 128 pixels.');
  for (const { u, v } of points) if (!Number.isFinite(u) || !Number.isFinite(v) || u < 0 || u > 1 || v < 0 || v > 1) throw new Error('Brush UVs outside 0–1 are not supported.');
  return paintMask(mesh, target, color, opacity, ctx => {
    ctx.lineWidth = radius * 2; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    let previous: TextureBrushPoint | null = null;
    for (const point of points) {
      const x = point.u * image.width, y = point.v * image.height;
      if (previous && !point.breakBefore && Math.hypot(point.u - previous.u, point.v - previous.v) <= .1) {
        ctx.beginPath(); ctx.moveTo(previous.u * image.width, previous.v * image.height); ctx.lineTo(x, y); ctx.stroke();
      } else { ctx.beginPath(); ctx.arc(x, y, radius, 0, Math.PI * 2); ctx.fill(); }
      previous = point;
    }
  });
}
