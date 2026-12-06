import { useCallback, useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent } from "react";
import { initialLang, strings, type Lang } from "./i18n";
import { Icon, Orbit, Seal } from "./parts";
import Send from "./Send";
import Receive from "./Receive";
import Clean from "./Clean";

type Role = "home" | "send" | "replies" | "receive" | "clean";

/** Glass surfaces catch the light where the pointer is. */
function sheen(e: PointerEvent<HTMLElement>) {
  const el = (e.target as HTMLElement).closest<HTMLElement>(".card, .role");
  if (!el) return;
  const r = el.getBoundingClientRect();
  el.style.setProperty("--mx", `${e.clientX - r.left}px`);
  el.style.setProperty("--my", `${e.clientY - r.top}px`);
}

export default function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [role, setRole] = useState<Role>("home");
  // While a package is being sent or a new codename is on screen, leaving would lose it.
  const [locked, setLocked] = useState(false);
  const guard = useCallback((l: boolean) => setLocked(l), []);
  const t = strings[lang];
  const go = (r: Role) => {
    if (locked) return;
    setRole(r);
  };
  const home = () => {
    setLocked(false);
    setRole("home");
  };
  const choose = (next: Lang) => {
    localStorage.setItem("lang", next);
    document.documentElement.lang = next;
    setLang(next);
  };
  const title = { home: "Valija", send: t.navSend, replies: t.navReplies, receive: t.navBox, clean: t.navClean }[role];

  // The selection in the sidebar glides from one item to the next.
  const nav = useRef<HTMLElement>(null);
  const [mark, setMark] = useState<{ top: number; height: number } | null>(null);
  useLayoutEffect(() => {
    const box = nav.current;
    const on = box?.querySelector<HTMLElement>(".nav-item.is-on");
    if (!box || !on) return setMark(null);
    // Layout offsets, not screen rectangles, so the entrance animation does not skew it.
    let top = 0;
    for (let el: HTMLElement | null = on; el && el !== box; el = el.offsetParent as HTMLElement | null) top += el.offsetTop;
    setMark({ top, height: on.offsetHeight });
  }, [role, lang]);

  // Called as a function, not as <Item />, so the list keeps its elements between renders.
  const Item = ({ r, icon, label }: { r: Role; icon: "send" | "replies" | "box" | "sparkles"; label: string }) => (
    <li>
      <button type="button" className={`nav-item ${role === r ? "is-on" : ""}`} onClick={() => go(r)} disabled={locked && role !== r} aria-current={role === r ? "page" : undefined}>
        <span className={`nav-icon nav-icon-${icon}`}><Icon name={icon} size={13} /></span>
        <span>{label}</span>
      </button>
    </li>
  );

  return (
    <div className="window" onPointerMove={sheen}>
      <div className="backdrop" aria-hidden="true">
        <span className="blob blob-a" />
        <span className="blob blob-b" />
        <span className="blob blob-c" />
        <span className="blob blob-d" />
      </div>
      <aside className="sidebar">
        <span className="sidebar-sheen" aria-hidden="true" />
        <div className="sidebar-drag" data-tauri-drag-region />
        <button type="button" className="brand" onClick={() => go("home")} disabled={locked}>
          <Seal stamped={false} size={24} still />
          <span>Valija</span>
        </button>
        <nav aria-label="Valija" ref={nav}>
          <span className="nav-mark" aria-hidden="true" style={mark ? { transform: `translateY(${mark.top}px)`, height: mark.height, opacity: 1 } : { opacity: 0 }} />
          <p className="nav-group">{t.navSource}</p>
          <ul>
            {Item({ r: "send", icon: "send", label: t.navSend })}
            {Item({ r: "replies", icon: "replies", label: t.navReplies })}
          </ul>
          <p className="nav-group">{t.navNewsroom}</p>
          <ul>
            {Item({ r: "receive", icon: "box", label: t.navBox })}
          </ul>
          <p className="nav-group">{t.navTools}</p>
          <ul>
            {Item({ r: "clean", icon: "sparkles", label: t.navClean })}
          </ul>
        </nav>
        <div className="sidebar-foot">
          <div className="segmented" role="group" aria-label="Idioma / Language">
            <span className="segmented-thumb" aria-hidden="true" style={{ transform: `translateX(${lang === "es" ? 0 : 100}%)` }} />
            {(["es", "en"] as const).map((l) => (
              <button key={l} type="button" className={lang === l ? "is-on" : ""} aria-pressed={lang === l} onClick={() => choose(l)}>
                {l.toUpperCase()}
              </button>
            ))}
          </div>
          <p className="foot-note">
            <span className="tor-dot" aria-hidden="true" />
            {t.footTor}
          </p>
        </div>
      </aside>

      <section className="content">
        <header className="toolbar" data-tauri-drag-region>
          <h1 className="toolbar-title" data-tauri-drag-region key={title}>{title}</h1>
        </header>
        <main className={`page page-${role}`} key={role}>
          {role === "home" && (
            <section className="home">
              <div className="hero">
                <Orbit />
                <Seal stamped size={92} />
              </div>
              <p className="eyebrow">{t.welcome}</p>
              <h2 className="home-tag" aria-label={t.tagline}>
                {t.tagline.split(" ").map((w, i) => (
                  <span key={i} className="word" style={{ "--i": i } as CSSProperties} aria-hidden="true">
                    {w}{" "}
                  </span>
                ))}
              </h2>
              <ul className="promises">
                {t.promises.map((p, i) => (
                  <li key={p} style={{ "--i": i } as CSSProperties}>
                    <Icon name={(["lock", "onion", "shield"] as const)[i]} size={13} />
                    {p}
                  </li>
                ))}
              </ul>
              <div className="roles">
                <button type="button" className="role role-send" onClick={() => go("send")}>
                  <span className="role-icon"><Icon name="send" size={22} /></span>
                  <span className="role-title">{t.roleSend}</span>
                  <span className="role-hint">{t.roleSendHint}</span>
                  <span className="role-go" aria-hidden="true"><Icon name="chevron" size={14} /></span>
                </button>
                <button type="button" className="role role-receive" onClick={() => go("receive")}>
                  <span className="role-icon"><Icon name="box" size={22} /></span>
                  <span className="role-title">{t.roleReceive}</span>
                  <span className="role-hint">{t.roleReceiveHint}</span>
                  <span className="role-go" aria-hidden="true"><Icon name="chevron" size={14} /></span>
                </button>
                <button type="button" className="role role-clean" onClick={() => go("clean")}>
                  <span className="role-icon"><Icon name="sparkles" size={22} /></span>
                  <span className="role-title">{t.roleClean}</span>
                  <span className="role-hint">{t.roleCleanHint}</span>
                  <span className="role-go" aria-hidden="true"><Icon name="chevron" size={14} /></span>
                </button>
              </div>
              <button type="button" className="link link-quiet" onClick={() => go("replies")}>
                <Icon name="replies" size={14} /> {t.haveCodename}
              </button>
            </section>
          )}
          {role !== "home" && (
            <header className={`page-head page-head-${role}`}>
              <span className="page-icon"><Icon name={role === "receive" ? "box" : role === "clean" ? "sparkles" : role} size={24} /></span>
              <div className="page-head-text">
                <h2>{title}</h2>
                <p>{{ send: t.roleSendHint, replies: t.repliesHint, receive: t.roleReceiveHint, clean: t.roleCleanHint }[role]}</p>
              </div>
              {role === "clean" ? (
                <span className="page-badge page-badge-offline"><Icon name="lock" size={11} />{lang === "es" ? "Sin conexión" : "Offline"}</span>
              ) : (
                <span className="page-badge"><span className="tor-dot" aria-hidden="true" />Tor</span>
              )}
            </header>
          )}
          {role === "send" && <Send t={t} onHome={home} onGuard={guard} />}
          {role === "replies" && <Send t={t} onHome={home} onGuard={guard} startAtReplies />}
          {role === "receive" && <Receive t={t} />}
          {role === "clean" && <Clean t={t} onSend={() => go("send")} />}
        </main>
      </section>
    </div>
  );
}
