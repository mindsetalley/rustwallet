import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { get } from "./api.js";

const Ctx = createContext(null);
export const useWallet = () => useContext(Ctx);

/** Single source of truth: polls the Rust server and shares status, balance, history, alerts. */
export function WalletProvider({ children }) {
  const [status, setStatus] = useState(null);
  const [offline, setOffline] = useState(false);
  const [balance, setBalance] = useState(null);
  const [history, setHistory] = useState(null);
  const [rate, setRate] = useState(null);
  const [contacts, setContacts] = useState([]);
  const [toasts, setToasts] = useState([]);
  const contactsRef = useRef([]);
  contactsRef.current = contacts;
  const [lockAt, setLockAt] = useState(0); // ms timestamp when auto-lock will fire

  const toastId = useRef(0);
  const cursor = useRef(null); // last alert id we have seen
  const wasUnlocked = useRef(false);
  const lastPing = useRef(0);
  const unlocked = !!status?.unlocked;

  const dismissToast = useCallback((id) => setToasts((t) => t.filter((x) => x.id !== id)), []);
  const toast = useCallback(
    (kind, message) => {
      const id = ++toastId.current;
      setToasts((t) => [...t.slice(-3), { id, kind, message }]);
      setTimeout(() => dismissToast(id), 6500);
    },
    [dismissToast]
  );

  const refreshStatus = useCallback(async () => {
    try {
      const s = await get("/status");
      setStatus(s);
      setOffline(false);
      if (s.unlocked && s.seconds_until_lock != null) setLockAt(Date.now() + s.seconds_until_lock * 1000);
      return s;
    } catch {
      setOffline(true);
      return null;
    }
  }, []);

  const reloadContacts = useCallback(async () => {
    try {
      setContacts((await get("/contacts")).contacts);
    } catch {
      /* locked */
    }
  }, []);

  const refreshData = useCallback(async () => {
    const [b, h, r, c] = await Promise.allSettled([
      get("/balance"),
      get("/history"),
      get("/rate"),
      get("/contacts"),
    ]);
    if (b.status === "fulfilled") setBalance(b.value);
    if (h.status === "fulfilled") setHistory(h.value.items);
    if (r.status === "fulfilled") setRate(r.value);
    if (c.status === "fulfilled") setContacts(c.value.contacts);
  }, []);

  const refresh = useCallback(() => Promise.all([refreshStatus(), refreshData()]), [refreshStatus, refreshData]);

  // Status poll (also notices auto-lock)
  useEffect(() => {
    refreshStatus();
    const t = setInterval(refreshStatus, 2000);
    return () => clearInterval(t);
  }, [refreshStatus]);

  // React to locking / unlocking
  useEffect(() => {
    if (unlocked) {
      refreshData();
    } else {
      if (wasUnlocked.current) toast("lock", "Wallet locked");
      setBalance(null);
      setHistory(null);
      setContacts([]);
      cursor.current = null;
    }
    wasUnlocked.current = unlocked;
  }, [unlocked, refreshData, toast]);

  // Data refresh + activity alerts while unlocked
  useEffect(() => {
    if (!unlocked) return;
    const dataTimer = setInterval(refreshData, 6000);
    const pollEvents = async () => {
      try {
        const r = await get(`/events${cursor.current != null ? `?since=${cursor.current}` : ""}`);
        const first = cursor.current == null;
        cursor.current = r.last_id;
        if (!first && r.events.length) {
          r.events.forEach((e) => {
            const c = contactsRef.current.find((x) => x.address === e.counterparty);
            const short = e.counterparty ? `${e.counterparty.slice(0, 8)}…${e.counterparty.slice(-4)}` : "";
            toast(e.kind, c ? e.message.replace(short, c.name) : e.message);
          });
          refreshData();
        }
      } catch {
        /* locked or offline; status poll handles it */
      }
    };
    pollEvents(); // sets the baseline immediately, so nothing that happens right after unlock is missed
    const eventTimer = setInterval(pollEvents, 3000);
    return () => {
      clearInterval(dataTimer);
      clearInterval(eventTimer);
    };
  }, [unlocked, refreshData, toast]);

  // Using the app counts as activity. Polling doesn't, so tell the server when the user is active.
  useEffect(() => {
    if (!unlocked) return;
    const ping = () => {
      const now = Date.now();
      if (now - lastPing.current < 15000) return;
      lastPing.current = now;
      get("/settings").catch(() => {});
      if (status?.auto_lock_secs) setLockAt(now + status.auto_lock_secs * 1000);
    };
    const evts = ["pointerdown", "keydown", "wheel", "touchstart"];
    evts.forEach((e) => window.addEventListener(e, ping, { passive: true }));
    return () => evts.forEach((e) => window.removeEventListener(e, ping));
  }, [unlocked, status?.auto_lock_secs]);

  const value = {
    status, offline, unlocked, balance, history, rate, contacts, toasts, lockAt,
    toast, dismissToast, refresh, refreshStatus, refreshData, reloadContacts,
  };
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useCountdown(targetMs) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, []);
  return Math.max(0, Math.round((targetMs - now) / 1000));
}
