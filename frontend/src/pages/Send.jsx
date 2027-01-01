import { useState } from "react";
import { del, post } from "../api.js";
import { useWallet } from "../wallet.jsx";
import { Alert, Avatar, Button, Card, Empty, Field, Icon, Modal } from "../ui.jsx";
import { COIN, fmtCoins, fmtUsd, isAddress, short } from "../format.js";

function ConfirmSend({ to, amount, toName, onClose }) {
  const { status, balance, refresh } = useWallet();
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(null);
  const [mining, setMining] = useState(false);
  const needCode = !!status?.totp_enabled;
  const usd = balance ? amount * balance.fiat.price : 0;

  const submit = async (e) => {
    e.preventDefault();
    setError("");
    setBusy(true);
    try {
      const r = await post("/send", { to, amount, password, totp_code: needCode ? code : undefined });
      setDone(r);
      refresh();
    } catch (err) {
      setError(err.message);
    } finally {
      setBusy(false);
    }
  };

  const mineNow = async () => {
    setMining(true);
    try {
      await post("/mine");
      await refresh();
      onClose(true);
    } catch (err) {
      setError(err.message);
      setMining(false);
    }
  };

  if (done) {
    return (
      <Modal title="Transaction queued" onClose={() => onClose(true)}>
        <div className="success">
          <span className="success-icon"><Icon name="check" size={30} /></span>
          <p>
            <b>{fmtCoins(amount)} {COIN}</b> to {toName || short(to)} was signed and added to the pending pool.
          </p>
          <p className="muted small">
            It becomes final once a block containing it is mined. On this learning chain, you are the miner.
          </p>
        </div>
        <Alert>{error}</Alert>
        <div className="stack">
          <Button onClick={mineNow} busy={mining}><Icon name="zap" size={18} /> Mine a block now</Button>
          <Button variant="ghost" onClick={() => onClose(true)}>Done</Button>
        </div>
      </Modal>
    );
  }

  return (
    <Modal title="Confirm transaction" onClose={() => onClose(false)}>
      <form onSubmit={submit} className="stack">
        <div className="summary">
          <div><span className="muted">Amount</span><b>{fmtCoins(amount)} {COIN}</b></div>
          <div><span className="muted">≈ Value</span><span>{fmtUsd(usd)} <small className="muted">(simulated)</small></span></div>
          <div><span className="muted">To</span><span>{toName ? <b>{toName}</b> : null} <span className="mono small">{short(to, 10, 6)}</span></span></div>
          <div><span className="muted">Network fee</span><span>None</span></div>
        </div>
        <Field label="Enter your password to sign">
          <input className="input" type="password" autoComplete="current-password" autoFocus value={password} onChange={(e) => setPassword(e.target.value)} />
        </Field>
        {needCode && (
          <Field label="Authenticator code">
            <input className="input mono" inputMode="numeric" autoComplete="one-time-code" maxLength={6} placeholder="123456" value={code} onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))} />
          </Field>
        )}
        <Alert>{error}</Alert>
        <Button type="submit" busy={busy} disabled={!password || (needCode && code.length !== 6)}>
          <Icon name="send" size={18} /> Sign & send
        </Button>
      </form>
    </Modal>
  );
}

function Contacts({ onPick }) {
  const { contacts, reloadContacts, toast } = useWallet();
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [error, setError] = useState("");

  const add = async (e) => {
    e.preventDefault();
    setError("");
    try {
      await post("/contacts", { name, address });
      setName("");
      setAddress("");
      setAdding(false);
      reloadContacts();
    } catch (err) {
      setError(err.message);
    }
  };
  const remove = async (c) => {
    if (!window.confirm(`Remove ${c.name} from your address book?`)) return;
    try {
      await del(`/contacts/${c.address}`);
      reloadContacts();
    } catch (err) {
      toast("error", err.message);
    }
  };

  return (
    <Card
      title="Address book"
      action={<Button variant="ghost" size="sm" onClick={() => setAdding(!adding)}><Icon name={adding ? "x" : "plus"} size={16} />{adding ? "Cancel" : "Add"}</Button>}
    >
      {adding && (
        <form onSubmit={add} className="stack inline-form">
          <input className="input" placeholder="Name" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} autoFocus />
          <input className="input mono" placeholder="rw…" spellCheck={false} value={address} onChange={(e) => setAddress(e.target.value)} />
          <Alert>{error}</Alert>
          <Button type="submit" size="sm" disabled={!name.trim() || !isAddress(address)}>Save contact</Button>
        </form>
      )}
      {contacts.length === 0 && !adding ? (
        <Empty icon="users">No saved contacts yet.</Empty>
      ) : (
        <ul className="contacts">
          {contacts.map((c) => (
            <li key={c.address}>
              <Avatar address={c.address} size={34} />
              <button className="contact-main" onClick={() => onPick(c.address)} title="Send to this contact">
                <b>{c.name}</b>
                <span className="mono small muted">{short(c.address, 10, 6)}</span>
              </button>
              <button className="icon-btn" onClick={() => remove(c)} aria-label={`Remove ${c.name}`}><Icon name="trash" size={17} /></button>
            </li>
          ))}
        </ul>
      )}
    </Card>
  );
}

export default function Send() {
  const { balance, contacts, status } = useWallet();
  const [to, setTo] = useState("");
  const [amount, setAmount] = useState("");
  const [review, setReview] = useState(false);

  const addr = to.trim().toLowerCase();
  const n = Number(amount);
  const available = balance?.available ?? 0;
  const contact = contacts.find((c) => c.address === addr);
  const toErr = to && !isAddress(to) ? "Addresses start with rw and have 40 more characters (0–9, a–f)." : "";
  const amtErr =
    amount && (!Number.isInteger(n) || n <= 0)
      ? "Enter a whole number of coins."
      : n > available
      ? `You only have ${fmtCoins(available)} ${COIN} available.`
      : "";
  const valid = isAddress(to) && Number.isInteger(n) && n > 0 && n <= available;

  return (
    <div className="page">
      <h2 className="page-title">Send</h2>
      <div className="two-col">
        <Card>
          <form className="stack" onSubmit={(e) => { e.preventDefault(); if (valid) setReview(true); }}>
            <Field label="Recipient" error={toErr} hint={contact ? `Saved contact: ${contact.name}` : addr === status?.address ? "That's your own address." : ""}>
              <input className="input mono" placeholder="rw…" spellCheck={false} autoComplete="off" value={to} onChange={(e) => setTo(e.target.value)} />
            </Field>
            <Field label={`Amount (${COIN})`} error={amtErr} hint={balance ? `Available: ${fmtCoins(available)} ${COIN}` : ""}>
              <div className="input-row">
                <input className="input" inputMode="numeric" placeholder="0" value={amount} onChange={(e) => setAmount(e.target.value.replace(/[^\d]/g, ""))} />
                <Button type="button" variant="ghost" size="sm" onClick={() => setAmount(String(available))}>Max</Button>
              </div>
            </Field>
            {balance && n > 0 && <div className="muted small">≈ {fmtUsd(n * balance.fiat.price)} at the simulated price. No network fee.</div>}
            <Button type="submit" disabled={!valid}><Icon name="send" size={18} /> Review</Button>
          </form>
        </Card>
        <Contacts onPick={setTo} />
      </div>
      {review && (
        <ConfirmSend
          to={addr}
          amount={n}
          toName={contact?.name}
          onClose={(ok) => {
            setReview(false);
            if (ok) { setTo(""); setAmount(""); }
          }}
        />
      )}
    </div>
  );
}
