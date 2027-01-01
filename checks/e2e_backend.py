import json, subprocess, time, hmac, hashlib, base64, struct, urllib.request, urllib.error, os, sys

BIN = "/home/claude/rustwallet/target/release/rustwallet"
A, B = "http://127.0.0.1:3000/api", "http://127.0.0.1:3001/api"
fails = 0

def call(base, method, path, body=None, headers=None):
    data = json.dumps(body).encode() if body is not None else None
    h = {"Content-Type": "application/json"}; h.update(headers or {})
    req = urllib.request.Request(base + path, data=data, method=method, headers=h)
    try:
        with urllib.request.urlopen(req) as r: return r.status, json.loads(r.read())
    except urllib.error.HTTPError as e:
        try: return e.code, json.loads(e.read())
        except Exception: return e.code, {}

def check(name, cond, info=""):
    global fails
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else f"   -> {info}"))
    if not cond: fails += 1

def totp(secret_b32, offset=0):
    key = base64.b32decode(secret_b32 + "=" * (-len(secret_b32) % 8))
    counter = int(time.time() // 30) + offset
    h = hmac.new(key, struct.pack(">Q", counter), hashlib.sha1).digest()
    o = h[-1] & 15
    return f"{(struct.unpack('>I', h[o:o+4])[0] & 0x7fffffff) % 10**6:06d}"

PW = "correct horse battery"
env_b = dict(os.environ, RUSTWALLET_WALLET="bob.json")
sa = subprocess.Popen([BIN, "serve", "--port", "3000"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
sb = subprocess.Popen([BIN, "serve", "--port", "3001"], env=env_b, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
time.sleep(1.5)
try:
    c, r = call(A, "GET", "/status")
    check("fresh status: no wallet", c == 200 and r["wallet_exists"] is False and r["unlocked"] is False, r)
    c, r = call(A, "POST", "/send", {"to": "rw" + "0"*40, "amount": 1, "password": PW})
    check("send while no wallet -> locked", c == 401 and r["code"] == "locked", (c, r))

    c, r = call(A, "POST", "/create", {"password": "short"})
    check("short password rejected", c == 400, (c, r))
    c, r = call(A, "POST", "/create", {"password": PW})
    mnemonic = r.get("mnemonic", [])
    alice = r.get("address")
    check("create returns 12 words + address", c == 200 and len(mnemonic) == 12 and alice.startswith("rw"), r)
    c, r = call(A, "POST", "/create", {"password": PW})
    check("second create refused (409)", c == 409, (c, r))
    c, r = call(A, "GET", "/status")
    check("status: unlocked, backup not confirmed, 2FA off", r["unlocked"] and r["backup_confirmed"] is False and r["totp_enabled"] is False, r)

    c, r = call(B, "POST", "/create", {"password": "bobs password 1"})
    bob = r["address"]
    check("bob wallet created (separate file)", c == 200 and bob != alice, r)
    c, r = call(B, "GET", "/events"); bob_last = r["last_id"]

    c, r = call(A, "GET", "/events"); a_last = r["last_id"]
    c, r = call(A, "POST", "/mine")
    check("alice mines block 1 (+50)", c == 200 and r["block"]["index"] == 1 and r["reward"] == 50, r)
    c, r = call(A, "GET", "/balance")
    check("balance 50, fiat value present & simulated", r["balance"] == 50 and r["fiat"]["simulated"] and r["fiat"]["balance_value"] > 0, r)
    c, r = call(A, "GET", f"/events?since={a_last}")
    check("alert: mined block", any(e["kind"] == "mined" for e in r["events"]), r)

    # --- sending: password re-entry
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 10})
    check("send without password field -> 422", c == 422, (c, r))
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 10, "password": "wrong password"})
    check("send with wrong password -> 401 wrong_password", c == 401 and r["code"] == "wrong_password", (c, r))
    c, r = call(A, "POST", "/send", {"to": "nonsense", "amount": 10, "password": PW})
    check("bad address rejected", c == 400, (c, r))
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 9999, "password": PW})
    check("overspend rejected", c == 400 and "insufficient" in r["error"], (c, r))
    c, r = call(A, "POST", "/send", {"to": bob.upper().replace("RW", "rw"), "amount": 10, "password": PW})
    check("send 10 to bob (uppercase address normalised)", c == 200 and r["queued"], (c, r))
    c, r = call(A, "GET", "/balance")
    check("available reflects pending (40), balance still 50", r["balance"] == 50 and r["pending_out"] == 10 and r["available"] == 40, r)

    # --- bob sees incoming alerts
    c, r = call(B, "GET", f"/events?since={bob_last}")
    check("bob alert: incoming pending", any(e["kind"] == "received_pending" and e["amount"] == 10 for e in r["events"]), r)
    bob_last = r["last_id"]
    c, r = call(A, "POST", "/mine")
    check("block 2 contains the transfer", len(r["block"]["transactions"]) == 1, r)
    c, r = call(B, "GET", f"/events?since={bob_last}")
    check("bob alert: received confirmed", any(e["kind"] == "received_confirmed" for e in r["events"]), r)
    c, r = call(B, "GET", "/balance")
    check("bob balance 10", r["balance"] == 10, r)
    c, r = call(A, "GET", "/history")
    kinds = [(i["kind"], i["status"]) for i in r["items"]]
    check("history has sent+mined, all confirmed", ("sent", "confirmed") in kinds and kinds.count(("mined", "confirmed")) == 2, kinds)

    # --- 2FA
    c, r = call(A, "POST", "/2fa/enable", {"password": PW, "code": "123456"})
    check("enable before setup refused", c == 400, (c, r))
    c, r = call(A, "POST", "/2fa/setup", {"password": PW})
    secret = r["secret"]
    check("2fa setup gives secret + otpauth url", c == 200 and r["otpauth_url"].startswith("otpauth://totp/"), r)
    c, r = call(A, "POST", "/2fa/enable", {"password": PW, "code": "000000"})
    check("enable with wrong code refused", c == 401 and r["code"] == "totp_invalid", (c, r))
    code = totp(secret)
    c, r = call(A, "POST", "/2fa/enable", {"password": PW, "code": code})
    check("enable with right code", c == 200 and r["totp_enabled"], (c, r))
    c, r = call(A, "GET", "/status")
    check("status shows 2FA on", r["totp_enabled"] is True, r)
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 5, "password": PW})
    check("send without code -> totp_required", c == 401 and r["code"] == "totp_required", (c, r))
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 5, "password": PW, "totp_code": code})
    check("replaying the code used at enable is refused", c == 401 and r["code"] == "totp_invalid", (c, r))
    # find a currently-valid code that wasn't used yet (previous or next step)
    code2 = next(x for x in (totp(secret, 1), totp(secret, -1)) if x != code)
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 5, "password": PW, "totp_code": code2})
    check("send with fresh valid code", c == 200 and r["queued"], (c, r))
    c, r = call(A, "POST", "/send", {"to": bob, "amount": 5, "password": PW, "totp_code": code2})
    check("same code cannot be used twice", c == 401, (c, r))

    # --- seed reveal & recovery
    c, r = call(A, "POST", "/reveal-seed", {"password": PW})
    check("reveal-seed needs 2FA code too", c == 401 and r["code"] == "totp_required", (c, r))
    c, r = call(A, "POST", "/reveal-seed", {"password": PW, "totp_code": totp(secret, 1 if code2 != totp(secret,1) else -1)})
    check("reveal-seed returns same words", c == 200 and r["mnemonic"] == mnemonic, (c, r))
    c, r = call(A, "POST", "/backup-confirmed")
    c, r = call(A, "GET", "/status")
    check("backup_confirmed flips true", r["backup_confirmed"] is True, r)

    # --- contacts
    c, r = call(A, "POST", "/contacts", {"name": "Bob", "address": bob})
    check("add contact", c == 200 and r["contacts"][0]["name"] == "Bob", (c, r))
    c, r = call(A, "POST", "/contacts", {"name": "Bobby", "address": bob})
    check("duplicate address refused", c == 409, (c, r))
    c, r = call(A, "POST", "/contacts", {"name": "x", "address": "bad"})
    check("bad contact address refused", c == 400, (c, r))
    c, r = call(A, "DELETE", f"/contacts/{bob}")
    check("delete contact", c == 200 and r["contacts"] == [], (c, r))

    # --- rate & misc
    c, r = call(A, "GET", "/rate")
    check("rate: simulated, 49 history points", r["simulated"] and len(r["history"]) == 49 and r["price"] > 0, r.get("price"))
    c, r = call(A, "GET", "/chain"); check("chain endpoint", r["length"] == 3, r["length"])

    # --- guard: bad origin / bad host
    c, r = call(A, "POST", "/lock", headers={"Origin": "http://evil.example"})
    check("foreign Origin rejected (403)", c == 403, (c, r))
    c, r = call(A, "GET", "/status", headers={"Origin": "http://localhost:5173"})
    check("Vite origin allowed", c == 200, c)
    c, r = call(A, "GET", "/status", headers={"Host": "evil.example"})
    check("foreign Host rejected (403)", c == 403, c)

    # --- lock / unlock / throttle
    c, r = call(A, "POST", "/lock")
    c, r = call(A, "GET", "/balance")
    check("balance locked -> 401", c == 401, (c, r))
    c, r = call(A, "GET", "/status")
    check("locked status still shows address for lock screen", r["address"] == alice and r["unlocked"] is False, r)
    for i in range(5):
        c, r = call(A, "POST", "/unlock", {"password": "nope nope nope"})
    c, r = call(A, "POST", "/unlock", {"password": PW})
    check("5 wrong passwords -> correct one now throttled (429)", c == 429 and r["code"] == "throttled", (c, r))

    # --- settings + auto-lock (wait out the lockout using bob's server meanwhile)
    c, r = call(B, "POST", "/settings", {"auto_lock_secs": 5})
    check("auto-lock below minimum refused", c == 400, (c, r))
    c, r = call(B, "POST", "/settings", {"auto_lock_secs": 30})
    check("auto-lock set to 30s", c == 200, (c, r))
    t0 = time.time()
    time.sleep(31)
    c, r = call(B, "GET", "/status")
    check("bob auto-locked after 30s idle (polling status doesn't keep it open)", r["unlocked"] is False, r)
    c, r = call(A, "POST", "/unlock", {"password": PW})
    check("alice unlock after lockout expires", c == 200 and r["address"] == alice, (c, r))

    # --- change password, then restore from phrase onto a fresh file
    c, r = call(A, "POST", "/change-password", {"old_password": PW, "new_password": "brand new password", "totp_code": totp(secret, 1 if totp(secret,1) not in (code, code2) else -1)})
    check("change password (2FA enforced)", c == 200, (c, r))
    call(A, "POST", "/lock")
    c, r = call(A, "POST", "/unlock", {"password": "brand new password"})
    check("unlock with new password", c == 200, (c, r))
    call(A, "POST", "/lock")
    c, r = call(A, "POST", "/restore", {"mnemonic": " ".join(mnemonic).upper(), "password": "recovered pass 1"})
    check("restore refuses to overwrite without confirm", c == 409, (c, r))
    c, r = call(A, "POST", "/restore", {"mnemonic": "abandon " * 11 + "abandon", "password": "recovered pass 1", "confirm_replace": True})
    check("restore rejects bad checksum", c == 400, (c, r))
    c, r = call(A, "POST", "/restore", {"mnemonic": " ".join(mnemonic).upper(), "password": "recovered pass 1", "confirm_replace": True})
    check("restore from phrase gives SAME address", c == 200 and r["address"] == alice, (c, r))
    c, r = call(A, "GET", "/balance")
    check("recovered wallet sees its coins (80 mined-100 -> 100 mined, 10 sent = 90)", r["balance"] == 90, r)
    check("old wallet file backed up", any(f.startswith("wallet.json.bak.") for f in os.listdir(".")), os.listdir("."))
    c, r = call(A, "GET", "/status")
    check("2FA reset after restore (it is not part of the phrase)", r["totp_enabled"] is False, r)
finally:
    sa.kill(); sb.kill()
print("\nFAILED:", fails)
sys.exit(1 if fails else 0)
