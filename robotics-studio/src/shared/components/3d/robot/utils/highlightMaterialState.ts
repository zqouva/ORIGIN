import * as THREE from 'three';

export interface HighlightedMaterialState {
  transparent: boolean;
  opacity: number;
  depthTest: boolean;
  depthWrite: boolean;
  colorHex?: number;
  emissiveHex?: number;
  emissiveIntensity?: number;
}

export function restoreHighlightMaterialState(material: THREE.Material, state: HighlightedMaterialState): void {
  const transparentChanged = material.transparent !== state.transparent;
  material.transparent = state.transparent;
  material.opacity = state.opacity;
  material.depthTest = state.depthTest;
  material.depthWrite = state.depthWrite;
  const colored = material as THREE.Material & { color?: THREE.Color; emissive?: THREE.Color; emissiveIntensity?: number };
  if (state.colorHex !== undefined && colored.color?.isColor) colored.color.setHex(state.colorHex);
  if (state.emissiveHex !== undefined && colored.emissive?.isColor) colored.emissive.setHex(state.emissiveHex);
  if (state.emissiveIntensity !== undefined && 'emissiveIntensity' in colored) colored.emissiveIntensity = state.emissiveIntensity;
  // Color, opacity and depth are updated without rebuilding the shader program.
  if (transparentChanged) material.needsUpdate = true;
}
