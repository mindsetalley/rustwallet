import { useEffect, useState } from "react";
import { post } from "./api.js";
import { useCountdown, useWallet } from "./wallet.jsx";
import { Avatar, Button, CopyButton, Icon, Logo, Spinner, Toasts } from "./ui.jsx";
import { fmtClock, short } from "./format.js";
import { CreateWallet, GateFrame, Restore, SeedBackup, Unlock, Welcome } from "./pages/Onboarding.jsx";
import Dashboard from "./pages/Dashboard.jsx";
import Send from "./pages/Send.jsx";
import Receive from "./pages/Receive.jsx";
import Explorer from "./pages/Explorer.jsx";
import Security from "./pages/Security.jsx";

const TABS = [
  { id: "home", label: "Home", icon: "home", Page: Dashboard },
  { id: "send", label: "Send", icon: "send", Page: Send },
  { id: "receive", label: "Receive", icon: "receive", Page: Receive },
  { id: "explorer", label: "Explorer", icon: "cube", Page: Explorer },
  { id: "security", label: "Security", icon: "shield", Page: Security },
];

function useHashTab() {
  const read = () => {
    const id = window.location.hash.replace(/^#\/?/, "");
    return TABS.some((t) => t.id === id) ? id : "home";
  };
  const [tab, setTab] = useState(read);
  useEffect(() => {
    const on = () => setTab(read());
    window.addEventListener("hashchange", on);
    return () => window.removeEventListener("hashchange", on);
  }, []);
  return tab;
}

function LockChip() {
  const { lockAt, refreshStatus } = useWallet();
  const left = useCountdown(lockAt);
  const lock = async () => {
    await post("/lock").catch(() => {});
    refreshStatus();
  };
  return (
    <div className="lock-area">
      <span className={`chip ${left <= 30 ? "warn" : ""}`} title="Time until the wallet auto-locks">
        <Icon name="clock" size={14} /> {fmtClock(left)}
      </span>
      <Button variant="ghost" size="sm" onClick={lock}><Icon name="lock" size={16} /> Lock</Button>
    </div>
  );
}

function Shell() {
  const { status, offline, toasts, dismissToast } = useWallet();
  const tab = useHashTab();
  const { Page } = TABS.find((t) => t.id === tab);

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand"><Logo size={32} /><span>RustWallet</span></div>
        <nav aria-label="Main">
          {TABS.map((t) => (
            <a key={t.id} href={`#/${t.id}`} className={`nav-item ${tab === t.id ? "active" : ""}`} aria-current={tab === t.id ? "page" : undefined}>
              <Icon name={t.icon} /> {t.label}
            </a>
          ))}
        </nav>
        <div className="account">
          <Avatar address={status.address} size={38} />
          <div className="account-text">
            <span className="muted small">My address</span>
            <span className="mono small">{short(status.address, 8, 4)}</span>
          </div>
          <CopyButton text={status.address} label="" />
        </div>
      </aside>

      <div className="main">
        <header className="topbar">
          <div className="brand mobile-only"><Logo size={28} /><span>RustWallet</span></div>
          <LockChip />
        </header>
        {offline && <div className="offline">Connection to the wallet server lost. Retrying…</div>}
        <div className="content" key={tab}><Page /></div>
      </div>

      <nav className="tabbar" aria-label="Main">
        {TABS.map((t) => (
          <a key={t.id} href={`#/${t.id}`} className={tab === t.id ? "active" : ""} aria-current={tab === t.id ? "page" : undefined}>
            <Icon name={t.icon} size={22} />
            <span>{t.label}</span>
          </a>
        ))}
      </nav>
      <Toasts toasts={toasts} dismiss={dismissToast} />
    </div>
  );
}

export default function App() {
  const { status, offline, refreshStatus, toasts, dismissToast } = useWallet();
  const [screen, setScreen] = useState("welcome"); // no wallet yet: welcome | create | restore
  const [forgot, setForgot] = useState(false); // locked: show restore instead of unlock
  const [seedWords, setSeedWords] = useState(null); // set right after creating a wallet

  let view;
  if (!status) {
    view = offline ? (
      <GateFrame title="Can't reach the wallet" subtitle="Start the server in your project folder, then retry:">
        <pre className="code">cargo run -- serve</pre>
        <Button onClick={refreshStatus}>Retry</Button>
      </GateFrame>
    ) : (
      <div className="splash"><Spinner size={28} /></div>
    );
  } else if (seedWords) {
    view = <SeedBackup words={seedWords} onDone={() => { setSeedWords(null); refreshStatus(); }} />;
  } else if (!status.wallet_exists) {
    view =
      screen === "create" ? <CreateWallet onCreated={setSeedWords} onBack={() => setScreen("welcome")} />
      : screen === "restore" ? <Restore onBack={() => setScreen("welcome")} />
      : <Welcome go={setScreen} />;
  } else if (!status.unlocked) {
    view = forgot ? <Restore replace onBack={() => setForgot(false)} /> : <Unlock onForgot={() => setForgot(true)} />;
  } else {
    return <Shell />;
  }
  return (
    <>
      {view}
      <Toasts toasts={toasts} dismiss={dismissToast} />
    </>
  );
}
