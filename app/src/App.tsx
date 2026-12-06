import { useCallback, useState } from "react";
import { initialLang, strings, type Lang } from "./i18n";
import Send from "./Send";
import Receive from "./Receive";

type Role = "home" | "send" | "replies" | "receive";

export default function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const [role, setRole] = useState<Role>("home");
  // While a package is being sent or a new codename is on screen, leaving would lose it.
  const [locked, setLocked] = useState(false);
  const guard = useCallback((l: boolean) => setLocked(l), []);
  const home = () => {
    setLocked(false);
    setRole("home");
  };
  const t = strings[lang];
  const toggle = () => {
    const next = lang === "es" ? "en" : "es";
    localStorage.setItem("lang", next);
    document.documentElement.lang = next;
    setLang(next);
  };
  return (
    <div className="shell">
      <header className="top">
        <button type="button" className="wordmark" onClick={home} disabled={locked} aria-label="Valija">
          VALIJA
        </button>
        <button type="button" className="lang" onClick={toggle} aria-label={lang === "es" ? "English" : "Español"}>
          {t.lang}
        </button>
      </header>
      <main className="page">
        {role === "home" && (
          <section className="home">
            <p className="home-tag">{t.tagline}</p>
            <div className="roles">
              <button type="button" className="role role-send" onClick={() => setRole("send")}>
                <span className="role-title">{t.roleSend}</span>
                <span className="role-hint">{t.roleSendHint}</span>
              </button>
              <button type="button" className="role role-receive" onClick={() => setRole("receive")}>
                <span className="role-title">{t.roleReceive}</span>
                <span className="role-hint">{t.roleReceiveHint}</span>
              </button>
            </div>
            <button type="button" className="link" onClick={() => setRole("replies")}>
              {t.haveCodename}
            </button>
          </section>
        )}
        {role === "send" && <Send t={t} onHome={home} onGuard={guard} />}
        {role === "replies" && <Send t={t} onHome={home} onGuard={guard} startAtReplies />}
        {role === "receive" && <Receive t={t} />}
      </main>
    </div>
  );
}
