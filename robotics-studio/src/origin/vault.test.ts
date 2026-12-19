// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: local project vault tests
// @purpose: check encryption, restoration and authentication failures
// @timestamp: 2026-12-06
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sealArchive, openArchive } from './vault';
test('vault archive roundtrip detects wrong password and tampering',async()=>{
 const data=new TextEncoder().encode('private studio archive'), password='a long passphrase!';
 const encrypted=await sealArchive(data,password);assert.notDeepEqual(encrypted,data);assert.deepEqual(await openArchive(encrypted,password),data);
 await assert.rejects(openArchive(encrypted,'not my passphrase'));
 encrypted[encrypted.length-1]^=1;await assert.rejects(openArchive(encrypted,password));await assert.rejects(sealArchive(data,'short'));
});
