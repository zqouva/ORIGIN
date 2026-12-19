// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: local source and binary file download
// @purpose: let users save toolchain work without sending it to a server
// @timestamp: 2026-12-06
export function downloadFile(bytes: BlobPart, name: string, type: string) {
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  const anchor = document.createElement('a'); anchor.href = url; anchor.download = name; anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
