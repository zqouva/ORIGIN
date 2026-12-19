import { validateCodeProject, type CodeProject } from './codeProject';

// Included in the existing .originproj text library; not a separate archive format.
export const EMBEDDED_CODE_PATH = 'origin/code.origincode';
export function readEmbeddedCode(text: string | undefined): CodeProject | null {
  if (!text) return null;
  try { return validateCodeProject(JSON.parse(text)); } catch { return null; }
}
