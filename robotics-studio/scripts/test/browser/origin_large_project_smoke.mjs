// Use make_large_vesper_fixture.py to create the disposable test project first.
import puppeteer from 'puppeteer';
import assert from 'node:assert/strict';

const fixture = process.env.ORIGIN_LARGE_PROJECT;
if (!fixture) throw new Error('Set ORIGIN_LARGE_PROJECT to the generated fixture path.');
const browser = await puppeteer.launch({
  headless: true,
  executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE,
  args: process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'],
});
try {
  const page = await browser.newPage();
  const errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  page.on('error', (error) => errors.push(`Page crash: ${error.message}`));
  await page.setViewport({ width: 1360, height: 900 });
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', { waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForSelector('input[aria-label="Open project or file"]', { timeout: 120000 });
  await (await page.$('input[aria-label="Open project or file"]')).uploadFile(fixture);
  await page.waitForFunction(async () => {
    const assets = (await import('/src/store/assetsStore.ts')).useAssetsStore.getState().assets;
    return assets['meshes/load-test.bin'] && Object.keys(assets).filter((path) => path.endsWith('.glb')).length === 15;
  }, { timeout: 240000 });
  await page.waitForFunction(() => document.body.innerText.includes('left_hip_pitch_joint'), { timeout: 120000 });
  const result = await page.evaluate(async () => {
    const workspace = (await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();
    const assets = (await import('/src/store/assetsStore.ts')).useAssetsStore.getState();
    const original = await (await fetch(assets.assets['meshes/load-test.bin'])).blob();
    const assetBytes = original.size;
    const { exportProjectWithWorker } = await import('/src/features/file-io/utils/projectExport.ts');
    const { importProjectWithWorker } = await import('/src/features/file-io/utils/projectImportWorkerBridge.ts');
    const saved = await exportProjectWithWorker({
      name: 'Large Vesper', lang: 'en', workspace: workspace.workspace, workspaceHistory: workspace.history,
      assets: { availableFiles: assets.availableFiles, assetUrls: assets.assets, allFileContents: assets.allFileContents,
        motorLibrary: assets.motorLibrary, selectedFileName: assets.selectedFile?.name ?? null },
    });
    const restored = await importProjectWithWorker(new File([saved.blob], 'large.originproj'), 'en');
    const restoredBlob = await (await fetch(restored.assets.assetUrls['meshes/load-test.bin'])).blob();
    const restoredBytes = restoredBlob.size;
    const sample = async (blob, start) => Array.from(new Uint8Array(await blob.slice(start, start + 4096).arrayBuffer()));
    const originalSamples = [await sample(original, 0), await sample(original, original.size - 4096)];
    const restoredSamples = [await sample(restoredBlob, 0), await sample(restoredBlob, restoredBlob.size - 4096)];
    const samplesMatch = JSON.stringify(originalSamples) === JSON.stringify(restoredSamples);
    Object.values(restored.assets.assetUrls).forEach(URL.revokeObjectURL);
    return { assetBytes, restoredBytes, archiveBytes: saved.blob.size, samplesMatch };
  });
  assert.equal(result.assetBytes, 105 * 1024 * 1024);
  assert.equal(result.restoredBytes, result.assetBytes);
  assert.ok(result.archiveBytes > 100 * 1024 * 1024);
  assert.equal(result.samplesMatch, true);
  assert.deepEqual(errors, []);
  console.log('Large project import/export/reopen passed:', result);
} finally {
  await browser.close();
}
