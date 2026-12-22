import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';

const browser = await puppeteer.launch({headless:true, executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE, args:process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox','--disable-dev-shm-usage']});
try {
  const page = await browser.newPage(), errors = [], dialogs = [];
  page.on('pageerror', error => errors.push(error.message));
  page.on('dialog', async dialog => {
    dialogs.push(dialog.message());
    if (dialog.type() === 'prompt') await dialog.accept('src/program.cpp');
    else if (dialogs.filter(message => message.includes('not attached or saved')).length === 1) await dialog.dismiss();
    else await dialog.accept();
  });
  await page.setViewport({width:1360,height:900});
  await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', {waitUntil:'domcontentloaded',timeout:120000});
  await page.waitForSelector('.origin-hierarchy-tabs', {timeout:120000});
  await page.click('.origin-hierarchy-tabs button:nth-child(3)');
  await page.waitForSelector('.origin-code-layout', {timeout:120000});
  const clickText = text => page.evaluate(label => {const button = [...document.querySelectorAll('button')].find(item => item.textContent.trim() === label); if (!button) throw Error(`Missing ${label}`); button.click();}, text);
  await clickText('Plain editor');
  await clickText('Search');
  await page.type('[aria-label="Search project files"]', 'sample_checksum');
  await page.waitForFunction(() => document.querySelectorAll('.origin-code-search li button').length >= 2);
  await page.evaluate(() => [...document.querySelectorAll('.origin-code-search li button')].find(button => button.textContent.includes('src/report.cpp')).click());
  await page.waitForFunction(() => document.querySelector('.origin-code-editor header strong')?.textContent === 'src/report.cpp');
  await page.type('[aria-label="Replace project text"]', 'replacement_checksum');
  await clickText('Replace all');
  await page.waitForFunction(() => document.querySelector('textarea[aria-label="Source code"]')?.value.includes('replacement_checksum'));
  await page.evaluate(() => { document.querySelector('.origin-lab-content').scrollTop = document.querySelector('.origin-lab-content').scrollHeight; });
  await clickText('Rename file');
  await page.waitForFunction(() => document.querySelector('.origin-code-editor header strong')?.textContent === 'src/program.cpp');
  await page.click('[aria-label="Close code workspace"]');
  assert.ok(await page.$('.origin-code-layout'), 'canceling the warning must keep the workspace open');
  await page.click('[aria-label="Close code workspace"]');
  await page.waitForFunction(() => !document.querySelector('.origin-code-layout'));
  assert.equal(dialogs.filter(message => message.includes('not attached or saved')).length, 2);
  assert.deepEqual(errors, []);
  console.log('Local project search, replace, navigation, rename and unsaved-work protection passed.');
} finally { await browser.close(); }
