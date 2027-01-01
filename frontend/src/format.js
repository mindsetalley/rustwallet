export const COIN = "RWC";

export const fmtCoins = (n) => Number(n ?? 0).toLocaleString("en-US");

export const fmtUsd = (n) =>
  Number(n ?? 0).toLocaleString("en-US", { style: "currency", currency: "USD" });

export const short = (a, head = 8, tail = 4) =>
  a && a.length > head + tail + 1 ? `${a.slice(0, head)}…${a.slice(-tail)}` : a ?? "";

export const isAddress = (a) => /^rw[0-9a-fA-F]{40}$/.test((a ?? "").trim());

export function ago(ts) {
  if (!ts) return "";
  const s = Math.max(0, Math.floor(Date.now() / 1000 - ts));
  if (s < 10) return "just now";
  if (s < 60) return `${s}s ago`;
  if (s < 3600) return `${Math.floor(s / 60)}m ago`;
  if (s < 86400) return `${Math.floor(s / 3600)}h ago`;
  return `${Math.floor(s / 86400)}d ago`;
}

export const fmtDate = (ts) => (ts ? new Date(ts * 1000).toLocaleString() : "—");

export function fmtClock(secs) {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${String(s).padStart(2, "0")}`;
}

// Two hues derived from the address, so every wallet gets its own gradient avatar
export function avatarGradient(address = "") {
  const h = (i) => parseInt(address.slice(2 + i * 4, 6 + i * 4) || "0", 16);
  const a = h(0) % 360;
  const b = (a + 40 + (h(1) % 120)) % 360;
  return `linear-gradient(135deg, hsl(${a} 80% 60%), hsl(${b} 80% 55%))`;
}
