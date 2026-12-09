# Full Bug Audit, Security Risk & Code Review

## 1. Critical / High Security Risks
1. **XSS in `web/forums.js` (`formatGreentext`):**
   - `formatGreentext(text)` wraps `>` and `>>` lines in `<span>` tags without HTML-escaping `<`, `>`, `&`, `"` first. **Fix:** Escape HTML entities before applying greentext/quote formatting.
2. **Timing Attack in `web/anon.js` (`requireAdminKey`):**
   - Uses `===` string comparison instead of constant-time HMAC-SHA-256 verification. **Fix:** Verify via `crypto.subtle.verify("HMAC", ...)` on a signed command payload.
3. **Ephemeral `MachineVault` Key Persistence:**
   - Non-exportable `AES-GCM` keys in `MachineVault` are lost on page reload unless persisted in `IndexedDB`.

## 2. Bugs & Incomplete Wiring
1. **Rust Compilation Unverified:** No `cargo`/`rustc` in sandbox; all Rust changes (`painter/`, `viscera_bridge.rs`, `mse.rs`, `render.rs`) are **Existing but unverified**.
2. **`clip_studio_stroke` & `ink_contour_stroke`:** Implemented in `origin/src/construct/mse.rs` but not yet wired into `origin/src/construct/render.rs`.
3. **`web/forums.js` (`autoTranslate`):** Currently returns the original text as a stub; needs a local dictionary or backend translation endpoint.
4. **`web/index.html` / `web/app.js`:** `anon.js`, `forums.js`, `academy.js`, and `blueprint.js` are modularly built but need full UI tab wiring.

## 3. Code Review Summary
- **Strengths:** Clean separation of `CVR`, `RVA`, `IGR`, `PRA`, `MSE`, and `painter/`; zero-IP client-side crypto design; clear 3-rule forum governance and separated mod roles.
- **Next Priorities:** Escape HTML in `formatGreentext`, wire `CleanBlueprint.toCttOriginCode()` into the Create/Blueprint UI, and run `cargo test` in a Rust-enabled environment.
