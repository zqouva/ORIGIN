// End-to-end: GLB import, choose a rigid part, pair to an existing link, and
// confirm the project archive keeps the extracted asset and visual reference.
import puppeteer from 'puppeteer';
import assert from 'node:assert/strict';
import path from 'node:path';
import {writeFile} from 'node:fs/promises';
const browser=await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS?JSON.parse(process.env.ORIGIN_BROWSER_ARGS):['--no-sandbox','--disable-dev-shm-usage']});
try {
 const page=await browser.newPage(), errors=[]; page.on('pageerror',e=>errors.push(e.message));page.on('dialog',d=>d.accept());
 await page.setViewport({width:1360,height:900});await page.goto(process.env.ORIGIN_STUDIO_URL||'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('input[aria-label="Open project or file"]',{timeout:120000});
 const fixture=await page.evaluate(async()=>{
  const T=await import('/node_modules/three/build/three.module.js');const {GLTFExporter}=await import('/node_modules/three/examples/jsm/exporters/GLTFExporter.js');
  const root=new T.Group(),parent=new T.Group();parent.position.set(1,2,3);parent.rotation.z=.5;root.add(parent);
  const canvas=document.createElement('canvas');canvas.width=2;canvas.height=2;const ctx=canvas.getContext('2d');ctx.fillStyle='#ff0000';ctx.fillRect(0,0,2,2);const texture=new T.CanvasTexture(canvas);const a=new T.Mesh(new T.BoxGeometry(.1,.2,.3),new T.MeshStandardMaterial({color:0xff0000,map:texture}));a.name='left_plate';parent.add(a);
  const b=new T.Mesh(new T.BoxGeometry(.2,.3,.4),new T.MeshStandardMaterial({color:0x0088ff}));b.name='right_plate';b.position.x=-.4;root.add(b);
  const binary=await new GLTFExporter().parseAsync(root,{binary:true});return Array.from(new Uint8Array(binary));
 });
 await writeFile('/tmp/origin-pair-fixture.glb',Buffer.from(fixture));
 const input=await page.$('input[aria-label="Open project or file"]');
 await input.uploadFile(path.resolve('../Vesper-Original-Rebuild.originproj'));
 await page.waitForFunction(()=>document.body.innerText.includes('left_hip_pitch_joint'),{timeout:120000});
 await page.waitForFunction(()=>!document.body.innerText.includes('Loading robot...'),{timeout:120000});
 await (await page.$('input[aria-label="Open project or file"]')).uploadFile('/tmp/origin-pair-fixture.glb');
 await page.waitForFunction(async()=>Object.keys((await import('/src/store/assetsStore.ts')).useAssetsStore.getState().assets).some(k=>k.endsWith('origin-pair-fixture.glb')),{timeout:120000});
 await page.click('button[aria-label="Toolbox"]');await page.click('button[aria-label="Mesh pairing"]');
 await page.waitForSelector('[aria-label="Mesh pairing"]');
 const source=await page.$$eval('select[aria-label="GLB asset"] option',os=>os.map(o=>o.value).find(v=>v.endsWith('origin-pair-fixture.glb')));assert.ok(source);
 await page.select('select[aria-label="GLB asset"]',source);
 await page.evaluate(()=>[...document.querySelectorAll('[aria-label="Mesh pairing"] button')].find(b=>b.textContent.trim()==='Inspect parts').click());
 await page.waitForSelector('select[aria-label="Rigid mesh part"]',{timeout:30000});
 const names=await page.$$eval('select[aria-label="Rigid mesh part"] option',os=>os.map(o=>o.textContent));assert.equal(names.length,2);assert.ok(names.some(n=>n.includes('left_plate')));
 // React controls need the native setter so the value tracker observes the change.
 await page.focus('input[aria-label="Cut coordinate"]'); await page.keyboard.down('Control'); await page.keyboard.press('A'); await page.keyboard.up('Control'); await page.keyboard.type('1');
 await page.evaluate(()=>[...document.querySelectorAll('[aria-label="Mesh pairing"] button')].find(b=>b.textContent.trim()==='Split selected part').click());
 await page.waitForFunction(()=>document.querySelector('[aria-label="Mesh pairing"] [role="status"]')?.textContent.includes('Split into two'),{timeout:60000});
 assert.equal((await page.$$eval('select[aria-label="Rigid mesh part"] option',os=>os.length)),3);
 const target=await page.$$eval('select[aria-label="Pair target link"] option',os=>os.find(o=>o.textContent==='left_forearm')?.value);assert.ok(target);
 await page.select('select[aria-label="Pair target link"]',target);
 await page.evaluate(()=>[...document.querySelectorAll('[aria-label="Mesh pairing"] button')].find(b=>b.textContent.trim()==='Add part to link').click());
 await page.waitForFunction(()=>document.querySelector('[aria-label="Mesh pairing"] [role="status"]')?.textContent.includes('Paired'),{timeout:60000});
 const result=await page.evaluate(async()=>{
  const workspace=(await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();const comp=workspace.workspace.components[workspace.activeComponentId];
  const body=comp.robot.links.left_forearm.visualBodies.at(-1);const assets=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState().assets;const response=await fetch(assets[body.meshPath]);
  const bytes=await response.arrayBuffer();const T=await import('/node_modules/three/build/three.module.js');const {GLTFLoader}=await import('/node_modules/three/examples/jsm/loaders/GLTFLoader.js');
  const gltf=await new GLTFLoader().parseAsync(bytes,'');let mesh;gltf.scene.traverse(o=>{if(o.isMesh)mesh=o;});
  const {computeLinkWorldMatrices}=await import('/src/core/robot/kinematics.ts');const world=computeLinkWorldMatrices(comp.robot).left_forearm;
  const center=new T.Box3().setFromObject(gltf.scene).getCenter(new T.Vector3()).applyMatrix4(world);
  return {path:body.meshPath,bytes:bytes.byteLength,source:body.type,meshCount:comp.robot.links.left_forearm.visualBodies.length,center:center.toArray(),textured:!!mesh?.material?.map};
 });
 assert.match(result.path,/^meshes\/rigged\/.+\.glb$/);assert.ok(result.bytes>100);assert.equal(result.source,'mesh');assert.equal(result.textured,true);assert.ok(result.center[0]<1 && result.center[0]>.8);assert.ok(Math.abs(result.center[1]+3)<1e-4);assert.ok(Math.abs(result.center[2]-2)<.2);
 const roundTrip=await page.evaluate(async meshPath=>{
  const w=(await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();
  const a=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState();
  const {exportProject}=await import('/src/features/file-io/utils/projectExport.ts');
  const {importProject}=await import('/src/features/file-io/utils/projectImport.ts');
  const saved=await exportProject({name:'pair-test',lang:'en',workspace:w.workspace,workspaceHistory:w.history,assets:{availableFiles:a.availableFiles,assetUrls:a.assets,allFileContents:a.allFileContents,motorLibrary:a.motorLibrary,selectedFileName:a.selectedFile?.name??null}});
  const restored=await importProject(saved.blob);const comp=restored.workspace.components[w.activeComponentId];
  const found=(comp.robot.links.left_forearm.visualBodies??[]).some(v=>v.meshPath===meshPath);
  const assetUrl=restored.assets.assetUrls[meshPath];return {found,asset:!!assetUrl,bytes:assetUrl?(await (await fetch(assetUrl)).arrayBuffer()).byteLength:0,warnings:saved.warnings};
 },result.path);
 assert.equal(roundTrip.found,true);assert.equal(roundTrip.asset,true);assert.ok(roundTrip.bytes>100);
 const conversion=await page.evaluate(async meshPath=>{
  const w=(await import('/src/store/workspaceStore.ts')).useWorkspaceStore.getState();
  const original=w.workspace.components[w.activeComponentId].robot;
  const link=structuredClone(original.links.left_forearm);link.visual=link.visualBodies.at(-1);link.visualBodies=[];link.visual.origin.xyz={x:.1,y:.2,z:.3};link.visual.origin.rpy={r:0,p:0,y:.3};link.visual.dimensions={x:2,y:2,z:2};
  const robot={...original,links:{[link.id]:link},joints:{},rootLinkId:link.id};
  const assets=(await import('/src/store/assetsStore.ts')).useAssetsStore.getState().assets;
  const {buildMujocoProject}=await import('/src/origin/lab/mujoco/projectModel.ts');
  const {loadMujocoRuntime}=await import('/src/origin/lab/mujoco/runtime.ts');
  const {MujocoPhysics}=await import('/src/origin/lab/mujoco/physics.ts');
  const packed=await buildMujocoProject(robot,assets); const sim=MujocoPhysics.create(await loadMujocoRuntime(),packed.xml,packed.assets);
  sim.step(undefined,10);const output={warnings:packed.warnings,time:sim.data.time,paths:packed.assets.map(a=>a.path),visuals:packed.visuals};sim.close();return output;
 },result.path);
 assert.ok(conversion.time>0);assert.ok(conversion.paths.some(p=>p.endsWith('.glb.stl')));assert.ok(conversion.warnings.some(w=>w.includes('convex')));assert.equal(conversion.visuals.length,1);assert.deepEqual(conversion.visuals[0].pos,[.1,.2,.3]);assert.deepEqual(conversion.visuals[0].scale,[2,2,2]);assert.ok(Math.abs(conversion.visuals[0].quat[0]-Math.cos(.15))<1e-6);
 assert.deepEqual(errors,[]);console.log('GLB split, textured part pairing, save/reopen and MuJoCo conversion passed',result);await page.close();
} finally {await browser.close();}
