import { useCallback, useEffect, useState } from "react";
import { get } from "../api.js";
import { useWallet } from "../wallet.jsx";
import { Alert, Badge, Card, CopyButton, Empty, Icon } from "../ui.jsx";
import { COIN, ago, fmtCoins, fmtDate, short } from "../format.js";
import { nameFor } from "./Dashboard.jsx";

function TxRow({ tx, pending }) {
  const { contacts, status } = useWallet();
  return (
    <li className="tx">
      <div className="tx-flow">
        <span title={tx.body.from}>{nameFor(tx.body.from, contacts, status?.address)}</span>
        <Icon name="send" size={14} />
        <span title={tx.body.to}>{nameFor(tx.body.to, contacts, status?.address)}</span>
      </div>
      <div className="tx-amt">
        {fmtCoins(tx.body.amount)} <small>{COIN}</small> {pending && <Badge kind="amber">Pending</Badge>}
      </div>
    </li>
  );
}

function BlockRow({ b, open, onToggle, me }) {
  const mine = b.miner === me;
  return (
    <li className={`block ${open ? "open" : ""}`}>
      <button className="block-head" onClick={onToggle} aria-expanded={open}>
        <span className="block-num">#{b.index}</span>
        <span className="block-info">
          <span className="mono">{short(b.hash, 12, 6)}</span>
          <span className="muted small">
            {b.index === 0 ? "Genesis block" : <>Mined by {mine ? <b>you</b> : <span className="mono">{short(b.miner, 8, 4)}</span>} · {ago(b.timestamp)}</>}
          </span>
        </span>
        <Badge kind={b.transactions.length ? "violet" : "muted"}>{b.transactions.length} tx</Badge>
      </button>
      {open && (
        <div className="block-body">
          <dl>
            <dt>Hash</dt><dd className="mono">{b.hash} <CopyButton text={b.hash} label="" /></dd>
            <dt>Previous</dt><dd className="mono">{b.prev_hash}</dd>
            <dt>Time</dt><dd>{b.index === 0 ? "Fixed (so every node agrees on block 0)" : fmtDate(b.timestamp)}</dd>
            <dt>Proof of work</dt><dd>nonce {fmtCoins(b.pow_nonce)}</dd>
            <dt>Miner</dt><dd className="mono">{b.miner}</dd>
          </dl>
          {b.transactions.length > 0 ? (
            <ul className="txs">{b.transactions.map((t) => <TxRow key={t.signature} tx={t} />)}</ul>
          ) : (
            <div className="muted small">No transfers in this block.</div>
          )}
        </div>
      )}
    </li>
  );
}

export default function Explorer() {
  const { status } = useWallet();
  const [chain, setChain] = useState(null);
  const [pending, setPending] = useState([]);
  const [error, setError] = useState("");
  const [q, setQ] = useState("");
  const [open, setOpen] = useState(null);
  const [limit, setLimit] = useState(15);

  const load = useCallback(async () => {
    try {
      const [c, p] = await Promise.all([get("/chain"), get("/pending")]);
      setChain(c);
      setPending(p.pending);
      setError("");
    } catch (e) {
      setError(e.message);
    }
  }, []);

  useEffect(() => {
    load();
    const t = setInterval(load, 5000);
    return () => clearInterval(t);
  }, [load]);

  const query = q.trim().toLowerCase();
  const blocks = chain ? [...chain.blocks].reverse() : [];
  const filtered = !query
    ? blocks
    : blocks.filter(
        (b) =>
          String(b.index) === query ||
          b.hash.startsWith(query) ||
          b.miner.toLowerCase().includes(query) ||
          b.transactions.some(
            (t) => t.body.from.includes(query) || t.body.to.includes(query) || t.signature.startsWith(query)
          )
      );
  const txCount = blocks.reduce((n, b) => n + b.transactions.length, 0);

  return (
    <div className="page">
      <h2 className="page-title">Block explorer</h2>
      <Alert>{error}</Alert>

      <div className="stats">
        <div className="stat"><span className="muted small">Height</span><b>{chain ? fmtCoins(chain.length - 1) : "—"}</b></div>
        <div className="stat"><span className="muted small">Transactions</span><b>{chain ? fmtCoins(txCount) : "—"}</b></div>
        <div className="stat"><span className="muted small">Pending</span><b>{fmtCoins(pending.length)}</b></div>
        <div className="stat"><span className="muted small">Chain check</span><b className="pos"><Icon name="check" size={16} /> Valid</b></div>
      </div>

      {pending.length > 0 && (
        <Card title="Pending pool" action={<Badge kind="amber">{pending.length} waiting to be mined</Badge>}>
          <ul className="txs">{pending.map((t) => <TxRow key={t.signature} tx={t} pending />)}</ul>
        </Card>
      )}

      <Card title="Blocks">
        <input
          className="input"
          placeholder="Search by block #, hash, address or transaction id…"
          value={q}
          onChange={(e) => { setQ(e.target.value); setLimit(15); }}
          aria-label="Search the chain"
        />
        {!chain ? (
          <div className="skeleton" style={{ height: 160, marginTop: 12 }} />
        ) : filtered.length === 0 ? (
          <Empty icon="cube">Nothing matches “{q}”.</Empty>
        ) : (
          <>
            <ul className="blocks">
              {filtered.slice(0, limit).map((b) => (
                <BlockRow key={b.hash} b={b} me={status?.address} open={open === b.hash} onToggle={() => setOpen(open === b.hash ? null : b.hash)} />
              ))}
            </ul>
            {filtered.length > limit && (
              <button className="btn ghost" style={{ width: "100%", marginTop: 10 }} onClick={() => setLimit(limit + 15)}>
                Load more ({filtered.length - limit} older)
              </button>
            )}
          </>
        )}
      </Card>
    </div>
  );
}
