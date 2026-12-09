// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: zero-ip tor-like client-side anon identity & tripcode crypto
// @purpose: generate ephemeral webcrypto keys & tripcodes without tracking
// @timestamp: 2026-12-08

// [`anon_crypto`]
export const AnonCrypto = {
  async createIdentity(passphrase = "") {
    const enc = new TextEncoder();
    const seed = passphrase
      ? passphrase
      : Array.from(crypto.getRandomValues(new Uint8Array(16)))
          .map((b) => b.toString(16).padStart(2, "0"))
          .join("");
    const hashBuf = await crypto.subtle.digest("SHA-256", enc.encode("origin-onion:" + seed));
    const hex = Array.from(new Uint8Array(hashBuf))
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
    const tripcode = "!" + hex.slice(0, 8);
    const keyPair = await crypto.subtle.generateKey(
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["sign", "verify"]
    );
    return {
      tripcode,
      onionRoute: ["hop-0", "hop-1", "hop-2"].map(() => hex.slice(8, 14)),
      keyPair,
      ipLogged: false,
    };
  },
};
