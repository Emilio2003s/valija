import { useEffect, useState, type CSSProperties } from "react";
import { onTor, type TorProgress } from "./api";
import type { Strings } from "./i18n";

/** The wax seal: drawn once, stamped when a package is sealed. */
export function Seal({ stamped, size = 120, still }: { stamped: boolean; size?: number; still?: boolean }) {
  return (
    <svg className={still ? "seal-mark" : `seal ${stamped ? "is-stamped" : ""}`} width={size} height={size} viewBox="0 0 120 120" aria-hidden="true">
      <path
        d="M60 6c6 0 9 5 15 6s11-3 16 1 3 10 7 15 10 6 11 12-4 10-3 16 6 10 3 15-9 6-12 11-2 11-8 14-11-1-17 1-9 7-16 7-10-5-16-7-12 2-17-1-4-10-8-14-10-5-12-11 3-10 3-16-6-10-3-15 9-6 12-11 2-11 8-14 11 1 17-1 9-7 16-7z"
        fill="var(--seal)"
      />
      <circle cx="60" cy="60" r="34" fill="none" stroke="rgb(0 0 0 / 0.22)" strokeWidth="3" />
      <path d="M44 46 L60 78 L76 46" fill="none" stroke="rgb(255 255 255 / 0.85)" strokeWidth="7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** The codename, written on a luggage tag. */
export function Tag({ phrase, label }: { phrase: string; label: string }) {
  return (
    <div className="tag" role="group" aria-label={label}>
      <span className="tag-eyelet" aria-hidden="true" />
      <ol className="tag-words">
        {phrase.split(" ").map((w, i) => (
          <li key={i} style={{ "--i": i } as CSSProperties}>{w}</li>
        ))}
      </ol>
    </div>
  );
}

/** Tor connection progress, reported by Arti while it bootstraps. */
export function TorBar({ role, t, idle }: { role: TorProgress["role"]; t: Strings; idle: string }) {
  const [p, setP] = useState<TorProgress | null>(null);
  useEffect(() => {
    const un = onTor((x) => x.role === role && setP(x));
    return () => {
      un.then((f) => f());
    };
  }, [role]);
  const pct = Math.round((p?.frac ?? 0) * 100);
  return (
    <div className={`torbar ${p?.blocked ? "is-blocked" : ""}`}>
      <span className="torbar-rings" aria-hidden="true"><i /><i /><i /></span>
      <div className="torbar-track">
        <div className="torbar-fill" style={{ width: `${Math.max(pct, 6)}%` }} />
      </div>
      {/* Announce the state, not every percentage. */}
      <div className="torbar-text">
      <span className="torbar-label" role="status">
        {p?.blocked ? t.torBlocked : p && p.frac < 1 ? `${role === "mailbox" ? t.opening : t.connecting}` : idle}
      </span>
      <span className="torbar-pct" aria-hidden="true">{p && p.frac < 1 ? ` ${pct}%` : ""}</span>
      </div>
    </div>
  );
}

export function Steps({ labels, at, label }: { labels: string[]; at: number; label: string }) {
  return (
    <ol className="steps" aria-label={label}>
      {labels.map((l, i) => (
        <li key={l} className={i === at ? "is-now" : i < at ? "is-done" : ""} aria-current={i === at ? "step" : undefined}>
          <span className="steps-n" aria-hidden="true">
            {i < at ? <svg width="10" height="10" viewBox="0 0 10 10"><path d="M2 5.2 4.2 7.4 8 3" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" /></svg> : i + 1}
          </span>
          <span className="steps-l">{l}</span>
        </li>
      ))}
    </ol>
  );
}

export function Copy({ text, t }: { text: string; t: Strings }) {
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      className="btn btn-small"
      onClick={() => {
        navigator.clipboard.writeText(text).then(() => {
          setDone(true);
          setTimeout(() => setDone(false), 1500);
        });
      }}
    >
      {done ? t.copied : t.copy}
    </button>
  );
}

export const kb = (n: number) => (n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`);

/** Line icons drawn in the spirit of SF Symbols (stroke follows the text colour). */
const paths = {
  send: "M4 12 20 4l-5 16-3.5-6.5L4 12Zm7.5 1.5L20 4",
  replies: "M5 6.5A2.5 2.5 0 0 1 7.5 4h9A2.5 2.5 0 0 1 19 6.5v6a2.5 2.5 0 0 1-2.5 2.5H11l-4 4v-4h0A2 2 0 0 1 5 13Z",
  box: "M4 13.5 6.2 6.3A2 2 0 0 1 8.1 5h7.8a2 2 0 0 1 1.9 1.3L20 13.5V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Zm0 0h4.5l1 2h5l1-2H20",
  lock: "M7 11V8a5 5 0 0 1 10 0v3M6 11h12v9H6Z",
  shield: "M12 3 5 6v5c0 4.5 3 8 7 10 4-2 7-5.5 7-10V6Z",
  onion: "M12 3c-1 2-6 5-6 11a6 6 0 0 0 12 0c0-6-5-9-6-11Zm0 5c-.6 1.5-3 3.5-3 7a3 3 0 0 0 6 0c0-3.5-2.4-5.5-3-7Z",
  chevron: "M9 5l7 7-7 7",
  sparkles: "M10 3.5 11.6 8l4.4 1.6-4.4 1.6L10 15.7l-1.6-4.5L4 9.6 8.4 8ZM17.5 13.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8Z",
  face: "M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16ZM9 10h.01M15 10h.01M9 14.5c1.6 1.5 4.4 1.5 6 0",
};

/** Tor's layers, turning slowly around the seal. */
export function Orbit() {
  return (
    <svg className="orbit" viewBox="0 0 300 300" aria-hidden="true">
      <defs>
        <linearGradient id="orbit-g" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="var(--accent)" stopOpacity="0.9" />
          <stop offset="0.5" stopColor="var(--wax)" stopOpacity="0.5" />
          <stop offset="1" stopColor="var(--accent)" stopOpacity="0" />
        </linearGradient>
      </defs>
      {[66, 96, 126, 146].map((r, i) => (
        <circle key={r} className={`orbit-ring orbit-ring-${i}`} cx="150" cy="150" r={r} fill="none" stroke="url(#orbit-g)" strokeWidth={i === 3 ? 0.8 : 1.2} strokeDasharray={i % 2 ? "2 7" : `${r * 2.2} ${r * 4}`} strokeLinecap="round" />
      ))}
      <circle className="orbit-spark" cx="150" cy="4" r="3" />
    </svg>
  );
}

export function Icon({ name, size = 18 }: { name: keyof typeof paths; size?: number }) {
  return (
    <svg className="icon" width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path d={paths[name]} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}
