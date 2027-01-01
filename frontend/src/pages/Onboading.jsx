import { useMemo, useState } from "react";
import { post } from "../api.js";
import { useWallet } from "../wallet.jsx";
import { Alert, Avatar, Button, Field, Icon, Logo } from "../ui.jsx";
import { short } from "../format.js";

export function GateFrame({ title, subtitle, children, wide }) {
  return (
    <main className="gate">
      <div className={`gate-card ${wide ? "wide" : ""}`}>
        <div className="gate-logo">
          <Logo size={44} />
          <span>RustWallet</span>
        </div>
        <h1>{title}</h1>
        {subtitle && <p className="muted">{subtitle}</p>}
        {children}
      </div>
    </main>
  );
}

function strength(p) {
  let s = 0;
  if (p.length >= 8) s++;
  if (p.length >= 12) s++;
  if (/[a-z]/.test(p) && /[A-Z]/.test(p)) s++;
  if (/\d/.test(p) && /[^A-Za-z0-9]/.test(p)) s++;
  return s;
}

function PasswordPair({ password, setPassword, confirm, setConfirm, label = "Password" }) {
  const s = strength(password);
  const labels = ["Too short", "Weak", "Okay", "Good", "Strong"];
  return (
    <>
      <Field label={label} hint="At least 8 characters. This encrypts your wallet file on this computer.">
        <input
          className="input"
          type="password"
          autoComplete="new-password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          autoFocus
        />
      </Field>
      {password && (
        <div className="meter" aria-label={`Password strength: ${labels[s]}`}>
          {[0, 1, 2, 3].map((i) => (
            <span key={i} className={i < s ? `on s${s}` : ""} />
          ))}
          <em>{labels[s]}</em>
        </div>
      )}
      <Field label="Confirm password">
        <input
          className="input"
          type="password"
          autoComplete="new-password"
          value={confirm}
          onChange={(e) => setConfirm(e.target.value)}
        />
      </Field>
    </>
  );
}

export function Welcome({ go }) {
  return (
    <GateFrame title="Your keys. Your coins." subtitle="A self-custody wallet for the RWC learning blockchain. Everything stays on this computer.">
      <div className="stack">
        <Button onClick={() => go("create")}>
          <Icon name="plus" size={18} /> Create a new wallet
        </Button>
        <Button variant="ghost" onClick={() => go("restore")}>
          <Icon name="key" size={18} /> I have a recovery phrase
        </Button>
      </div>
    </GateFrame>
  );
}

