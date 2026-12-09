# Tor, OpSec & Why Users Still Get Caught

## 1. What Makes Tor Almost Enough—and Where It Fails
Tor routes traffic through three relays (Guard → Middle → Exit) so no single node knows both the source IP and the destination. However, users still get deanonymized through:
1. **End-to-End Traffic Correlation:** If an adversary observes both the Guard entry and Exit/destination timing, packet sizes and bursts correlate.
2. **Malicious Exit Nodes:** Unencrypted traffic leaving an exit node can be sniffed or injected.
3. **Browser & Hardware Fingerprinting:** Canvas, WebGL, AudioContext, screen resolution, and font lists uniquely identify a browser even over Tor.
4. **WebRTC & DNS Leaks:** Misconfigured browsers leak real local/public IPs outside the tunnel.
5. **Behavioral & Stylometry Leaks:** Writing style, timezone activity patterns, and reused handles/passwords link anonymous accounts.

## 2. How ORIGIN Hardens Against This
- **Machine-Only AES-256-GCM IP Vault:** Even when an IP is checked for a 5-strike ban, it is encrypted with a non-exportable WebCrypto key (`extractable: false`) so no human or database dump can read it.
- **Ephemeral Client-Side Keys:** Identities use local ECDSA P-256/P-384 keys and SHA-256 tripcodes.
- **VPN Detection & Logging (Not Auto-Ban):** We detect and log VPN usage (WebRTC state, timezone/header heuristics) for context—**we do not hate or auto-ban VPN users**, because many users come from countries where access is restricted.
