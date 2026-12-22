// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: live browser smoke test for multi-file coding projects
// @purpose: exercise real workers, imports, project persistence and cancellation
// @timestamp: 2026-12-06
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import puppeteer from 'puppeteer';
const url = process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/';
const executablePath = process.env.ORIGIN_BROWSER_EXECUTABLE;
const args = process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'];
const downloadDir = await mkdtemp(path.join(tmpdir(), 'origin-project-'));
const browser = await puppeteer.launch({ headless: true, executablePath, args });
try {
  const page = await browser.newPage(); const errors = [];
  page.on('pageerror', (error) => errors.push(error.message)); page.on('dialog', dialog => dialog.accept());
  await page.setViewport({ width: 1360, height: 900 });
  const session = await page.createCDPSession(); await session.send('Page.setDownloadBehavior', { behavior: 'allow', downloadPath: downloadDir });
  await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 120000 });
  const waitButton = async (text) => page.waitForFunction((label) => [...document.querySelectorAll('button')].some((button) => button.textContent.trim() === label), { timeout: 120000 }, text);
  const click = async (text) => page.evaluate((label) => { const button = [...document.querySelectorAll('button')].find((item) => item.textContent.trim() === label); if (!button) throw new Error(`Missing button ${label}`); button.click(); }, text);
  const setText = async (selector, value) => { await page.click(selector); await page.keyboard.down('Control'); await page.keyboard.press('A'); await page.keyboard.up('Control'); await page.keyboard.type(value); };
  const waitOutput = async (value, timeout = 90000) => { try { await page.waitForFunction((text) => [...document.querySelectorAll('pre')].some((element) => element.textContent.includes(text)), { timeout }, value); } catch (error) { console.error('Expected', value, 'output:', await page.$$eval('pre', (nodes) => nodes.map((node) => node.textContent)), 'page errors:', errors); throw error; } };
  await page.waitForSelector('button[aria-label="Toolbox"]', {timeout:120000}); await page.click('button[aria-label="Toolbox"]'); await page.click('button[aria-label="Code"]'); await waitButton('Plain editor'); await click('Plain editor');
  console.log('Compile Unitree starter'); await click('Run project'); await waitOutput('Unitree sample checksum: 24929');
  console.log('Build .wasm'); await click('Build & download .wasm'); await waitOutput('Compiled WASI WebAssembly.');
  let wasm; for (let i = 0; i < 60; i++) { try { wasm = await readFile(path.join(downloadDir, 'program.wasm')); break; } catch { await new Promise((r) => setTimeout(r, 100)); } } assert.ok(wasm, 'Wasm download missing'); assert.equal(WebAssembly.validate(wasm), true);
  console.log('Save and reopen'); await click('Save code project');
  await page.waitForFunction(() => performance.getEntriesByType('resource').length > 0);
  const savedPath = path.join(downloadDir, 'project.origincode');
  let saved; for (let i = 0; i < 40; i++) { try { saved = JSON.parse(await readFile(savedPath, 'utf8')); break; } catch { await new Promise((r) => setTimeout(r, 100)); } }
  assert.ok(saved && saved.files.length === 5 && saved.files.some((f) => f.path === 'vendor/unitree/LICENSE'));
  await page.select('select[aria-label="Project file"]', 'src/report.cpp');
  await setText('textarea[aria-label="Source code"]', '#include "report.h"\nunsigned sample_checksum() { return 77; }');
  await click('Run project'); await waitOutput('Unitree sample checksum: 77');
  await (await page.$('input[aria-label="Open code project"]')).uploadFile(savedPath); await waitOutput('Project opened.');
  await page.select('select[aria-label="Project file"]', 'src/report.cpp');
  assert.match(await page.$eval('textarea[aria-label="Source code"]', (el) => el.value), /crc16_core/);
  console.log('Run C'); await page.select('select[aria-label="Programming language"]', 'c'); await click('Run project'); await waitOutput('value: 42');
  console.log('Run Python'); await page.select('select[aria-label="Programming language"]', 'python'); await click('Run project'); await waitOutput('value: 42');
  console.log('Run Rust'); await page.select('select[aria-label="Programming language"]', 'rust'); await click('Run project'); await waitOutput('value: 42', 70000);
  console.log('Run WAT'); await page.select('select[aria-label="Programming language"]', 'wat'); await click('Run project'); await waitOutput('main returned: 42');
  await setText('textarea[aria-label="Source code"]', '(module (func (export "main") (loop br 0)))');
  await click('Run project'); await new Promise((resolve) => setTimeout(resolve, 500)); await click('Stop'); await waitOutput('Stopped.');
  await page.setViewport({ width: 390, height: 844 }); const widths = await page.evaluate(() => ({ page: document.documentElement.scrollWidth, screen: window.innerWidth }));
  assert.ok(widths.page <= widths.screen, `Mobile page overflows: ${JSON.stringify(widths)}`);
  assert.deepEqual(errors, []); console.log('Browser smoke passed: multi-file C/C++/Python/Rust, Unitree header, WASI build, project save/open, WAT and cancellation.');
} finally { await browser.close(); await rm(downloadDir, { recursive: true, force: true }); }
