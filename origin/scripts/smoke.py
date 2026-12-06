#!/usr/bin/env python3
"""Smoke the ORIGIN service the way the interface does."""
import base64
import json
import sys
import time
import urllib.request
import urllib.error
import http.cookiejar

import os
BASE = os.environ.get("ORIGIN_BASE", "http://127.0.0.1:8080")
jar = http.cookiejar.CookieJar()
opener = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))
fails = []


def call(method, path, body=None, raw=False, timeout=180):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(BASE + path, data=data, method=method)
    if data:
        req.add_header("Content-Type", "application/json")
    try:
        with opener.open(req, timeout=timeout) as r:
            payload = r.read()
            if raw:
                return r.status, payload
            return r.status, json.loads(payload)
    except urllib.error.HTTPError as e:
        payload = e.read()
        try:
            return e.code, json.loads(payload)
        except Exception:
            return e.code, {"raw": payload[:200]}


def ok(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else "  " + str(detail)[:300]))
    if not cond:
        fails.append(name)


st, health = call("GET", "/api/health")
ok("health", st == 200 and health.get("ok"), health)

st, sample = call("GET", "/sample.png", raw=True)
ok("sample.png", st == 200 and sample[:8] == b"\x89PNG\r\n\x1a\n", st)
b64 = base64.b64encode(sample).decode()

st, gen = call("POST", "/api/generate", {
    "description": "(mug:1.4), desk, warm light, close up",
    "width": 640, "height": 480, "seed": 1234,
    "look": {"shade": "soft", "palette": ["#2b1d3a", "#8b5cf6", "#f7e9ff"]},
})
ev = gen.get("evaluation") or {}
ref = gen.get("refinement") or {}
ok("generate", st == 200 and gen.get("engine") == "origin.construct/2" and gen.get("png"),
   {k: gen.get(k) for k in ("engine", "subject", "evaluation")})
if gen.get("png"):
    open("/workspace/chats/8428a7714c0378863e578e64/smoke-generate.png", "wb").write(base64.b64decode(gen["png"]))
    print("     grade %d/%d  failures %s" % (ev.get("satisfied", 0), ev.get("total", 0), ev.get("failures")))
    print("     build ms", gen.get("total_ms"), "surfaces", (gen.get("appearance") or {}).get("surfaces"),
          "builds", ref.get("builds"), "stuck_on", ref.get("stuck_on"))
    for r in (ev.get("requirements") or [])[:6]:
        print("     %-28s %-5s %s" % (r.get("id"), r.get("satisfied"), r.get("evidence")))

st, sty = call("POST", "/api/stylize", {"image": b64, "style": "painterly", "strength": 0.85, "max_edge": 640})
m = sty.get("metrics") or {}
ok("stylize", st == 200 and sty.get("png"), sty.get("error"))
print("     metrics ssim %.3f psnr %.1f edge %.3f dE %.1f sharp %.2f detail %.3f" % (
    m.get("ssim", 0), m.get("psnr", 0), m.get("edge_iou", 0), m.get("delta_e", 0),
    m.get("sharpness", 0), m.get("detail_corr", 0)))
if sty.get("png"):
    open("/workspace/chats/8428a7714c0378863e578e64/smoke-stylize.png", "wb").write(base64.b64decode(sty["png"]))

st, sty2 = call("POST", "/api/stylize", {"image": b64, "style": "manga", "strength": 1.0, "max_edge": 640})
ok("stylize manga", st == 200 and sty2.get("png"), sty2.get("error"))
st, sty3 = call("POST", "/api/stylize", {"image": b64, "style": "stylecopy", "strength": 1.0})
ok("stylecopy needs reference", st == 422, st)

st, exp = call("POST", "/api/expand", {"image": b64, "left": 64, "right": 64, "top": 64, "bottom": 64, "overlap": 8})
ok("expand", st == 200 and exp.get("png"), exp.get("error"))

st, imp = call("POST", "/api/style/import", {"file": b64, "filename": "sample.png"})
ok("style import", st == 200 and imp.get("action") == "recognised", imp)

st, acq = call("POST", "/api/aai/acquire", {
    "pairs": [[n, 2 * n + 1] for n in range(6)], "cost": 9,
    "held_out": [[11, 23], [42, 85], [1000, 2001]],
})
ok("acquire finds 2n+1", st == 200 and acq.get("program"), acq)
print("     program", acq.get("program"), "candidates", acq.get("candidates"), "fits", acq.get("fits"), "states", acq.get("states"))
print("     held out", [(h["input"], h["got"], h["correct"]) for h in acq.get("held_out", [])])

