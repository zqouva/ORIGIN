// @description: Rust Playground remote execution adapter
// @purpose: use the public native compiler and its preinstalled crates only after explicit selection
import { validateCodeProject, type CodeProject } from './codeProject';

export const RUST_PLAYGROUND = 'https://play.rust-lang.org';
type PlaygroundOptions = { channel: 'stable' | 'beta' | 'nightly'; mode: 'debug' | 'release'; edition: '2021' | '2024'; tests: boolean };

export function playgroundRequest(project: CodeProject, options: PlaygroundOptions, input: string) {
  const checked = validateCodeProject(project);
  if (checked.language !== 'rust') throw new Error('Select a Rust project.');
  if (checked.entry !== 'src/main.rs') throw new Error('Rust Playground requires the entry file to be src/main.rs.');
  if (input) throw new Error('The Playground HTTP API does not support standard input. Clear input or use local Rust.');
  if (checked.files.some((file) => ['Cargo.toml', 'Cargo.lock', 'Playground.toml'].includes(file.path))) throw new Error('The public Playground uses its own Cargo manifest; remove the root Cargo.toml, Cargo.lock or Playground.toml before running.');
  if (checked.files.some((file) => file.path.split('/').some((part) => part.startsWith('.')))) throw new Error('The Playground does not accept hidden file paths.');
  return { ...options, crateType: 'bin', backtrace: false, code: checked.files.map(({ path, content }) => ({ name: path, content })) };
}

export async function executeRustPlayground(project: CodeProject, options: PlaygroundOptions, input: string, signal: AbortSignal, fetcher: typeof fetch = fetch) {
  const body = playgroundRequest(project, options, input);
  let response: Response;
  try { response = await fetcher(`${RUST_PLAYGROUND}/execute`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body), signal, credentials: 'omit' }); }
  catch (error) { if (signal.aborted) throw error; throw new Error('Could not reach Rust Playground. Check your network and browser cross-origin settings.'); }
  let data: unknown;
  try { data = await response.json(); } catch { throw new Error(`Rust Playground returned invalid JSON (HTTP ${response.status}).`); }
  if (!response.ok) throw new Error(`Rust Playground HTTP ${response.status}: ${typeof data === 'object' && data && 'error' in data ? String(data.error) : 'request failed'}`);
  if (!data || typeof data !== 'object' || !('success' in data) || typeof data.success !== 'boolean' || !('stdout' in data) || typeof data.stdout !== 'string' || !('stderr' in data) || typeof data.stderr !== 'string' || !('exitDetail' in data) || typeof data.exitDetail !== 'string') throw new Error('Unrecognized Rust Playground response.');
  return { success: data.success, stdout: data.stdout, stderr: data.stderr, exitDetail: data.exitDetail };
}

export async function listRustCrates(signal: AbortSignal, fetcher: typeof fetch = fetch) {
  let response: Response;
  try { response = await fetcher(`${RUST_PLAYGROUND}/meta/crates`, { signal, credentials: 'omit' }); }
  catch (error) { if (signal.aborted) throw error; throw new Error('Could not reach Rust Playground. Check your network and browser cross-origin settings.'); }
  if (!response.ok) throw new Error(`Rust Playground crate list: HTTP ${response.status}.`);
  const data: unknown = await response.json();
  if (!data || typeof data !== 'object' || !('crates' in data) || !Array.isArray(data.crates)) throw new Error('Unrecognized crate list.');
  return data.crates.filter((item): item is { name: string; version: string } => !!item && typeof item.name === 'string' && typeof item.version === 'string').map(({ name, version }) => `${name} ${version}`);
}

export const rustCExample: CodeProject = {
  format: 'origincode', version: 1, language: 'rust', entry: 'src/main.rs', buildSources: [], files: [
    { path: 'src/main.rs', content: 'mod math;\nuse serde_json::json;\nunsafe extern "C" { fn native_double(value: i32) -> i32; }\nfn main() { let value = unsafe { native_double(math::number()) }; println!("{}", json!({"value": value})); }\n' },
    { path: 'src/math.rs', content: 'pub fn number() -> i32 { 21 }\n' },
    { path: 'src/native.c', content: 'int native_double(int value) { return value * 2; }\n' },
    { path: 'build.rs', content: 'use std::{env, process::Command};\nfn main() {\n    let out = env::var("OUT_DIR").unwrap();\n    let obj = format!("{out}/native.o");\n    let lib = format!("{out}/libnative.a");\n    assert!(Command::new("cc").args(["-c", "src/native.c", "-o", &obj]).status().unwrap().success());\n    assert!(Command::new("ar").args(["crus", &lib, &obj]).status().unwrap().success());\n    println!("cargo:rustc-link-search=native={out}");\n    println!("cargo:rustc-link-lib=static=native");\n    println!("cargo:rerun-if-changed=src/native.c");\n}\n' },
  ],
};
