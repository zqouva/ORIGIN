// Run against a dev server with ORIGIN_STUDIO_URL and ORIGIN_VESPER_PROJECT set.
import puppeteer from 'puppeteer';
import path from 'node:path';
import assert from 'node:assert/strict';

const browser = await puppeteer.launch({
  headless: true,
  executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE,
  args: process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'],
});
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('error', (error) => errors.push(`Page crash: ${error.message}`));
  page.on('pageerror', (error) => errors.push(error.message));
  await page.setViewport({ width: 1360, height: 900 });
  const url = new URL(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/');
  url.searchParams.set('regressionDebug', '1');
  await page.goto(url.href, { waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForSelector('input[aria-label="Open project or file"]', { timeout: 120000 });
  const fixture = path.resolve(process.env.ORIGIN_VESPER_PROJECT || '../Vesper-GLB-Performance.originproj');
  await (await page.$('input[aria-label="Open project or file"]')).uploadFile(fixture);
  await page.waitForFunction(async () => {
    const robot = (await import('/src/shared/debug/regressionState.ts')).regressionDebugState.primaryRuntimeRobot;
    let trees = 0;
    robot?.traverse((object) => { if (object.isMesh && object.geometry?.boundsTree) trees++; });
    return trees >= 15;
  }, { timeout: 180000 });
  const metrics = await page.evaluate(async () => {
    const { regressionDebugState } = await import('/src/shared/debug/regressionState.ts');
    const robot = regressionDebugState.primaryRuntimeRobot;
    const source = await (await fetch('/src/core/loaders/meshRaycastAcceleration.ts')).text();
    const threePath = source.match(/from "([^\"]*\/three\.js\?[^\"]+)"/)[1];
    const THREE = await import(threePath);
    const meshes = [];
    robot.traverse((mesh) => { if (mesh.isMesh && mesh.geometry?.boundsTree) meshes.push(mesh); });
    const mesh = meshes.reduce((a, b) => a.geometry.index.count > b.geometry.index.count ? a : b);
    robot.updateWorldMatrix(true, true);
    const position = mesh.geometry.getAttribute('position');
    const index = mesh.geometry.index;
    const a = new THREE.Vector3().fromBufferAttribute(position, index.getX(0)).applyMatrix4(mesh.matrixWorld);
    const b = new THREE.Vector3().fromBufferAttribute(position, index.getX(1)).applyMatrix4(mesh.matrixWorld);
    const c = new THREE.Vector3().fromBufferAttribute(position, index.getX(2)).applyMatrix4(mesh.matrixWorld);
    const center = a.clone().add(b).add(c).multiplyScalar(1 / 3);
    const normal = b.clone().sub(a).cross(c.clone().sub(a)).normalize();
    const raycaster = new THREE.Raycaster(center.clone().addScaledVector(normal, 0.02), normal.clone().negate());
    const native = []; THREE.Mesh.prototype.raycast.call(mesh, raycaster, native);
    const fast = []; mesh.raycast(raycaster, fast);
    const summary = (hits) => hits.map((hit) => ({ face: hit.faceIndex, distance: Number(hit.distance.toFixed(6)) })).sort((a, b) => a.distance - b.distance);
    const n = 100;
    let start = performance.now(); for (let i = 0; i < n; i++) THREE.Mesh.prototype.raycast.call(mesh, raycaster, []);
    const nativeMs = performance.now() - start;
    start = performance.now(); for (let i = 0; i < n; i++) mesh.raycast(raycaster, []);
    const acceleratedMs = performance.now() - start;
    const canvases = [...document.querySelectorAll('canvas')];
    window.__vesperContextLosses = 0;
    canvases.forEach((canvas) => canvas.addEventListener('webglcontextlost', () => window.__vesperContextLosses++));
    return { meshCount: meshes.length, triangles: mesh.geometry.index.count / 3, native: summary(native), fast: summary(fast), nativeMs, acceleratedMs };
  });
  assert.equal(metrics.meshCount, 15);
  assert.ok(metrics.native.length > 0, 'test ray must hit the mesh');
  assert.deepEqual(metrics.fast, metrics.native);
  const slider = await page.$('input[type="range"]');
  const bounds = await slider.boundingBox();
  assert.ok(bounds);
  const start = performance.now();
  for (let i = 0; i < 8; i++) {
    await page.mouse.move(bounds.x + bounds.width * 0.3, bounds.y + bounds.height / 2);
    await page.mouse.down();
    await page.mouse.move(bounds.x + bounds.width * (i % 2 ? 0.35 : 0.65), bounds.y + bounds.height / 2);
    await page.mouse.up();
    await page.mouse.move(550 + (i % 4) * 45, 250 + (i % 3) * 80);
    await page.mouse.click(550 + (i % 4) * 45, 250 + (i % 3) * 80);
  }
  const contextLosses = await page.evaluate(() => window.__vesperContextLosses);
  assert.equal(contextLosses, 0);
  assert.deepEqual(errors, []);
  console.log('Vesper interaction smoke passed', { ...metrics, interactionMs: performance.now() - start, contextLosses });
} finally {
  await browser.close();
}
