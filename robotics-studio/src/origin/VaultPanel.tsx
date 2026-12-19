// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: local encrypted project archive interface
// @purpose: securely export and open the current workspace without a plaintext download
// @timestamp: 2026-12-06

import { useRef, useState, type ChangeEvent } from 'react';
import { GlassSurface } from './GlassSurface';
import { openArchive, sealArchive } from './vault';

type VaultPanelProps = {
  exportProject: () => Promise<Blob>;
  importProject: (file: File) => Promise<'completed' | 'skipped' | 'failed'>;
  hasUnsavedChanges: boolean;
};
function download(name: string, bytes: Uint8Array) {
  const url = URL.createObjectURL(new Blob([bytes], {type: 'application/octet-stream'}));
  const a = document.createElement('a'); a.href = url; a.download = name; a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
export function VaultPanel({exportProject, importProject, hasUnsavedChanges}: VaultPanelProps) {
  const [open, setOpen] = useState(false), [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false), [message, setMessage] = useState('');
  const unsavedRef = useRef(hasUnsavedChanges); unsavedRef.current = hasUnsavedChanges;
  const check = () => {
    if (!globalThis.crypto?.subtle) throw new Error('A secure HTTPS connection is required.');
    if (password.length < 12 || password.length > 1024) throw new Error('Use a passphrase of 12 or more characters.');
  };
  const save = async () => {
    if (busy) return;
    try {
      check(); setBusy(true); setMessage('Preparing the current project locally…');
      const archive = await exportProject();
      if (archive.size > 32 * 1024 * 1024) throw new Error('Project exceeds the 32 MiB vault limit.');
      const encrypted = await sealArchive(new Uint8Array(await archive.arrayBuffer()), password);
      download('origin-project.originvault', encrypted);
      setPassword(''); setMessage('Encrypted download started. Keep the passphrase safe.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Vault operation failed.'); }
    finally { setBusy(false); }
  };
  const restore = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0]; event.target.value = ''; if (!file || busy) return;
    try {
      check();
      if (file.size > 32 * 1024 * 1024 + 128) throw new Error('File exceeds the 32 MiB vault limit.');
      setBusy(true); setMessage('Decrypting locally…');
      const bytes = await openArchive(new Uint8Array(await file.arrayBuffer()), password);
      if (unsavedRef.current && !window.confirm('Opening this project replaces the current workspace. Unsaved changes may be lost. Continue?')) {
        setMessage('Opening cancelled; the current project was not changed.'); return;
      }
      const result = await importProject(new File([bytes], 'origin-restored.originproj', {type: 'application/octet-stream'}));
      if (result !== 'completed') throw new Error('Project was not opened; check the import message.');
      setPassword(''); setMessage('Project opened locally.');
    } catch (error) { setMessage(error instanceof Error ? error.message : 'Vault operation failed.'); }
    finally { setBusy(false); }
  };
  return <aside className="origin-vault" aria-label="Local project vault">
    {open && <div className="origin-vault-pop" data-glass-host="">
      <GlassSurface blur={12} tint={0.75} />
      <p className="origin-boundary-kicker">PRIVATE FILE / LOCAL ONLY</p><strong>Project vault</strong>
      <p>Save the current workspace as an encrypted file, or open a vault file directly in the studio.</p>
      <label>Passphrase <input type="password" autoComplete="new-password" value={password} onChange={e => setPassword(e.target.value)} placeholder="12+ characters" /></label>
      <div className="origin-vault-actions">
        <button type="button" className="origin-vault-action" disabled={busy} onClick={() => void save()}>Save encrypted</button>
        <label className="origin-vault-action">Open vault<input type="file" className="origin-vault-file" accept=".originvault" disabled={busy} onChange={e => void restore(e)} /></label>
      </div>
      <p>Local download only. Anyone with the file and passphrase can open it; lost passphrases cannot be recovered. No cloud backup.</p>
      <p role="status" aria-live="polite">{message}</p>
    </div>}
    <button className="origin-boundary-button" type="button" aria-expanded={open} onClick={() => setOpen(!open)}><span aria-hidden="true">◇</span> PROJECT VAULT</button>
  </aside>;
}
