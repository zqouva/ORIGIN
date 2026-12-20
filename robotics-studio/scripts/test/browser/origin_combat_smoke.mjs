import puppeteer from 'puppeteer';
import assert from 'node:assert/strict';
import path from 'node:path';
const args = process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox'];
const browser = await puppeteer.launch({ headless:true, executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE, args });
try {
 const page = await browser.newPage(), errors = [];
 page.on('pageerror', error => errors.push(error.message)); page.on('console', msg => { if(msg.type()==='error') console.log('BROWSER:',msg.text()); });
 await page.setViewport({width:1360,height:900});
 await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/', {waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});
 await (await page.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve('../Unitree-G1-mode13.originproj'));
 await page.waitForFunction(()=>document.body.innerText.includes('left_elbow_joint'),{timeout:120000});
 await page.click('button[aria-label="Toolbox"]'); await page.waitForSelector('button[aria-label="Simulation"]'); await page.click('button[aria-label="Simulation"]');
 await page.waitForSelector('select[aria-label="Simulation scenario"]'); await page.select('select[aria-label="Simulation scenario"]','combat');
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Start simulation').click());
 await page.waitForFunction(()=>document.querySelector('.origin-lab [role=alert]')?.textContent.trim()||document.querySelector('.origin-robot-sim-view canvas'),{timeout:120000});
 assert.equal(await page.$eval('.origin-lab [role=alert]',e=>e.textContent).catch(()=>null),null);
 await page.waitForFunction(()=>[...document.querySelectorAll('.origin-lab p')].some(e=>e.textContent.includes('no contact')||e.textContent.includes('· contact')),{timeout:60000});
 await page.screenshot({path:'/tmp/origin-combat.png'});
 await page.select('select[aria-label="Controller method"]','dial');
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls label')].find(e=>e.textContent.includes('Sampling controller')).querySelector('input').click());
 try { await page.waitForFunction(()=>{const t=document.querySelector('.origin-controller-status')?.textContent; return t && t !== 'Starting controller…';},{timeout:45000}); } catch (error) { console.log('Controller diagnostic:',await page.evaluate(()=>({status:document.querySelector('.origin-controller-status')?.textContent, text:document.querySelector('.origin-lab')?.textContent.slice(0,800)})),errors); throw error; }
 const status = await page.$eval('.origin-controller-status', e=>e.textContent); console.log('Controller status:',status); assert.ok(status.includes('Rollout cost'));
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls label')].find(e=>e.textContent.includes('Sampling controller')).querySelector('input').click());
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Reset').click());
 await page.waitForFunction(()=>!document.querySelector('select[aria-label="Simulation scenario"]').disabled && [...document.querySelectorAll('.origin-sim-controls button')].some(b=>b.textContent.trim()==='Run simulation'),{timeout:120000});
 await page.select('select[aria-label="Simulation scenario"]','ground');
 await page.waitForFunction(()=>[...document.querySelectorAll('.origin-sim-controls button')].some(b=>b.textContent.trim()==='Start simulation'),{timeout:30000});
 assert.deepEqual(errors, []); console.log('Combat start, contact display, DIAL reverse worker, reset, and scenario switching passed.');
} finally { await browser.close(); }
