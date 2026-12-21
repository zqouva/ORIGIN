import test from 'node:test';
import assert from 'node:assert/strict';
import JSZip from 'jszip';
import { openProjectArchiveReader } from './projectArchiveReader.ts';
import { DEFAULT_PROJECT_ARCHIVE_LIMITS } from './projectArchiveZip.ts';

test('reads only the requested entries without reading the whole Blob', async () => {
  const zip = new JSZip();
  zip.file('small.txt', 'hello');
  zip.file('large.bin', new Uint8Array(1024 * 1024));
  const bytes = await zip.generateAsync({ type: 'uint8array' });
  class SliceOnlyBlob extends Blob {
    override arrayBuffer(): Promise<ArrayBuffer> { throw new Error('whole archive read'); }
  }
  const reader = await openProjectArchiveReader(new SliceOnlyBlob([bytes]));
  assert.equal(await reader.file('small.txt')?.async('string'), 'hello');
  assert.equal((await reader.file('large.bin')?.async('blob'))?.size, 1024 * 1024);
  assert.equal(reader.file('missing'), null);
  await reader.close();
});

test('checks paths, compressed and expanded sizes before extraction', async () => {
  const zip = new JSZip();
  zip.file('../unsafe.txt', 'x');
  const unsafe = await zip.generateAsync({ type: 'uint8array' });
  await assert.rejects(openProjectArchiveReader(unsafe), /path.*invalid/i);
  const safe = new JSZip(); safe.file('asset.bin', '12345');
  const bytes = await safe.generateAsync({ type: 'uint8array' });
  await assert.rejects(openProjectArchiveReader(bytes, { ...DEFAULT_PROJECT_ARCHIVE_LIMITS, maxArchiveBytes: 1 }), /archive is too large/i);
  await assert.rejects(openProjectArchiveReader(bytes, { ...DEFAULT_PROJECT_ARCHIVE_LIMITS, maxSingleEntryBytes: 4 }), /entry.*too large/i);
  await assert.rejects(openProjectArchiveReader(bytes, { ...DEFAULT_PROJECT_ARCHIVE_LIMITS, maxExtractedBytes: 4 }), /expands to too much/i);
});

test('rejects a damaged entry instead of silently importing it', async () => {
  const zip = new JSZip(); zip.file('file.txt', 'known payload', { compression: 'STORE' });
  const bytes = await zip.generateAsync({ type: 'uint8array' });
  const needle = new TextEncoder().encode('known payload');
  const start = Buffer.from(bytes).indexOf(Buffer.from(needle));
  assert.ok(start >= 0); bytes[start] ^= 1;
  const reader = await openProjectArchiveReader(bytes);
  try { await assert.rejects(reader.file('file.txt')!.async('string'), /signature|crc/i); }
  finally { await reader.close(); }
});
