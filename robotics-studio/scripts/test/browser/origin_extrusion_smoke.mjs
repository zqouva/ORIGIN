import puppeteer from 'puppeteer';
import path from 'node:path';
import assert from 'node:assert/strict';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox','--disable-dev-shm-usage']});
try{
 const p=await browser.newPage(), errors=[];p.on('pageerror',e=>errors.push(e.message));p.on('console',m=>{if(m.type()==='error')console.log('console',m.text())});
 await p.setViewport({width:1360,height:900});const url=new URL(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/');url.searchParams.set('regressionDebug','1');await p.goto(url.href,{waitUntil:'domcontentloaded',timeout:120000});
 await p.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});await (await p.$('input[aria-label="Open project or file"]')).uploadFile(path.resolve(process.env.ORIGIN_VESPER_PROJECT||'../Vesper-GLB-Performance.originproj'));
 await p.waitForFunction(async()=>{const a=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState();return !!a.assets['meshes/vesper_torso.glb']},{timeout:180000});
 await p.click('button[aria-label="Toolbox"]');await p.click('button[aria-label="Mesh pairing"]');await p.waitForSelector('[aria-label="Mesh pairing"]');
 await p.select('select[aria-label="GLB asset"]','meshes/vesper_torso.glb');
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent.trim()==='Inspect parts').click());
 await p.waitForSelector('select[aria-label="Rigid mesh part"]',{timeout:90000});
 await p.evaluate(()=>document.querySelector('.origin-rig-panel details summary').click());
 await p.waitForSelector('[aria-label="Mesh editing preview"] canvas',{timeout:30000});
 await p.$eval('[aria-label="Mesh editing preview"]',e=>e.scrollIntoView({block:'center'}));
 let b=await p.$eval('[aria-label="Mesh editing preview"] canvas',e=>{const b=e.getBoundingClientRect();return{x:b.x,y:b.y,w:b.width,h:b.height}});console.log('preview',b);
 for (let i=0;i<9;i++) { await p.mouse.click(b.x+b.w*(.35+.15*(i%3)),b.y+b.h*(.35+.15*Math.floor(i/3))); if(await p.$eval('.origin-rig-panel',e=>/\b[1-9]\d* faces selected/.test(e.innerText)))break; }
 const selected=await p.$eval('.origin-rig-panel',e=>e.innerText.match(/(\d+) faces selected/)?.[0]);console.log('selected',selected);assert.ok(selected&&!selected.startsWith('0'));
 const countFaces=()=>p.$eval('.origin-rig-panel',e=>Number(e.innerText.match(/(\d+) faces selected/)?.[1]));
 const beforeGrow=await countFaces();
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Grow selection').click());
 const afterGrow=await countFaces();assert.ok(afterGrow>=beforeGrow);console.log('selection grown',beforeGrow,afterGrow);
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Shrink selection').click());
 const afterShrink=await countFaces();assert.ok(afterShrink>0&&afterShrink<=afterGrow);console.log('selection shrunk',afterShrink);
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Extrude selected faces').click());
 const extrusionStatus=await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent);console.log('extrusion',extrusionStatus);
 assert.match(extrusionStatus,/Extruded selected faces/);
 await p.select('select[aria-label="Pair target link"]','torso');
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Replace matching visual with edited parts').click());
 await p.waitForFunction(()=>/Applied 1 visual parts|Could not|locked|changed during export|cannot be replaced/i.test(document.querySelector('.origin-rig-panel [role=status]')?.textContent||''),{timeout:180000});
 assert.match(await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent),/Applied 1 visual parts/);
 const info=await p.evaluate(async()=>{
   const w=(await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();const a=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState();
   const {GLTFLoader}=await import('/node_modules/three/examples/jsm/loaders/GLTFLoader.js');
   const visual=w.workspace.components.vesper.robot.links.torso.visual;
   const model=await new GLTFLoader().parseAsync(await (await fetch(a.assets[visual.meshPath])).arrayBuffer(),'');
   let triangles=0,uvs=0,mapped=0;model.scene.traverse(m=>{if(m.isMesh){triangles+=(m.geometry.index?.count??m.geometry.attributes.position.count)/3;uvs+=m.geometry.attributes.uv?1:0;mapped+=m.material?.map?1:0}});
   const {exportProject}=await import('/src/features/file-io/utils/projectExport.ts');const {importProject}=await import('/src/features/file-io/utils/projectImport.ts');
   const out=await exportProject({name:'Extrusion test',lang:'en',workspace:w.workspace,workspaceHistory:w.history,assets:{availableFiles:a.availableFiles,assetUrls:a.assets,allFileContents:a.allFileContents,motorLibrary:a.motorLibrary,selectedFileName:a.selectedFile?.name??null}});
   const saved=await importProject(out.blob);return {triangles,uvs,mapped,path:visual.meshPath,savedPath:saved.workspace.components.vesper.robot.links.torso.visual.meshPath,asset:!!saved.assets.assetUrls[visual.meshPath]};
 });
 console.log('extruded export',info);assert.ok(info.triangles>60863);assert.ok(info.uvs&&info.mapped);assert.equal(info.path,info.savedPath);assert.ok(info.asset);assert.deepEqual(errors,[]);
 console.log('extrusion smoke passed');
} finally { await browser.close(); }
