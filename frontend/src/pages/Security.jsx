import { useEffect, useRef, useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import { get, post } from "../api.js";
import { useWallet } from "../wallet.jsx";
import { Alert, Badge, Button, Card, CopyButton, Field, Icon, Modal } from "../ui.jsx";

const CodeInput = ({ value, onChange, autoFocus }) => (
  <input
    className="input mono"
    inputMode="numeric"
    autoComplete="one-time-code"
    maxLength={6}
    placeholder="123456"
    autoFocus={autoFocus}
    value={value}
    onChange={(e) => onChange(e.target.value.replace(/\D/g, ""))}
  />
);

function RecoveryPhrase() {
  const { status, refreshStatus, toast } = useWallet();
  const [ask, setAsk] = useState(false);
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [words, setWords] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const timer = useRef();

  const close = () => {
    clearTimeout(timer.current);
    setAsk(false); setWords(null); setPassword(""); setCode(""); setError("");
  };
  useEffect(() => () => clearTimeout(timer.current), []);

  const reveal = async (e) => {
    e.preventDefault();
    setBusy(true);
    setError("");
    try {
      const r = await post("/reveal-seed", { password, totp_code: status.totp_enabled ? code : undefined });
      setWords(r.mnemonic);
      setPassword("");
      timer.current = setTimeout(close, 60000); // hide again after a minute
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  };

  const confirmBackup = async () => {
    try {
      await post("/backup-confirmed");
      await refreshStatus();
      toast("ok", "Backup marked as confirmed");
      close();
    } catch (err) {
      setError(err.message);
    }
  };

  return (
    <Card
      title="Recovery phrase"
      action={status.backup_confirmed ? <Badge kind="green">Backed up</Badge> : <Badge kind="amber">Not confirmed</Badge>}
    >
      <p className="muted">
        Your 12 words restore this wallet on any device. Keep them offline and private. Store them separately from your password.
      </p>
      <Button variant="ghost" onClick={() => setAsk(true)}><Icon name="key" size={18} /> Show recovery phrase</Button>

      {ask && (
        <Modal title="Recovery phrase" onClose={close} wide={!!words}>
          {!words ? (
            <form className="stack" onSubmit={reveal}>
              <Alert kind="warn">Make sure nobody can see your screen.</Alert>
              <Field label="Password">
                <input className="input" type="password" autoFocus autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
              </Field>
              {status.totp_enabled && <Field label="Authenticator code"><CodeInput value={code} onChange={setCode} /></Field>}
              <Alert>{error}</Alert>
              <Button type="submit" busy={busy} disabled={!password || (status.totp_enabled && code.length !== 6)}>Reveal</Button>
            </form>
          ) : (
            <div className="stack">
              <div className="seed">
                {words.map((w, i) => (
                  <div key={i} className="seed-word"><span>{i + 1}</span>{w}</div>
                ))}
              </div>
              <p className="muted small">Hides itself after one minute.</p>
              <Alert>{error}</Alert>
              {!status.backup_confirmed && <Button onClick={confirmBackup}>I've saved it safely</Button>}
              <Button variant="ghost" onClick={close}>Hide</Button>
            </div>
          )}
        </Modal>
      )}
    </Card>
  );
}

function TwoFactor() {
  const { status, refreshStatus, toast } = useWallet();
  const on = !!status.totp_enabled;
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState("password");
  const [password, setPassword] = useState("");
  const [setup, setSetup] = useState(null);
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const close = () => {
    setOpen(false); setStep("password"); setPassword(""); setSetup(null); setCode(""); setError("");
  };

  const begin = async (e) => {
    e.preventDefault();
    setBusy(true); setError("");
    try {
      setSetup(await post("/2fa/setup", { password }));
      setStep("scan");
    } catch (err) { setError(err.message); } finally { setBusy(false); }
  };

  const finish = async (e) => {
    e.preventDefault();
    setBusy(true); setError("");
    try {
      await post(on ? "/2fa/disable" : "/2fa/enable", { password, code });
      await refreshStatus();
      toast("ok", on ? "Two-factor authentication turned off" : "Two-factor enabled. For your first send, wait for the next code to appear.");
      close();
    } catch (err) { setError(err.message); } finally { setBusy(false); }
  };

  return (
    <Card title="Two-factor authentication" action={on ? <Badge kind="green">On</Badge> : <Badge kind="muted">Off</Badge>}>
      <p className="muted">
        Require a 6-digit code from an authenticator app (Google Authenticator, Authy, 1Password…) for every send, for revealing your recovery phrase and for changing your password.
      </p>
      <Button variant={on ? "danger" : "primary"} onClick={() => setOpen(true)}>
        <Icon name="shield" size={18} /> {on ? "Turn off" : "Set up"}
      </Button>

      {open && (
        <Modal title={on ? "Turn off two-factor" : "Set up two-factor"} onClose={close}>
          {!on && step === "password" && (
            <form className="stack" onSubmit={begin}>
              <Field label="Confirm your password">
                <input className="input" type="password" autoFocus autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
              </Field>
              <Alert>{error}</Alert>
              <Button type="submit" busy={busy} disabled={!password}>Continue</Button>
            </form>
          )}
          {!on && step === "scan" && setup && (
            <form className="stack" onSubmit={finish}>
              <p className="muted small">1. Scan this QR code with your authenticator app.</p>
              <div className="qr small-qr"><QRCodeSVG value={setup.otpauth_url} size={176} level="M" bgColor="#ffffff" fgColor="#0a0a12" marginSize={3} /></div>
              <p className="muted small">Or enter this key manually:</p>
              <div className="addr-box mono">{setup.secret}</div>
              <div className="center"><CopyButton text={setup.secret} label="Copy key" /></div>
              <p className="muted small">2. Enter the 6-digit code it shows.</p>
              <Field><CodeInput value={code} onChange={setCode} autoFocus /></Field>
              <Alert>{error}</Alert>
              <Button type="submit" busy={busy} disabled={code.length !== 6}>Turn on</Button>
            </form>
          )}
          {on && (
            <form className="stack" onSubmit={finish}>
              <Field label="Password">
                <input className="input" type="password" autoFocus autoComplete="current-password" value={password} onChange={(e) => setPassword(e.target.value)} />
              </Field>
              <Field label="Authenticator code"><CodeInput value={code} onChange={setCode} /></Field>
              <Alert>{error}</Alert>
              <Button type="submit" variant="danger" busy={busy} disabled={!password || code.length !== 6}>Turn off two-factor</Button>
            </form>
          )}
        </Modal>
      )}
    </Card>
  );
}

const LOCK_CHOICES = [
  [30, "30 seconds"], [60, "1 minute"], [300, "5 minutes"], [900, "15 minutes"], [1800, "30 minutes"], [3600, "1 hour"],
];

function AutoLock() {
  const { toast, refreshStatus } = useWallet();
  const [secs, setSecs] = useState(null);

  useEffect(() => {
    get("/settings").then((s) => setSecs(s.auto_lock_secs)).catch(() => {});
  }, []);

  const change = async (e) => {
    const v = Number(e.target.value);
    try {
      await post("/settings", { auto_lock_secs: v });
      setSecs(v);
      refreshStatus();
      toast("ok", "Auto-lock updated");
    } catch (err) { toast("error", err.message); }
  };

  return (
    <Card title="Auto-lock">
      <p className="muted">Locks the wallet and wipes the key from memory after you've been idle for:</p>
      <select className="input" value={secs ?? ""} onChange={change} disabled={secs == null} aria-label="Auto-lock delay">
        {LOCK_CHOICES.map(([v, label]) => <option key={v} value={v}>{label}</option>)}
      </select>
    </Card>
  );
}

function ChangePassword() {
  const { status, toast } = useWallet();
  const [oldP, setOldP] = useState("");
  const [newP, setNewP] = useState("");
  const [confirm, setConfirm] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);

  const submit = async (e) => {
    e.preventDefault();
    setError("");
    if (newP.length < 8) return setError("New password must be at least 8 characters.");
    if (newP !== confirm) return setError("New passwords don't match.");
    setBusy(true);
    try {
      await post("/change-password", { old_password: oldP, new_password: newP, totp_code: status.totp_enabled ? code : undefined });
      setOldP(""); setNewP(""); setConfirm(""); setCode("");
      toast("ok", "Password changed");
    } catch (err) { setError(err.message); } finally { setBusy(false); }
  };

  return (
    <Card title="Change password">
      <form className="stack" onSubmit={submit}>
        <Field label="Current password"><input className="input" type="password" autoComplete="current-password" value={oldP} onChange={(e) => setOldP(e.target.value)} /></Field>
        <Field label="New password"><input className="input" type="password" autoComplete="new-password" value={newP} onChange={(e) => setNewP(e.target.value)} /></Field>
        <Field label="Confirm new password"><input className="input" type="password" autoComplete="new-password" value={confirm} onChange={(e) => setConfirm(e.target.value)} /></Field>
        {status.totp_enabled && <Field label="Authenticator code"><CodeInput value={code} onChange={setCode} /></Field>}
        <Alert>{error}</Alert>
        <Button type="submit" busy={busy} disabled={!oldP || !newP || !confirm}>Change password</Button>
      </form>
    </Card>
  );
}

export default function Security() {
  const { status } = useWallet();
  return (
    <div className="page">
      <h2 className="page-title">Security</h2>
      {status && (
        <div className="sec-grid">
          <RecoveryPhrase />
          <TwoFactor />
          <AutoLock />
          <ChangePassword />
        </div>
      )}
    </div>
  );
}