export function CreateWallet({ onCreated, onBack }) {
  const { refreshStatus } = useWallet();
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async (e) => {
    e.preventDefault();
    setError("");
    if (password.length < 8) return setError("Password must be at least 8 characters.");
    if (password !== confirm) return setError("Passwords don't match.");
    setBusy(true);
    try {
      const r = await post("/create", { password });
      onCreated(r.mnemonic); // show the phrase before anything else
      refreshStatus();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <GateFrame title="Create a password" subtitle="You'll get a 12-word recovery phrase next.">
      <form onSubmit={submit} className="stack">
        <PasswordPair {...{ password, setPassword, confirm, setConfirm }} />
        <Alert>{error}</Alert>
        <Button type="submit" busy={busy}>Create wallet</Button>
        <Button variant="link" type="button" onClick={onBack}>Back</Button>
      </form>
    </GateFrame>
  );
}

export function SeedBackup({ words, onDone }) {
  const [revealed, setRevealed] = useState(false);
  const [step, setStep] = useState("show");
  const [answers, setAnswers] = useState({});
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  // three random positions to quiz (stable across re-renders)
  const quiz = useMemo(() => {
    const idx = new Set();
    while (idx.size < 3) idx.add(Math.floor(Math.random() * words.length));
    return [...idx].sort((a, b) => a - b);
  }, [words]);

  const verify = async (e) => {
    e.preventDefault();
    const ok = quiz.every((i) => (answers[i] ?? "").trim().toLowerCase() === words[i]);
    if (!ok) return setError("One or more words don't match. Check your written copy and try again.");
    setBusy(true);
    try {
      await post("/backup-confirmed");
      onDone(true);
    } catch (err) {
      setError(err.message);
      setBusy(false);
    }
  };

  if (step === "verify") {
    return (
      <GateFrame title="Check your backup" subtitle="Type the words from your written copy.">
        <form onSubmit={verify} className="stack">
          {quiz.map((i) => (
            <Field key={i} label={`Word #${i + 1}`}>
              <input
                className="input mono"
                autoComplete="off"
                autoCapitalize="none"
                spellCheck={false}
                value={answers[i] ?? ""}
                onChange={(e) => setAnswers({ ...answers, [i]: e.target.value })}
                autoFocus={i === quiz[0]}
              />
            </Field>
          ))}
          <Alert>{error}</Alert>
          <Button type="submit" busy={busy}>Confirm backup</Button>
          <Button variant="link" type="button" onClick={() => setStep("show")}>Show the words again</Button>
        </form>
      </GateFrame>
    );
  }

  return (
    <GateFrame wide title="Your recovery phrase" subtitle="Write these 12 words on paper, in order. They are the only way to recover your wallet if you forget your password or lose this computer.">
      <div className={`seed ${revealed ? "" : "blurred"}`}>
        {words.map((w, i) => (
          <div key={i} className="seed-word">
            <span>{i + 1}</span>
            {w}
          </div>
        ))}
        {!revealed && (
          <button className="seed-cover" onClick={() => setRevealed(true)}>
            <Icon name="eye" /> Click to reveal. Make sure nobody is watching.
          </button>
        )}
      </div>
      <Alert kind="warn">
        Anyone with these words can take your coins. Never type them into a website, and never share them. We will never ask you for them.
      </Alert>
      <div className="stack" style={{ marginTop: 16 }}>
        <Button disabled={!revealed} onClick={() => setStep("verify")}>I've written them down</Button>
        <Button variant="link" onClick={() => onDone(false)}>Skip for now (you'll be reminded)</Button>
      </div>
    </GateFrame>
  );
}

export function Restore({ replace, onBack }) {
  const { refreshStatus } = useWallet();
  const [phrase, setPhrase] = useState("");
  const [password, setPassword] = useState("");
  const [confirm, setConfirm] = useState("");
  const [agree, setAgree] = useState(false);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const count = phrase.trim() ? phrase.trim().split(/\s+/).length : 0;

  const submit = async (e) => {
    e.preventDefault();
    setError("");
    if (count !== 12) return setError("A recovery phrase is exactly 12 words.");
    if (password.length < 8) return setError("Password must be at least 8 characters.");
    if (password !== confirm) return setError("Passwords don't match.");
    if (replace && !agree) return setError("Please confirm that you want to replace the existing wallet.");
    setBusy(true);
    try {
      await post("/restore", { mnemonic: phrase, password, confirm_replace: !!replace });
      await refreshStatus();
    } catch (err) {
      setError(err.message);
      setBusy(false);
    }
  };

  return (
    <GateFrame title="Restore your wallet" subtitle="Enter your 12-word recovery phrase and choose a new password.">
      <form onSubmit={submit} className="stack">
        {replace && (
          <Alert kind="warn">
            This replaces the wallet on this computer. The old wallet file is kept as a backup next to it. Two-factor authentication will be switched off.
          </Alert>
        )}
        <Field label="Recovery phrase" hint={`${count} / 12 words`}>
          <textarea
            className="input mono"
            rows={3}
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            value={phrase}
            onChange={(e) => setPhrase(e.target.value)}
            placeholder="word1 word2 word3 …"
          />
        </Field>
        <PasswordPair {...{ password, setPassword, confirm, setConfirm }} label="New password" />
        {replace && (
          <label className="check">
            <input type="checkbox" checked={agree} onChange={(e) => setAgree(e.target.checked)} />
            I understand this replaces the current wallet
          </label>
        )}
        <Alert>{error}</Alert>
        <Button type="submit" busy={busy}>Restore wallet</Button>
        <Button variant="link" type="button" onClick={onBack}>Back</Button>
      </form>
    </GateFrame>
  );
}

export function Unlock({ onForgot }) {
  const { status, refreshStatus } = useWallet();
  const [password, setPassword] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const lockout = status?.locked_out_secs ?? 0;

  const submit = async (e) => {
    e.preventDefault();
    setError("");
    setBusy(true);
    try {
      await post("/unlock", { password });
      setPassword("");
      await refreshStatus();
    } catch (err) {
      setError(err.message);
      refreshStatus();
      setBusy(false);
    }
  };

  return (
    <GateFrame title="Welcome back">
      <div className="who">
        <Avatar address={status?.address} size={44} />
        <div>
          <div className="muted small">Wallet</div>
          <div className="mono">{short(status?.address, 10, 6)}</div>
        </div>
      </div>
      <form onSubmit={submit} className="stack">
        <Field label="Password">
          <input
            className="input"
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoFocus
          />
        </Field>
        {lockout > 0 ? (
          <Alert kind="warn">Too many failed attempts. Try again in {lockout}s.</Alert>
        ) : (
          <Alert>{error}</Alert>
        )}
        <Button type="submit" busy={busy} disabled={!password || lockout > 0}>
          <Icon name="lock" size={18} /> Unlock
        </Button>
        <Button variant="link" type="button" onClick={onForgot}>Forgot password? Restore from recovery phrase</Button>
      </form>
    </GateFrame>
  );
}
