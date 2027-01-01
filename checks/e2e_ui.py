import subprocess, time, re, hmac, hashlib, base64, struct, sys
from playwright.sync_api import sync_playwright

BIN = "/home/claude/rustwallet/target/release/rustwallet"
CHROME = "/opt/pw-browsers/chromium_headless_shell-1243/chrome-headless-shell-linux64/chrome-headless-shell"
URL = "http://127.0.0.1:3000"
PW = "correct horse battery"
OTHER = "rw" + "ab12" * 10
fails = 0

def totp(secret_b32, offset=0):
    key = base64.b32decode(secret_b32 + "=" * (-len(secret_b32) % 8))
    h = hmac.new(key, struct.pack(">Q", int(time.time() // 30) + offset), hashlib.sha1).digest()
    o = h[-1] & 15
    return f"{(struct.unpack('>I', h[o:o+4])[0] & 0x7fffffff) % 10**6:06d}"

def check(name, cond, info=""):
    global fails
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else f"   -> {info}"))
    if not cond: fails += 1

srv = subprocess.Popen([BIN, "serve"], cwd="/tmp/ui", stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
time.sleep(1.2)
errors = []
try:
    with sync_playwright() as p:
        br = p.chromium.launch(executable_path=CHROME)
        ctx = br.new_context(viewport={"width": 1280, "height": 800})
        page = ctx.new_page()
        page.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
        page.on("pageerror", lambda e: errors.append(str(e)))
        shot = lambda n: (page.wait_for_timeout(500), page.screenshot(path=f"/tmp/ui/shots/{n}.png"))

        page.goto(URL); page.wait_for_selector("text=Your keys. Your coins.")
        check("welcome screen served by Rust", True); shot("01-welcome")

        page.click("text=Create a new wallet")
        page.fill("input[type=password] >> nth=0", PW); page.fill("input[type=password] >> nth=1", "mismatch")
        page.click("text=Create wallet")
        check("mismatched passwords blocked", page.locator("text=Passwords don't match").count() == 1)
        page.fill("input[type=password] >> nth=1", PW); page.click("text=Create wallet")
        page.wait_for_selector("text=Your recovery phrase")
        page.click(".seed-cover")
        words = [w.inner_text().split("\n")[-1].strip() for w in page.locator(".seed-word").all()]
        check("12 recovery words shown", len(words) == 12 and all(words), words); shot("02-seed")
        page.click("text=I've written them down"); page.wait_for_selector("text=Check your backup")
        # wrong answer first
        for lab in page.locator("label.field").all():
            lab.locator("input").fill("wrong")
        page.click("text=Confirm backup")
        check("wrong backup words rejected", page.locator("text=don't match").count() == 1)
        for lab in page.locator("label.field").all():
            n = int(re.search(r"#(\d+)", lab.inner_text()).group(1))
            lab.locator("input").fill(words[n - 1])
        page.click("text=Confirm backup")
        page.wait_for_selector("h2:has-text('Dashboard')")
        check("backup quiz passed -> dashboard", True)
        check("no backup banner after confirming", page.locator("text=haven't confirmed").count() == 0)
        page.wait_for_selector(".price"); shot("03-dashboard-empty")

        page.click("button:has-text('Mine block')")
        page.wait_for_selector(".balance:has-text('50')", timeout=60000)
        check("mining via UI: balance shows 50", True)
        page.wait_for_selector(".toast:has-text('mined')", timeout=8000)
        check("mining alert toast appeared", True)
        page.wait_for_selector(".activity li"); shot("04-dashboard")

        # --- contacts + send
        page.click("nav[aria-label=Main] >> text=Send") if False else page.goto(URL + "/#/send")
        page.wait_for_selector("h2:has-text('Send')")
        page.click("button:has-text('Add')")
        page.fill("input[placeholder=Name]", "Bob"); page.fill("input[placeholder='rw…']:visible >> nth=1", OTHER)
        page.click("text=Save contact"); page.wait_for_selector(".contacts li:has-text('Bob')")
        check("contact saved", True)
        page.click(".contact-main")
        check("clicking contact fills recipient", page.input_value("input[placeholder='rw…'] >> nth=0") == OTHER)
        page.fill("input[inputmode=numeric]", "20")
        shot("05-send-form")
        page.click("button:has-text('Review')")
        page.wait_for_selector("text=Confirm transaction"); shot("06-confirm")
        page.fill(".modal input[type=password]", "bad password!"); page.click("button:has-text('Sign & send')")
        page.wait_for_selector(".modal .alert")
        check("wrong password rejected in send modal", "password" in page.inner_text(".modal .alert").lower())
        page.fill(".modal input[type=password]", PW); page.click("button:has-text('Sign & send')")
        page.wait_for_selector("text=Transaction queued"); shot("07-queued")
        page.click("button:has-text('Mine a block now')")
        page.wait_for_selector("text=Transaction queued", state="detached", timeout=60000)
        page.goto(URL + "/#/home"); page.wait_for_selector(".balance")
        page.wait_for_selector(".balance:has-text('80')", timeout=10000)
        check("balance 80 after send 20 + mine 50", True)
        check("activity shows 'Sent to Bob'", page.locator(".activity:has-text('Sent to Bob')").count() == 1)
        shot("08-dashboard-after")

        # --- receive / explorer
        page.goto(URL + "/#/receive"); page.wait_for_selector(".qr svg"); shot("09-receive")
        addr = page.inner_text("[data-testid=my-address]")
        check("receive page shows own address + QR", addr.startswith("rw") and len(addr) == 42)
        page.goto(URL + "/#/explorer"); page.wait_for_selector(".block")
        page.click(".block-head >> nth=0"); page.wait_for_selector(".block.open")
        shot("10-explorer")
        page.fill("input[aria-label='Search the chain']", OTHER)
        check("explorer search by address finds the transfer block", page.locator(".block").count() == 1)

        # --- security: 2FA via UI
        page.goto(URL + "/#/security"); page.wait_for_selector("h2:has-text('Security')"); shot("11-security")
        page.click("button:has-text('Set up')")
        page.fill(".modal input[type=password]", PW); page.click("text=Continue")
        page.wait_for_selector(".modal .qr svg")
        secret = page.inner_text(".modal .addr-box").strip(); shot("12-2fa-setup")
        code = totp(secret); page.fill(".modal input[inputmode=numeric]", code); page.click("button:has-text('Turn on')")
        page.wait_for_selector(".modal", state="detached")
        check("2FA enabled via UI", page.locator(".badge.green:has-text('On')").count() == 1)

        # send now needs a code
        page.goto(URL + "/#/send"); page.wait_for_selector("h2:has-text('Send')")
        page.fill("input[placeholder='rw…'] >> nth=0", OTHER); page.fill("input[inputmode=numeric]", "5")
        page.click("button:has-text('Review')")
        check("2FA field appears in confirm dialog", page.locator(".modal input[placeholder='123456']").count() == 1)
        page.fill(".modal input[type=password]", PW)
        check("send disabled until 6-digit code entered", page.is_disabled("button:has-text('Sign & send')"))
        nxt = next(c for c in (totp(secret, 1), totp(secret, -1)) if c != code)
        page.fill(".modal input[placeholder='123456']", nxt); page.click("button:has-text('Sign & send')")
        page.wait_for_selector("text=Transaction queued", timeout=15000)
        check("send with 2FA code succeeds", True)
        page.click("button:has-text('Done')")

        # --- lock / unlock
        page.click("button:has-text('Lock')"); page.wait_for_selector("text=Welcome back")
        check("lock screen shows after Lock", True); shot("13-locked")
        page.fill("input[type=password]", "nope nope nope"); page.click("button:has-text('Unlock')")
        page.wait_for_selector(".alert")
        page.fill("input[type=password]", PW); page.click("button:has-text('Unlock')")
        page.wait_for_selector("h2:has-text('Send')")
        check("unlock works again and returns to the page you were on", True)

        # --- mobile layout
        m = br.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=2, is_mobile=True, has_touch=True)
        mp = m.new_page(); mp.on("pageerror", lambda e: errors.append("mobile: " + str(e)))
        mp.goto(URL)
        mp.wait_for_selector("h2:has-text('Dashboard')"); mp.wait_for_selector(".activity li")
        check("mobile: bottom tab bar visible, sidebar hidden", mp.is_visible(".tabbar") and not mp.is_visible(".sidebar"))
        mp.wait_for_timeout(500); mp.screenshot(path="/tmp/ui/shots/20-mobile-dashboard.png")
        mp.goto(URL + "/#/send"); mp.wait_for_selector("h2:has-text('Send')"); mp.wait_for_timeout(500); mp.screenshot(path="/tmp/ui/shots/21-mobile-send.png")
        mp.goto(URL + "/#/explorer"); mp.wait_for_selector(".block"); mp.wait_for_timeout(500); mp.screenshot(path="/tmp/ui/shots/22-mobile-explorer.png")
        overflow = mp.evaluate("document.documentElement.scrollWidth > window.innerWidth + 1")
        check("mobile: no horizontal overflow", not overflow)
        br.close()
finally:
    srv.kill()
bad = [e for e in errors if "401" not in e]
check("no page errors (only the 2 deliberate wrong-password 401s are logged)", not bad and len(errors) == 2, errors)
print("\nFAILED:", fails)
sys.exit(1 if fails else 0)