st, acq2 = call("POST", "/api/aai/acquire", {"pairs": [[n, n * n] for n in range(6)], "cost": 9, "held_out": []})
ok("acquire declines out of space", st == 200 and acq2.get("program") is None, acq2.get("program"))

traces = []
for i in range(6):
    ins = [(i + j) % 6 for j in range(4)]
    traces.append({"inputs": ins, "outputs": [v % 2 for v in ins]})
st, q = call("POST", "/api/aai/quotient", {"traces": traces, "prefix": [], "input": 4})
ok("quotient", st == 200 and q.get("states", 0) > 0, q)
print("     states", q.get("states"), "merged", q.get("merged_pairs"), "f(4)", q.get("prediction"))
st, q2 = call("POST", "/api/aai/quotient", {"traces": traces, "input": 99})
ok("quotient declines unseen", st == 200 and not q2["prediction"]["known"], q2["prediction"])

NAME = "smoke" + str(int(time.time()))[-5:]
st, created = call("POST", "/api/account/create", {"name": NAME})
ok("account create", st == 200 and created.get("key"), created)
key = created.get("key")
st, me = call("GET", "/api/account")
ok("account me", st == 200 and me.get("signed_in"), me)
ok("first account is owner", me.get("role") == "owner", me.get("role"))

st, pub = call("POST", "/api/aai/publish", {"name": "smoke style", "palette": ["#2b1d3a", "#8b5cf6", "#f7e9ff"], "tags": ["published"], "note": "smoke"})
ok("publish attributed", st == 200 and pub.get("id"), pub)
ok("publish", st == 200 and pub.get("id"), pub)
st, feed = call("GET", "/api/feed?cursor=0&limit=12&sort=new")
ok("feed", st == 200 and len(feed.get("items", [])) >= 1, feed)
st, prof = call("GET", "/api/profile/" + NAME)
ok("profile", st == 200 and prof["profile"]["style_count"] >= 1, prof.get("profile", {}).get("style_count"))
st, gal = call("GET", "/api/gallery")
ok("gallery", st == 200, gal)
st, th = call("POST", "/api/forum", {"title": "first thread", "body": "hello", "nsfw": False})
ok("forum post", st == 200 and th.get("id"), th)
st, tl = call("GET", "/api/forum")
ok("forum list", st == 200 and len(tl.get("threads", [])) == 1, tl)
st, tp = call("POST", "/api/forum/reply", {"id": th.get("id"), "body": "a reply"})
ok("forum reply", st == 200, tp)
st, one = call("GET", "/api/forum/" + th.get("id", ""))
ok("forum thread", st == 200 and len(one.get("thread", {}).get("replies", [])) == 1, one)
st, nt = call("GET", "/api/notifications")
ok("notifications", st == 200, nt)
st, upd = call("POST", "/api/notices", {"title": "g0", "body": "substrate online"})
ok("notice post (owner)", st == 200, upd)
st, gr = call("POST", "/api/ground", {"image": b64})
ok("ground", st == 200 and gr.get("encoder", {}).get("classes"), gr)
st, lib = call("GET", "/api/aai/library")
ok("library", st == 200 and lib["store"]["verified"], lib.get("store"))
st, rem = call("POST", "/api/aai/remember", {"kind": "note", "body": {"text": "smoke"}})
ok("remember", st == 200 and rem.get("id"), rem)
st, ts = call("GET", "/api/train/status")
ok("train status", st == 200 and "status" in ts, ts)
st, tc = call("POST", "/api/train/control", {"action": "start"})
ok("train control", st == 200, tc)
st, gp = call("POST", "/api/auth/google", {"credential": "x"})
ok("google refused", st == 501, st)
st, anim = call("POST", "/api/animate", {})
ok("animate refused", st == 501, st)
st, logout = call("POST", "/api/account/logout", {})
ok("logout", st == 200, logout)
st, login = call("POST", "/api/account/login", {"name": NAME, "key": key})
ok("login with key", st == 200, login)
st, bad = call("POST", "/api/account/login", {"name": NAME, "key": "wrong"})
ok("login rejects wrong key", st == 401, st)
st, page = call("GET", "/", raw=True)
ok("interface served", st == 200 and b"ORIGIN" in page, st)
st, js = call("GET", "/app.js", raw=True)
ok("app.js served", st == 200 and b"postJSON" in js, st)

print()
print("FAILURES:", fails if fails else "none")
sys.exit(1 if fails else 0)
