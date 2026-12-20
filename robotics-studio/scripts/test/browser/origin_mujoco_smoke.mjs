// Load the real G1 project into the MuJoCo WASM preview and observe time/contact.
import puppeteer from 'puppeteer';import assert from 'node:assert/strict';import path from 'node:path';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS?JSON.parse(process.env.ORIGIN_BROWSER_ARGS):['--no-sandbox']});
try {
 const page=await browser.newPage(), errors=[];page.on('pageerror',e=>errors.push(e.message));page.on('console',m=>{if(m.type()==='error') console.log('BROWSER:',m.text());});
 await page.setViewport({width:1360,height:900});await page.goto(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});
 await (await page.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve('../Unitree-G1-mode13.originproj'));
 await page.waitForFunction(()=>document.body.innerText.includes('left_elbow_joint'),{timeout:120000});
 await page.click('button[aria-label="Toolbox"]');await page.waitForSelector('button[aria-label="Simulation"]');await page.click('button[aria-label="Simulation"]');
 await page.waitForSelector('select[aria-label="Physics engine"]');await page.select('select[aria-label="Physics engine"]','mujoco');
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Start MuJoCo').click());
 await page.waitForFunction(()=>document.querySelector('.origin-lab [role=alert]')?.textContent.trim()||document.querySelector('[aria-label="MuJoCo robot preview"] canvas'),{timeout:120000});
 const error=await page.$eval('.origin-lab [role=alert]',e=>e.textContent).catch(()=>null);assert.equal(error,null);
 await page.waitForFunction(()=>[...document.querySelectorAll('.origin-lab p')].some(e=>{const m=e.textContent.match(/Time ([\d.]+) s/);return m && Number(m[1])>=0.1;}),{timeout:60000});
 await page.screenshot({path:'/tmp/origin-mujoco-g1.png'});
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls label')].find(e=>e.textContent.includes('DIAL')).querySelector('input').click());
 await page.waitForFunction(()=>{const t=document.querySelector('.origin-controller-status')?.textContent; return t && t!=='Starting MuJoCo DIAL…';},{timeout:120000});
 const controller=await page.$eval('.origin-controller-status',e=>e.textContent);console.log('Controller:',controller);assert.ok(controller.includes('MuJoCo rollout cost'));
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls label')].find(e=>e.textContent.includes('DIAL')).querySelector('input').click());
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Pause').click());
 await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Reset').click());
 await page.waitForFunction(()=>[...document.querySelectorAll('.origin-sim-controls button')].some(b=>b.textContent.trim()==='Pause'),{timeout:120000});
 assert.deepEqual(errors,[]);console.log('G1 MJCF generation, MuJoCo WASM simulation, torque DIAL worker, rendering and pause passed.');
}finally{await browser.close();}
