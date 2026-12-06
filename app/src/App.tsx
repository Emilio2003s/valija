import { useCallback, useState } from "react";
import { initialLang, strings, type Lang } from "./i18n";
import { Icon, Seal } from "./parts";
import Send from "./Send";
import Receive from "./Receive";

type Role = "home" | "send" | "replies" | "receive";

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
  const title = { home: "Valija", send: t.navSend, replies: t.navReplies, receive: t.navBox }[role];

  const Item = ({ r, icon, label }: { r: Role; icon: "send" | "replies" | "box"; label: string }) => (
    <li>
      <button type="button" className={`nav-item ${role === r ? "is-on" : ""}`} onClick={() => go(r)} disabled={locked && role !== r} aria-current={role === r ? "page" : undefined}>
        <Icon name={icon} />
        <span>{label}</span>
      </button>
    </li>
  );

  return (
    <div className="window">
      <aside className="sidebar">
        <div className="sidebar-drag" data-tauri-drag-region />
        <button type="button" className="brand" onClick={() => go("home")} disabled={locked}>
          <Seal stamped={false} size={22} still />
          <span>Valija</span>
        </button>
        <nav aria-label="Valija">
          <p className="nav-group">{t.navSource}</p>
          <ul>
            <Item r="send" icon="send" label={t.navSend} />
            <Item r="replies" icon="replies" label={t.navReplies} />
          </ul>
          <p className="nav-group">{t.navNewsroom}</p>
          <ul>
            <Item r="receive" icon="box" label={t.navBox} />
          </ul>
        </nav>
        <div className="sidebar-foot">
          <div className="segmented" role="group" aria-label="Idioma / Language">
            {(["es", "en"] as const).map((l) => (
              <button key={l} type="button" className={lang === l ? "is-on" : ""} aria-pressed={lang === l} onClick={() => choose(l)}>
                {l.toUpperCase()}
              </button>
            ))}
          </div>
          <p className="foot-note">
            <Icon name="shield" size={13} /> {t.footTor}
          </p>
        </div>
      </aside>

      <section className="content">
        <header className="toolbar" data-tauri-drag-region>
          <h1 className="toolbar-title" data-tauri-drag-region>{title}</h1>
        </header>
        <main className="page" key={role}>
          {role === "home" && (
            <section className="home">
              <Seal stamped size={88} />
              <p className="eyebrow">{t.welcome}</p>
              <p className="home-tag">{t.tagline}</p>
              <div className="roles">
                <button type="button" className="role" onClick={() => go("send")}>
                  <span className="role-icon"><Icon name="send" size={22} /></span>
                  <span className="role-title">{t.roleSend}</span>
                  <span className="role-hint">{t.roleSendHint}</span>
                </button>
                <button type="button" className="role" onClick={() => go("receive")}>
                  <span className="role-icon"><Icon name="box" size={22} /></span>
                  <span className="role-title">{t.roleReceive}</span>
                  <span className="role-hint">{t.roleReceiveHint}</span>
                </button>
              </div>
              <button type="button" className="link" onClick={() => go("replies")}>
                {t.haveCodename}
              </button>
            </section>
          )}
          {role === "send" && <Send t={t} onHome={home} onGuard={guard} />}
          {role === "replies" && <Send t={t} onHome={home} onGuard={guard} startAtReplies />}
          {role === "receive" && <Receive t={t} />}
        </main>
      </section>
    </div>
  );
}
