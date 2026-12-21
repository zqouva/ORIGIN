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
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Smooth subdivide whole part').click());
 const first=await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent);console.log('smooth subdivision',first);assert.match(first,/Smoothly subdivided/);
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Undo last edit').click());
 assert.match(await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent),/Last face edit undone/);
 await p.evaluate(()=>[...document.querySelectorAll('.origin-rig-panel button')].find(x=>x.textContent==='Subdivide whole part').click());
 const second=await p.$eval('.origin-rig-panel [role=status]',e=>e.textContent);console.log('linear subdivision',second);assert.match(second,/Linearly subdivided/);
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
   const out=await exportProject({name:'Subdivision test',lang:'en',workspace:w.workspace,workspaceHistory:w.history,assets:{availableFiles:a.availableFiles,assetUrls:a.assets,allFileContents:a.allFileContents,motorLibrary:a.motorLibrary,selectedFileName:a.selectedFile?.name??null}});
   const saved=await importProject(out.blob);return {triangles,uvs,mapped,path:visual.meshPath,savedPath:saved.workspace.components.vesper.robot.links.torso.visual.meshPath,asset:!!saved.assets.assetUrls[visual.meshPath]};
 });
 console.log('subdivided export',info);assert.equal(info.triangles,60863*6);assert.ok(info.uvs&&info.mapped);assert.equal(info.path,info.savedPath);assert.ok(info.asset);assert.deepEqual(errors,[]);
 console.log('subdivision smoke passed');
} finally { await browser.close(); }
