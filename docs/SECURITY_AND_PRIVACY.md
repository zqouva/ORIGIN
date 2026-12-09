# Security, Privacy & OpSec Architecture

## 1. Machine-Only IP Encryption
- IPs are **never** stored in plaintext.
- `MachineVault.createMachineKey()` generates a non-exportable `AES-256-GCM` key (`extractable: false`) inside WebCrypto.
- Only the machine itself can encrypt or match an IP for ban enforcement; database dumps or human admins cannot read raw IPs.

## 2. Three-Factor Authentication (3FA)
1. **Factor 1 (Knowledge):** Passphrase derived via `PBKDF2-SHA-512` (600,000 iterations).
2. **Factor 2 (Possession):** Hardware/device ECDSA key signature.
3. **Factor 3 (Rolling Time):** TOTP rolling token.

## 3. Admin Command Key Gate
- Every admin command must pass `requireAdminKey(command, adminKey, validKeyHash)` before execution.

## 4. Granular Developer Categorization
- `core_dev`: can train/modify VISCERA & RSA.
- `ui_dev`: frontend/web only (`canTrain: false`).
- `plugin_dev`: extensions only (`canTrain: false`, `canBroadcast: false`).

## 5. Forum Rules & 5-Strike Enforcement
- **Rules:** (1) Don't be racist, (2) No heavy gore, (3) Post in the correct forum.
- **5 Strikes:** Triggers `permabanned` + `ipBanned` + `hardwareBanned`.
