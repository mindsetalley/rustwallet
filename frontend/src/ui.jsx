import { useEffect, useId, useRef, useState } from "react";
import { avatarGradient } from "./format.js";

const ICONS = {
  home: <path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z" />,
  send: <path d="M7 17 17 7M8 7h9v9" />,
  receive: <path d="M17 7 7 17M16 17H7V8" />,
  cube: <path d="M12 2 3 7v10l9 5 9-5V7zM3 7l9 5 9-5M12 12v10" />,
  shield: <path d="M12 2 4 5v6c0 5 3.4 9.3 8 11 4.6-1.7 8-6 8-11V5zM9 12l2 2 4-4" />,
  lock: <path d="M6 11V8a6 6 0 0 1 12 0v3M5 11h14v10H5z" />,
  copy: (
    <>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5 15V6a2 2 0 0 1 2-2h9" />
    </>
  ),
  check: <path d="M5 12.5 10 17.5 19 7" />,
  x: <path d="M6 6l12 12M18 6 6 18" />,
  plus: <path d="M12 5v14M5 12h14" />,
  trash: <path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />,
  eye: (
    <>
      <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
  zap: <path d="M13 2 4 14h7l-1 8 9-12h-7z" />,
  alert: <path d="M12 3 2 20h20zM12 10v5M12 18h.01" />,
  users: (
    <>
      <circle cx="9" cy="8" r="3.5" />
      <path d="M2.5 20c.6-3.5 3.2-5.5 6.5-5.5s5.9 2 6.5 5.5M16 4.6a3.5 3.5 0 0 1 0 6.8M18 14.6c2 .7 3.2 2.5 3.5 5" />
    </>
  ),
  clock: (
    <>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 7v5l3 2" />
    </>
  ),
  key: (
    <>
      <circle cx="8" cy="15" r="4" />
      <path d="M11 12l9-9M16 7l3 3" />
    </>
  ),
};

export function Icon({ name, size = 20, className = "" }) {
  return (
    <svg
      className={`icon ${className}`}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {ICONS[name]}
    </svg>
  );
}

export function Logo({ size = 30 }) {
  const id = "lg" + useId().replace(/:/g, "");
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
      <defs>
        <linearGradient id={id} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#7c5cff" />
          <stop offset="1" stopColor="#3dd6f5" />
        </linearGradient>
      </defs>
      <rect width="32" height="32" rx="9" fill={`url(#${id})`} />
      <path d="M9 16l7-7 7 7-7 7z" fill="#fff" fillOpacity=".95" />
    </svg>
  );
}

export const Spinner = ({ size = 18 }) => <span className="spinner" style={{ width: size, height: size }} />;

export function Button({ variant = "primary", size, busy, children, className = "", ...rest }) {
  return (
    <button
      className={`btn ${variant} ${size === "sm" ? "sm" : ""} ${className}`}
      disabled={busy || rest.disabled}
      {...rest}
    >
      {busy ? <Spinner size={16} /> : children}
    </button>
  );
}

export const Card = ({ title, action, children, className = "" }) => (
  <section className={`card ${className}`}>
    {(title || action) && (
      <header className="card-head">
        <h3>{title}</h3>
        {action}
      </header>
    )}
    {children}
  </section>
);

export function Field({ label, hint, error, children }) {
  return (
    <label className="field">
      {label && <span className="label">{label}</span>}
      {children}
      {error ? <span className="hint err">{error}</span> : hint && <span className="hint">{hint}</span>}
    </label>
  );
}

export const Alert = ({ kind = "error", children }) =>
  children ? (
    <div className={`alert ${kind}`} role={kind === "error" ? "alert" : "status"}>
      <Icon name={kind === "error" || kind === "warn" ? "alert" : "check"} size={18} />
      <div>{children}</div>
    </div>
  ) : null;

export function Modal({ title, onClose, children, wide }) {
  useEffect(() => {
    const onKey = (e) => e.key === "Escape" && onClose?.();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose?.()}>
      <div className={`modal ${wide ? "wide" : ""}`} role="dialog" aria-modal="true" aria-label={title}>
        <header className="modal-head">
          <h3>{title}</h3>
          <button className="icon-btn" onClick={onClose} aria-label="Close">
            <Icon name="x" />
          </button>
        </header>
        {children}
      </div>
    </div>
  );
}

export function CopyButton({ text, label = "Copy", size }) {
  const [done, setDone] = useState(false);
  const timer = useRef();
  useEffect(() => () => clearTimeout(timer.current), []);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const t = document.createElement("textarea");
      t.value = text;
      document.body.appendChild(t);
      t.select();
      document.execCommand("copy");
      t.remove();
    }
    setDone(true);
    timer.current = setTimeout(() => setDone(false), 1500);
  };
  return (
    <Button variant="ghost" size={size || "sm"} onClick={copy} type="button">
      <Icon name={done ? "check" : "copy"} size={16} />
      {done ? "Copied" : label}
    </Button>
  );
}

export const Avatar = ({ address, size = 36 }) => (
  <span className="avatar" style={{ width: size, height: size, background: avatarGradient(address) }} />
);

export const Badge = ({ kind = "muted", children }) => <span className={`badge ${kind}`}>{children}</span>;

export const Empty = ({ icon = "clock", children }) => (
  <div className="empty">
    <Icon name={icon} size={28} />
    <p>{children}</p>
  </div>
);

export function Toasts({ toasts, dismiss }) {
  return (
    <div className="toasts" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.kind}`} onClick={() => dismiss(t.id)}>
          <Icon
            name={t.kind.startsWith("received") ? "receive" : t.kind.startsWith("sent") ? "send" : t.kind === "mined" ? "zap" : t.kind === "error" ? "alert" : t.kind === "lock" ? "lock" : "check"}
            size={18}
          />
          <span>{t.message}</span>
        </div>
      ))}
    </div>
  );
}
