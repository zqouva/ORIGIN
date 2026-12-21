// Test the rebuilt Vesper project through the real import and MuJoCo UI.
import puppeteer from 'puppeteer';import assert from 'node:assert/strict';import path from 'node:path';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS?JSON.parse(process.env.ORIGIN_BROWSER_ARGS):['--no-sandbox','--disable-dev-shm-usage']});
try{
 for(const variant of ['GLB-Articulated']){
  const page=await browser.newPage(),errors=[];page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>d.accept());
  page.on('console',async m=>{if(m.type()==='error')console.log(variant,'browser error',m.text(),await Promise.all(m.args().map(a=>a.evaluate(x=>x instanceof Error ? {message:x.message,stack:x.stack}:x).catch(()=>null))));});
  await page.setViewport({width:1360,height:900});await page.goto(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
  await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});
  await (await page.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve(`../Vesper-${variant}.originproj`));
  await page.waitForFunction(()=>document.body.innerText.includes('left_hip_pitch_joint'),{timeout:120000}).catch(async e=>{console.log((await page.evaluate(()=>document.body.innerText)).slice(-3000));throw e;});
  await page.waitForFunction(()=>!document.body.innerText.includes('Loading robot...'),{timeout:120000});await new Promise(r=>setTimeout(r,25000));await page.mouse.move(700,450);await page.mouse.wheel({deltaY:1000});await new Promise(r=>setTimeout(r,1500));await page.screenshot({path:`/tmp/vesper-glb-${variant.toLowerCase()}.png`});
  const reopened=await page.evaluate(async()=>{
   const w=(await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();const a=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState();
   const {exportProject}=await import('/src/features/file-io/utils/projectExport.ts'),{importProject}=await import('/src/features/file-io/utils/projectImport.ts');
   const saved=await exportProject({name:'Vesper round trip',lang:'en',workspace:w.workspace,workspaceHistory:w.history,assets:{availableFiles:a.availableFiles,assetUrls:a.assets,allFileContents:a.allFileContents,motorLibrary:a.motorLibrary,selectedFileName:a.selectedFile?.name??null}});
   const result=await importProject(saved.blob);const robot=result.workspace.components.vesper.robot;
   return {joints:Object.keys(robot.joints).length,meshes:Object.keys(result.assets.assetUrls).filter(p=>p.endsWith('.glb')).length,animation:!!result.assets.allFileContents['origin/animation.json']};
  });assert.deepEqual(reopened,{joints:31,meshes:15,animation:true});
  await page.click('button[aria-label="Toolbox"]');await page.click('button[aria-label="Animation"]');
  await page.waitForSelector('[aria-label="Animation editor"]');assert.equal(await page.$$eval('.origin-animation-frames > span',x=>x.length),3);
  await page.evaluate(()=>[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='1.00s').click());
  await page.waitForFunction(async()=> (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose?.left_elbow_joint===.45 && (await import('/src/origin/animation/animationPreview.ts')).useAnimationPreview.getState().pose?.left_knee_joint===.25);
  await new Promise(r=>setTimeout(r,1500)); await page.screenshot({path:`/tmp/vesper-glb-${variant.toLowerCase()}-pose.png`});
  await page.evaluate(()=>[...document.querySelectorAll('button')].find(e=>e.textContent.trim()==='Reset preview').click());
  await page.click('button[aria-label="Toolbox"]');await page.click('button[aria-label="Simulation"]');await page.waitForSelector('select[aria-label="Physics engine"]');await page.select('select[aria-label="Physics engine"]','mujoco');
  await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Start MuJoCo').click());
  await page.waitForFunction(()=>document.querySelector('.origin-lab [role=alert]')?.textContent.trim()||document.querySelector('[aria-label="MuJoCo robot preview"] canvas'),{timeout:120000});
  assert.equal(await page.$eval('.origin-sim-controls input[type=checkbox]',el=>el.checked),true);
  const error=await page.$eval('.origin-lab [role=alert]',e=>e.textContent).catch(()=>null);assert.equal(error,null);
  await page.waitForFunction(()=>[...document.querySelectorAll('.origin-lab p')].some(e=>{const m=e.textContent.match(/Time ([\d.]+) s/);return m&&+m[1]>=.10;}),{timeout:60000});
  await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Pause').click());
  await page.waitForFunction(()=>Number(document.querySelector('[aria-label="MuJoCo robot preview"]')?.dataset.glbVisuals)===15,{timeout:180000});
  await page.screenshot({path:`/tmp/vesper-glb-${variant.toLowerCase()}-mujoco.png`});
  await page.evaluate(()=>[...document.querySelectorAll('.origin-sim-controls button')].find(b=>b.textContent.trim()==='Run simulation').click());
  await page.waitForFunction(()=>[...document.querySelectorAll('.origin-lab p')].some(e=>{const m=e.textContent.match(/Time ([\d.]+) s/);return m&&+m[1]>=2;}),{timeout:120000});
  assert.equal(await page.$eval('.origin-lab [role=alert]',e=>e.textContent).catch(()=>null),null);
  assert.deepEqual(errors,[]);console.log(variant,'import, animation frames, MuJoCo render and stepping passed');await page.close();
 }
}finally{await browser.close();}
