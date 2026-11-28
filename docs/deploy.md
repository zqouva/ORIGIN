# Running ORIGIN on the web

## What runs

One binary. `origin-server` serves the client, the API, the C++ core and the
datastore. There is no database server and no external service.

```bash
docker build -t origin .
docker run -p 8080:8080 -v origin-data:/data origin
curl localhost:8080/api/health
```

Configuration:

| Variable | Default | Meaning |
|---|---|---|
| `PORT` | 3003 (8080 in the image) | listen port |
| `ORIGIN_STATE` | `state/store.json` | community state file; the datastore lives in `datastore/` beside it |
| `ORIGIN_GOOGLE_UNVERIFIED` | unset | allow Google sign-in without token-signature verification (demo only) |

## Persistence, honestly

The datastore is an append-only log of checksummed JSON lines at
`<state dir>/datastore/origin.log`. It is durable if — and only if — the
directory survives the process. That is a property of the host, not of the code.

**Free hosts and persistent disks do not reliably coexist.** As of writing, the
common free web-service tiers (Render's free web service, most "sleeping" app
plans) give you an **ephemeral** filesystem: every deploy, restart or sleep/wake
replaces it. A free VM with real storage (Oracle Cloud Always Free, or a small
paid VM at a few euros a month) is the only free-adjacent option that keeps the
log. Anything that requires a card is not free, whatever the marketing says.

So the store is built to be portable instead of pretending otherwise:

* `GET /api/aai/export` returns the whole store as text.
* `POST /api/aai/import {"text": "..."}` replays it anywhere. Every line is
  checksum-verified; forged or damaged lines are counted in `rejected`, never
  trusted.
* `POST /api/aai/compact` rewrites the log with one record per id and reports
  bytes saved.

That means an ephemeral host is usable: export before it sleeps, import after it
wakes. It is not automatic, and I am not going to describe it as durable
storage.

## Google sign-in

The client ID is baked in (`GOOGLE_CLIENT_ID` in `server/rust/src/main.rs`).
Add your deployment's origin under **Authorized JavaScript origins** in the
Google Cloud console for that client — otherwise Google refuses the request and
the button reports a script/origin error.

The flow uses Google Identity Services (no client secret, no server redirect).
The server checks `aud`, `iss`, `exp` and a verified email, and **refuses**
without `ORIGIN_GOOGLE_UNVERIFIED=1`, because it cannot verify the token's
signature: that needs an HTTPS client and RSA verification, and this build has
neither a TLS client nor a crypto dependency available offline. With the flag
set, sign-in works and the account is created with no privileges.

To do it properly, one of:

1. Build where crates.io is reachable and add `jsonwebtoken` (or `ring`) plus
   `reqwest`; fetch `https://www.googleapis.com/oauth2/v3/certs`, verify the
   RS256 signature, then remove the flag and the refusal.
2. Do the authorization-code flow with the client secret, server-side exchange.

Either way the OAuth client secret, if you use one, belongs in the host's secret
store, never in this repository.

## What is not ready for public hosting

* No rate limiting. A public deployment will need it before it is exposed.
* The community layer stores its state as a single JSON file rewritten on every
  change; fine for tens of users, not for hundreds.
* Sessions are HttpOnly cookies without the `Secure` flag. Behind TLS, add it.
