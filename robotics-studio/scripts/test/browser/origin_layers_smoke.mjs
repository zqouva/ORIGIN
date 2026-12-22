// Exercise layer assignments and archive round-trip on the real Vesper project in Vite dev mode.
import puppeteer from 'puppeteer';
import assert from 'node:assert/strict';
import path from 'node:path';

const browser = await puppeteer.launch({ headless: true, executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE,
  args: process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'] });
try {
  const page = await browser.newPage(), errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.setViewport({ width: 1360, height: 900 });
  const url = new URL(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/');
  url.searchParams.set('regressionDebug', '1');
  await page.goto(url.href, { waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForSelector('input[aria-label="Open project or file"]', { timeout: 120000 });
  await (await page.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve(process.env.ORIGIN_VESPER_PROJECT || '../Vesper-GLB-Performance.originproj'));
  await page.waitForFunction(async () => {
    const robot = (await import('/src/shared/debug/regressionState.ts')).regressionDebugState.primaryRuntimeRobot;
    let count = 0; robot?.traverse((mesh) => { if (mesh.isMesh && mesh.geometry?.boundsTree) count++; });
    return count >= 15;
  }, { timeout: 180000 });
  await page.click('.origin-hierarchy-tabs button:nth-child(2)');
  await page.waitForSelector('[aria-label="Visual layers"]');
  await page.evaluate(() => [...document.querySelectorAll('.origin-layer-panel button')].find((button) => button.textContent.trim() === 'Add shell template').click());
  const groupId = await page.$eval('.origin-layer-panel label select', (select) => select.options[1].value);
  await page.select('.origin-layer-panel label select', groupId);
  await page.evaluate(() => [...document.querySelectorAll('.origin-layer-group')[0].querySelectorAll('.origin-layer-group-tools button')].find((button) => button.textContent === 'Hide').click());
  const ref = await page.evaluate(async () => JSON.parse((await import('/src/store/assetsStore.ts')).useAssetsStore.getState().allFileContents['origin/layers.json']).groups[0].members[0]);
  await page.waitForFunction(async (target) => {
    const robot = (await import('/src/shared/debug/regressionState.ts')).regressionDebugState.primaryRuntimeRobot;
    let found = false, visible = false;
    robot?.traverse((mesh) => { if (mesh.isMesh && mesh.userData?.isVisualMesh && mesh.userData?.parentLinkName === target.linkId) { found = true; visible ||= mesh.visible; } });
    return found && !visible;
  }, { timeout: 30000 }, ref);
  const roundtrip = await page.evaluate(async () => {
    const workspace = (await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();
    const assets = (await import('/src/store/assetsStore.ts')).useAssetsStore.getState();
    const { exportProject } = await import('/src/features/file-io/utils/projectExport.ts');
    const { importProject } = await import('/src/features/file-io/utils/projectImport.ts');
    const saved = await exportProject({ name: 'Layer test', lang: 'en', workspace: workspace.workspace, workspaceHistory: workspace.history,
      assets: { availableFiles: assets.availableFiles, assetUrls: assets.assets, allFileContents: assets.allFileContents, motorLibrary: assets.motorLibrary, selectedFileName: assets.selectedFile?.name ?? null } });
    const result = await importProject(saved.blob);
    const groups = JSON.parse(result.assets.allFileContents['origin/layers.json']).groups;
    const member = groups[0].members[0];
    return { count: groups.length, hidden: result.workspace.components[member.componentId].robot.links[member.linkId].visual.visible };
  });
  assert.deepEqual(roundtrip, { count: 2, hidden: false });
  await page.evaluate(() => [...document.querySelectorAll('.origin-layer-group')[0].querySelectorAll('.origin-layer-group-tools button')].find((button) => button.textContent === 'Show').click());
  const shown = await page.evaluate(async (member) => (await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState().workspace.components[member.componentId].robot.links[member.linkId].visual.visible, ref);
  assert.equal(shown, true);
  assert.deepEqual(errors, []);
  console.log('Vesper layer assignment, hide/show and save/reopen passed.');
} finally { await browser.close(); }
