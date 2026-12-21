import type { FileEntry } from '@zip.js/zip.js';
import { assertProjectArchiveEntryPath } from './projectArchivePath.ts';
import { assertProjectArchiveWithinLimits, DEFAULT_PROJECT_ARCHIVE_LIMITS, type ProjectArchiveLimits } from './projectArchiveZip.ts';

export interface ProjectReadEntry {
  async(type: 'string'): Promise<string>;
  async(type: 'blob'): Promise<Blob>;
  uncompressedSize?: number;
}

export interface ProjectArchiveReader {
  file(path: string): ProjectReadEntry | null;
}

// Read entries from the original Blob instead of copying the whole archive to the JS heap.
export async function openProjectArchiveReader(
  input: Blob | ArrayBuffer | Uint8Array,
  limits: Readonly<ProjectArchiveLimits> = DEFAULT_PROJECT_ARCHIVE_LIMITS,
): Promise<ProjectArchiveReader & { close(): Promise<void> }> {
  assertProjectArchiveWithinLimits(input, undefined, limits);
  const { ZipReader, BlobReader } = await import('@zip.js/zip.js');
  const blob = input instanceof Blob ? input : new Blob([input]);
  const reader = new ZipReader(new BlobReader(blob), { useWebWorkers: false });
  try {
    const files = new Map<string, ProjectReadEntry>();
    let total = 0;
    let entryCount = 0;
    for await (const entry of reader.getEntriesGenerator()) {
      entryCount += 1;
      if (entryCount > limits.maxEntries) throw new Error(`Project archive contains too many entries. Maximum: ${limits.maxEntries}.`);
      if (entry.directory) continue;
      assertProjectArchiveEntryPath(entry.filename, `archive entry "${entry.filename}"`);
      if (files.has(entry.filename)) throw new Error(`Invalid project file: duplicate archive entry "${entry.filename}"`);
      if (entry.encrypted) throw new Error(`Invalid project file: encrypted entry "${entry.filename}" is not supported`);
      const size = entry.uncompressedSize;
      if (!Number.isSafeInteger(size) || size < 0 || size > limits.maxSingleEntryBytes) {
        throw new Error(`Project archive entry "${entry.filename}" is too large or has an invalid size (${size} bytes). Maximum: ${limits.maxSingleEntryBytes} bytes.`);
      }
      total += size;
      if (total > limits.maxExtractedBytes) throw new Error(`Project archive expands to too much data (${total} bytes). Maximum: ${limits.maxExtractedBytes} bytes.`);
      const source: FileEntry = entry;
      const read = async (type: 'string' | 'blob'): Promise<string | Blob> => {
        let written = 0;
        const chunks: Uint8Array[] = [];
        const sink = new WritableStream<Uint8Array>({
          write(chunk) {
            written += chunk.byteLength;
            if (written > size || written > limits.maxSingleEntryBytes) throw new Error(`Project archive entry "${source.filename}" exceeds its declared size.`);
            chunks.push(chunk);
          },
        });
        await source.getData(sink, { checkSignature: true, useWebWorkers: false });
        if (written !== size) throw new Error(`Project archive entry "${source.filename}" has an incorrect size.`);
        const value = new Blob(chunks);
        return type === 'string' ? value.text() : value;
      };
      files.set(entry.filename, { uncompressedSize: size, async: read as ProjectReadEntry['async'] });
    }
    return { file: (path) => files.get(path) ?? null, close: () => reader.close() };
  } catch (error) {
    await reader.close();
    throw error;
  }
}
