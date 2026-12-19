// Checks real settings persistence, appearance changes and local shader initialization.
import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';
const args = process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox', '--disable-dev-shm-usage'];
const browser = await puppeteer.launch({ headless: true, executablePath: process.env.ORIGIN_BROWSER_EXECUTABLE, args });
try {
  const page = await browser.newPage(), errors = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.setViewport({ width: 1360, height: 900 });
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', { waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForSelector('button[aria-label="Settings"]', { timeout: 120000 });
  await page.click('button[aria-label="Settings"]');
  await page.waitForSelector('select[aria-label="Interface style"]');
  const choose = async (style) => { await page.select('select[aria-label="Interface style"]', style); await page.waitForFunction((value) => document.documentElement.dataset.originStyle === value, {}, style); };
  await choose('linear');
  assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'dark');
  assert.equal(await page.$eval('.origin-glass-header', (el) => getComputedStyle(el).borderRadius), '0px');
  await choose('prism');
  await page.waitForFunction(() => document.querySelector('.origin-glass-header')?.dataset.opticalBackend === 'WebGL', { timeout: 30000 });
  await page.evaluate(() => { const button = [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'Light'); if (!button) throw new Error('Light theme control missing'); button.click(); });
  await page.waitForFunction(() => document.documentElement.dataset.theme === 'light');
  assert.equal(await page.$eval('.origin-glass-header', (el) => el.dataset.opticalBackend), 'WebGL');
  await choose('loom');
  await page.waitForFunction(() => ['WebGL 2', 'WebGPU'].includes(document.querySelector('.origin-glass-header')?.dataset.opticalBackend), { timeout: 45000 });
  console.log('Glassloom backend:', await page.$eval('.origin-glass-header', (el) => el.dataset.opticalBackend));
  await choose('liquid');
  await page.reload({ waitUntil: 'domcontentloaded', timeout: 120000 });
  await page.waitForFunction(() => document.documentElement.dataset.originStyle === 'liquid', { timeout: 30000 });
  await page.waitForFunction(() => [...document.querySelectorAll('button')].some((b) => b.textContent.trim() === 'ROBOTICS LAB'), { timeout: 120000 });
  await page.evaluate(() => [...document.querySelectorAll('button')].find((b) => b.textContent.trim() === 'ROBOTICS LAB').click());
  await page.waitForSelector('.origin-lab-tabs--liquid canvas', { timeout: 30000 });
  await page.waitForFunction(() => Number(getComputedStyle(document.querySelector('.origin-lab-tabs--liquid canvas')).opacity) > 0, { timeout: 30000 });
  await page.evaluate(() => [...document.querySelectorAll('.origin-lab-tabs button')].find((b) => b.textContent === 'tools').click());
  await page.waitForSelector('textarea[aria-label="Source code"]');
  await page.emulateMediaFeatures([{ name: 'prefers-reduced-motion', value: 'reduce' }]);
  try { await page.waitForFunction(() => !document.querySelector('.origin-lab-tabs--liquid canvas'), { timeout: 10000 }); } catch (e) { console.error('Reduced motion diagnostics', await page.evaluate(() => ({ reduce: matchMedia('(prefers-reduced-motion: reduce)').matches, combined: matchMedia('(prefers-reduced-motion: reduce), (prefers-reduced-transparency: reduce), (forced-colors: active)').matches, canvases: document.querySelectorAll('.origin-lab-tabs--liquid canvas').length }))); throw e; }
  assert.equal(await page.$eval('.origin-lab-tabs button[aria-pressed="true"]', (b) => b.textContent), 'tools');
  await page.setViewport({ width: 390, height: 844 });
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth), 'mobile document overflows');
  assert.deepEqual(errors, []);
  console.log('Appearance settings, persistence, Prism/Glassloom backends, liquid tabs, editor and mobile overflow passed.');
} finally { await browser.close(); }
