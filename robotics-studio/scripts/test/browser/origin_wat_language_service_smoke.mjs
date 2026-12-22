import assert from 'node:assert/strict';
import puppeteer from 'puppeteer';
const browser = await puppeteer.launch({headless:true,executablePath:process.env.ORIGIN_BROWSER_EXECUTABLE,args:process.env.ORIGIN_BROWSER_ARGS ? JSON.parse(process.env.ORIGIN_BROWSER_ARGS) : ['--no-sandbox','--disable-dev-shm-usage']});
try {
 const page=await browser.newPage(), errors=[]; page.on('pageerror',e=>errors.push(e.message)); page.on('dialog',d=>d.accept());
 await page.setViewport({width:1360,height:900}); await page.goto(process.env.ORIGIN_STUDIO_URL || 'http://127.0.0.1:3000/',{waitUntil:'domcontentloaded',timeout:120000});
 await page.waitForSelector('.origin-hierarchy-tabs',{timeout:120000}); await page.click('.origin-hierarchy-tabs button:nth-child(3)');
 await page.waitForSelector('.origin-code-layout',{timeout:120000}); await page.select('[aria-label="Programming language"]','wat');
 try { await page.waitForFunction(()=>[...document.querySelectorAll('[role="status"]')].some(x=>x.textContent.includes('WAT language service · Ready')),{timeout:90000}); }
 catch(e) { console.error('statuses',await page.$$eval('[role="status"]',n=>n.map(x=>x.textContent)),'errors',errors); throw e; }
 await page.evaluate(async()=>{ const monaco=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor(); const model=monaco.editor.getModels().find(m=>m.uri.path.startsWith('/origin/wat/')); model.setValue('(module\n (func $add (param i32 i32) (result i32)\n  local.get 0\n  local.get 1\n  i32.add)\n (func (result i32)\n  i32.const 1\n  i32.const 2\n  call $add))'); });
 await page.waitForFunction(async()=>{ const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor(); const model=m.editor.getModels().find(x=>x.uri.path.startsWith('/origin/wat/')); return model && m.editor.getModelMarkers({resource:model.uri}).length===0; });
 await page.evaluate(async()=>{const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor();const ed=m.editor.getEditors().find(e=>e.getModel()?.uri.path.startsWith('/origin/wat/')); ed.setPosition({lineNumber:9,column:9}); ed.focus(); await ed.trigger('test','editor.action.revealDefinition',null);});
 await page.waitForFunction(async()=>{const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor();const ed=m.editor.getEditors().find(e=>e.getModel()?.uri.path.startsWith('/origin/wat/'));return ed?.getPosition()?.lineNumber===2;},{timeout:30000});
 await page.evaluate(async()=>{const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor();const ed=m.editor.getEditors().find(e=>e.getModel()?.uri.path.startsWith('/origin/wat/')); ed.setPosition({lineNumber:5,column:5}); ed.focus(); await ed.getAction('editor.action.showHover').run();});
 await page.waitForFunction(()=>document.querySelector('.monaco-hover')?.textContent.includes('Add two i32 values'),{timeout:30000});
 await page.keyboard.press('Escape');
 await page.evaluate(async()=>{const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor();const ed=m.editor.getEditors().find(e=>e.getModel()?.uri.path.startsWith('/origin/wat/'));ed.getModel().setValue('(module\n (fu');ed.setPosition({lineNumber:2,column:5});ed.focus();ed.trigger('test','editor.action.triggerSuggest',null);});
 await page.waitForFunction(()=>document.querySelector('.suggest-widget.visible')?.textContent.includes('func'),{timeout:30000});
 await page.keyboard.press('Escape');
 await page.evaluate(async()=>{const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor();const ed=m.editor.getEditors().find(e=>e.getModel()?.uri.path.startsWith('/origin/wat/'));ed.getModel().setValue('(module\n (func (result i32)\n  i32.const )');});
 await page.waitForFunction(async()=>{const m=await (await import('/src/features/code-editor/utils/monacoLoader.ts')).preloadMonacoEditor();const model=m.editor.getModels().find(x=>x.uri.path.startsWith('/origin/wat/'));return model && m.editor.getModelMarkers({resource:model.uri}).some(mark=>mark.owner==='origin-wat-lsp');},{timeout:30000});
 assert.deepEqual(errors,[]);console.log('WAT language service: live diagnostics, hover, completion and go to definition passed.');
} finally {await browser.close();}
