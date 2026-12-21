import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { restoreHighlightMaterialState } from './highlightMaterialState';

test('restoring an ordinary hover does not invalidate the material shader', () => {
  const material = new THREE.MeshStandardMaterial({ color: 0x334455 });
  const originalVersion = material.version;
  restoreHighlightMaterialState(material, {
    transparent: false, opacity: 1, depthTest: true, depthWrite: true,
    colorHex: 0x334455, emissiveHex: 0, emissiveIntensity: 1,
  });
  assert.equal(material.version, originalVersion);
  material.opacity = 0.3;
  material.color.setHex(0xffffff);
  restoreHighlightMaterialState(material, {
    transparent: false, opacity: 1, depthTest: true, depthWrite: true,
    colorHex: 0x334455,
  });
  assert.equal(material.version, originalVersion);
  assert.equal(material.opacity, 1);
  assert.equal(material.color.getHex(), 0x334455);
  material.transparent = true;
  restoreHighlightMaterialState(material, { transparent: false, opacity: 1, depthTest: true, depthWrite: true });
  assert.equal(material.version, originalVersion + 1);
  material.dispose();
});
