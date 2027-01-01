import { useMemo, useState } from "react";
import { post } from "../api.js";
import { useWallet } from "../wallet.jsx";
import { Alert, Badge, Button, Card, Empty, Icon } from "../ui.jsx";
import { COIN, ago, fmtCoins, fmtUsd, short } from "../format.js";

export function nameFor(address, contacts, me) {
  if (!address) return "";
  if (address === me) return "You";
  return contacts.find((c) => c.address === address)?.name ?? short(address);
}

export function ActivityList({ items, limit }) {
  const { contacts, status } = useWallet();
  const shown = limit ? items.slice(0, limit) : items;
  return (
    <ul className="activity">
      {shown.map((it) => {
        const out = it.kind === "sent";
        const title =
          it.kind === "mined"
            ? "Mining reward"
            : out
            ? `Sent to ${nameFor(it.to, contacts, status?.address)}`
            : `Received from ${nameFor(it.from, contacts, status?.address)}`;
        return (
          <li key={it.id}>
            <span className={`act-icon ${it.kind}`}>
              <Icon name={it.kind === "mined" ? "zap" : out ? "send" : "receive"} size={18} />
            </span>
            <div className="act-main">
              <div className="act-title">{title}</div>
              <div className="act-sub">
                {it.status === "pending" ? <Badge kind="amber">Pending</Badge> : `Block #${it.block} · ${ago(it.timestamp)}`}
              </div>
            </div>
            <div className={`act-amount ${out ? "neg" : "pos"}`}>
              {out ? "−" : "+"}
              {fmtCoins(it.amount)} <small>{COIN}</small>
            </div>
          </li>
        );
      })}
    </ul>
  );
}

function PriceChart({ rate }) {
  const [hover, setHover] = useState(null);
  const pts = rate.history;
  const geo = useMemo(() => {
    const prices = pts.map((p) => p.price);
    const min = Math.min(...prices);
    const max = Math.max(...prices);
    const W = 600, H = 170, pad = 12;
    const x = (i) => (i / (pts.length - 1)) * W;
    const y = (p) => pad + (1 - (p - min) / (max - min || 1)) * (H - pad * 2);
    const line = pts.map((p, i) => `${i ? "L" : "M"}${x(i).toFixed(1)} ${y(p.price).toFixed(1)}`).join(" ");
    return { W, H, line, area: `${line} L${W} ${H} L0 ${H} Z`, x };
  }, [pts]);

  const up = rate.change_24h_pct >= 0;
  const cur = hover != null ? pts[hover] : pts[pts.length - 1];
  const onMove = (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    const f = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
    setHover(Math.round(f * (pts.length - 1)));
  };

  return (
    <Card
      title={`${COIN} price`}
      action={<Badge kind="violet" title="RWC has no real market. This price is generated for demonstration.">Simulated</Badge>}
    >
      <div className="price-head">
        <div className="price">{fmtUsd(cur.price)}</div>
        <div className={`delta ${up ? "pos" : "neg"}`}>
          {up ? "▲" : "▼"} {Math.abs(rate.change_24h_pct).toFixed(2)}% <span className="muted">24h</span>
        </div>
        <div className="muted small price-time">
          {hover != null ? new Date(cur.t * 1000).toLocaleString([], { weekday: "short", hour: "2-digit", minute: "2-digit" }) : "Now"}
        </div>
      </div>
      <div className="chart" onPointerMove={onMove} onPointerLeave={() => setHover(null)}>
        <svg viewBox={`0 0 ${geo.W} ${geo.H}`} preserveAspectRatio="none" role="img" aria-label="Simulated 24 hour price chart">
          <defs>
            <linearGradient id="fill" x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor={up ? "#34d399" : "#f87171"} stopOpacity=".28" />
              <stop offset="1" stopColor={up ? "#34d399" : "#f87171"} stopOpacity="0" />
            </linearGradient>
          </defs>
          <path d={geo.area} fill="url(#fill)" />
          <path d={geo.line} fill="none" stroke={up ? "#34d399" : "#f87171"} strokeWidth="2" vectorEffect="non-scaling-stroke" />
          {hover != null && (
            <line x1={geo.x(hover)} x2={geo.x(hover)} y1="0" y2={geo.H} stroke="#8b8ba3" strokeDasharray="3 3" vectorEffect="non-scaling-stroke" />
          )}
        </svg>
      </div>
    </Card>
  );
}

export default function Dashboard() {
  const { balance, history, rate, status, refresh, toast } = useWallet();
  const [mining, setMining] = useState(false);
  const [showAll, setShowAll] = useState(false);

  const mine = async () => {
    setMining(true);
    try {
      await post("/mine");
      await refresh();
    } catch (e) {
      toast("error", e.message);
    } finally {
      setMining(false);
    }
  };

  return (
    <div className="page">
      <h2 className="page-title">Dashboard</h2>

      {status && !status.backup_confirmed && (
        <Alert kind="warn">
          You haven't confirmed your recovery phrase backup yet. <a href="#/security">Back it up now →</a>
        </Alert>
      )}

      <div className="dash-grid">
        <Card className="hero">
          <div className="muted">Total balance</div>
          {balance ? (
            <>
              <div className="balance">
                {fmtCoins(balance.balance)} <small>{COIN}</small>
              </div>
              <div className="fiat">
                ≈ {fmtUsd(balance.fiat.balance_value)} <span className="muted small">at the simulated price</span>
              </div>
              <div className="hero-stats">
                <div>
                  <span className="muted small">Available</span>
                  <b>{fmtCoins(balance.available)}</b>
                </div>
                <div>
                  <span className="muted small">Pending out</span>
                  <b>{fmtCoins(balance.pending_out)}</b>
                </div>
              </div>
            </>
          ) : (
            <div className="skeleton" style={{ height: 96, marginTop: 12 }} />
          )}
          <div className="hero-actions">
            <a className="btn primary" href="#/send"><Icon name="send" size={18} /> Send</a>
            <a className="btn ghost" href="#/receive"><Icon name="receive" size={18} /> Receive</a>
            <Button variant="ghost" onClick={mine} busy={mining} title="Mine a block and earn 50 RWC">
              <Icon name="zap" size={18} /> Mine block
            </Button>
          </div>
          {mining && <div className="muted small" style={{ marginTop: 10 }}>Mining… finding a block hash that starts with four zeros.</div>}
        </Card>

        {rate ? <PriceChart rate={rate} /> : <Card><div className="skeleton" style={{ height: 220 }} /></Card>}
      </div>

      <Card
        title="Recent activity"
        action={history && history.length > 6 && (
          <Button variant="link" size="sm" onClick={() => setShowAll(!showAll)}>{showAll ? "Show less" : `Show all (${history.length})`}</Button>
        )}
      >
        {!history ? (
          <div className="skeleton" style={{ height: 120 }} />
        ) : history.length === 0 ? (
          <Empty icon="zap">No activity yet. Mine your first block to earn 50 {COIN}.</Empty>
        ) : (
          <ActivityList items={history} limit={showAll ? 0 : 6} />
        )}
      </Card>
    </div>
  );
}
