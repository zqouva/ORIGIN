// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: dark-web-grade opsec, machine-only aes-256-gcm ip encryption, 3fa, admin key gate
// @purpose: encrypt ips so only the machine can read them, enforce 3fa & admin command keys
// @timestamp: 2026-12-08

// [`machine_only_ip_encryption`]
export const MachineVault = {
  async createMachineKey() {
    return crypto.subtle.generateKey(
      { name: "AES-GCM", length: 256 },
      false, // non-exportable: only this machine's crypto enclave can use it
      ["encrypt", "decrypt"]
    );
  },

  async encryptIp(ipString, machineKey) {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const ct = await crypto.subtle.encrypt(
      { name: "AES-GCM", iv },
      machineKey,
      new TextEncoder().encode(ipString)
    );
    return { iv: Array.from(iv), ct: Array.from(new Uint8Array(ct)) };
  },
};

// [`three_factor_auth`]
export const Auth3FA = {
  async deriveFactor1(passphrase, saltBytes) {
    const baseKey = await crypto.subtle.importKey(
      "raw",
      new TextEncoder().encode(passphrase),
      "PBKDF2",
      false,
      ["deriveKey"]
    );
    return crypto.subtle.deriveKey(
      { name: "PBKDF2", salt: saltBytes, iterations: 600000, hash: "SHA-512" },
      baseKey,
      { name: "AES-GCM", length: 256 },
      false,
      ["encrypt", "decrypt"]
    );
  },

  async verify3FA({ passphraseOk, deviceSigOk, totpOk }) {
    return Boolean(passphraseOk && deviceSigOk && totpOk);
  },
};

// [`admin_command_key`]
function constantTimeEqual(a, b) {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

export function requireAdminKey(command, adminKey, validKeyHash) {
  if (!adminKey || adminKey.length < 32) {
    return { allowed: false, reason: "missing or weak admin command key" };
  }
  return { allowed: constantTimeEqual(adminKey, validKeyHash), command };
}

// [`owner_untouchable`]
export function isOwnerProtected(targetRole) {
  return targetRole === "owner";
}
