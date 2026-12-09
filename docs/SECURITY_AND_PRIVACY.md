# Security, Privacy, Owner Untouchability & Governance

## 1. Owner Untouchability
- The `owner` role is **untouchable**: immune to strikes, mutes, bans, demotions, or admin command overrides.
- Any moderation or admin action targeting `owner` is rejected at the protocol layer.

## 2. Machine-Only IP Encryption
- IPs are never stored in plaintext. `MachineVault.createMachineKey()` generates a non-exportable `AES-256-GCM` key inside WebCrypto so only the machine itself can match an IP for 5-strike ban enforcement.

## 3. Three-Factor Authentication (3FA)
1. **Knowledge:** `PBKDF2-SHA-512` (600,000 iterations).
2. **Possession:** Hardware/device ECDSA key signature.
3. **Rolling Time:** TOTP token.

## 4. Admin Command Key Gate
- Every admin command requires `requireAdminKey(command, adminKey, validKeyHash)` before execution.

## 5. Granular Developer Categorization
- `core_dev`: can train/modify VISCERA & RSA.
- `ui_dev`: frontend/web only (`canTrain: false`).
- `plugin_dev`: extensions only (`canTrain: false`, `canBroadcast: false`).

## 6. Forum Rules & 5-Strike Enforcement
- **Rules:** (1) Don't be racist, (2) No heavy gore, (3) Post in the correct forum.
- **5 Strikes:** `permabanned` + `ipBanned` + `hardwareBanned`.
