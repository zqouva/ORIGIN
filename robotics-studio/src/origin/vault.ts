// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: encrypted wrapper for exported studio project archives
// @purpose: protect an explicit local archive without storing a passphrase
// @timestamp: 2026-12-06

const MAGIC = new TextEncoder().encode('ORIGIN-ROBOT-VAULT-1\n');
const MAX_BYTES = 32 * 1024 * 1024;
const SALT_BYTES = 16, IV_BYTES = 12, TAG_BYTES = 16;
async function keyFor(password: string, salt: Uint8Array): Promise<CryptoKey> {
  if (password.length < 12 || password.length > 1024) throw new Error('Use a passphrase of 12 or more characters.');
  const material = await crypto.subtle.importKey('raw', new TextEncoder().encode(password), 'PBKDF2', false, ['deriveKey']);
  return crypto.subtle.deriveKey({name:'PBKDF2',hash:'SHA-256',salt,iterations:310000}, material, {name:'AES-GCM',length:256}, false, ['encrypt','decrypt']);
}
export async function sealArchive(data: Uint8Array, password: string): Promise<Uint8Array> {
  if (!data.length || data.length > MAX_BYTES) throw new Error('Archive must be between 1 byte and 32 MiB.');
  const salt=crypto.getRandomValues(new Uint8Array(SALT_BYTES)), iv=crypto.getRandomValues(new Uint8Array(IV_BYTES));
  const key=await keyFor(password,salt);
  const encrypted=new Uint8Array(await crypto.subtle.encrypt({name:'AES-GCM',iv,additionalData:MAGIC},key,data));
  const result=new Uint8Array(MAGIC.length+salt.length+iv.length+encrypted.length);
  result.set(MAGIC);result.set(salt,MAGIC.length);result.set(iv,MAGIC.length+SALT_BYTES);result.set(encrypted,MAGIC.length+SALT_BYTES+IV_BYTES);
  return result;
}
export async function openArchive(data: Uint8Array, password: string): Promise<Uint8Array> {
  const offset=MAGIC.length+SALT_BYTES+IV_BYTES;
  if (data.length < offset+TAG_BYTES || data.length > MAX_BYTES+offset+TAG_BYTES || !MAGIC.every((v,i)=>data[i]===v)) throw new Error('Invalid or oversized vault file.');
  const salt=data.slice(MAGIC.length,MAGIC.length+SALT_BYTES), iv=data.slice(MAGIC.length+SALT_BYTES,offset);
  const key=await keyFor(password,salt);
  try { return new Uint8Array(await crypto.subtle.decrypt({name:'AES-GCM',iv,additionalData:MAGIC},key,data.slice(offset))); }
  catch {throw new Error('Wrong passphrase or damaged vault file.');}
}
