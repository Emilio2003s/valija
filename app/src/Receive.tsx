import { useCallback, useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { api, type BoxStatus, type Item } from "./api";
import { explain, type Strings } from "./i18n";
import { Copy, TorBar, kb } from "./parts";

export default function Receive({ t }: { t: Strings }) {
  const [st, setSt] = useState<BoxStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [boxError, setBoxError] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [pass, setPass] = useState("");
  const [pass2, setPass2] = useState("");
  const [items, setItems] = useState<Item[]>([]);
  const [note, setNote] = useState<string | null>(null);
  const [replyTo, setReplyTo] = useState<string | null>(null);
  const [replyText, setReplyText] = useState("");
  const [confirmDelete, setConfirmDelete] = useState<string | null>(null);

  const refresh = useCallback(() => api.mailboxStatus().then(setSt), []);
  useEffect(() => {
    refresh();
  }, [refresh]);

  // If the onion service stops, say so instead of still showing "published".
  useEffect(() => {
    const un = listen<string>("mailbox-error", () => {
      setBoxError(t.err.mailboxDown);
      refresh();
    });
    return () => {
      un.then((f) => f());
    };
  }, [refresh, t]);

  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    setNote(null);
    try {
      await f();
    } catch (e) {
      setError(explain(e, t));
    } finally {
      setBusy(false);
      refresh();
    }
  };

  const publish = async () => {
    setOpening(true);
    setBoxError(null);
    try {
      await api.mailboxOpen();
    } catch (e) {
      setBoxError(explain(e, t));
    } finally {
      setOpening(false);
      refresh();
    }
  };

  // New submissions appear on their own while the inbox is unlocked.
  useEffect(() => {
    if (!st?.unlocked) return;
    const load = () => api.mailboxList().then(setItems).catch(() => {});
    load();
    const id = setInterval(load, 5000);
    return () => clearInterval(id);
  }, [st?.unlocked]);

  if (!st) return null;

  if (!st.exists)
    return (
      <section className="flow">
        <form
          className="card"
          onSubmit={(e) => {
            e.preventDefault();
            if (pass !== pass2) return setError(t.passMismatch);
            run(async () => {
              await api.mailboxCreate(name, pass);
              setPass("");
              setPass2("");
            });
          }}
        >
          <h1>{t.createTitle}</h1>
          <p className="help">{t.createHelp}</p>
          <label className="label" htmlFor="bn">{t.boxName}</label>
          <input id="bn" className="input" value={name} onChange={(e) => setName(e.target.value)} placeholder={t.boxNamePlaceholder} required />
          <label className="label" htmlFor="p1">{t.pass}</label>
          <input id="p1" className="input" type="password" value={pass} onChange={(e) => setPass(e.target.value)} minLength={12} required autoComplete="new-password" aria-describedby="p1-help" />
          <p className="help" id="p1-help">{t.passHelp}</p>
          <label className="label" htmlFor="p2">{t.pass2}</label>
          <input id="p2" className="input" type="password" value={pass2} onChange={(e) => setPass2(e.target.value)} minLength={12} required autoComplete="new-password" />
          <div className="actions">
            <button className="btn btn-primary" disabled={busy || !name.trim() || pass.length < 12}>
              {t.create}
            </button>
          </div>
          {error && <p className="error" role="alert">{error}</p>}
        </form>
      </section>
    );

  return (
    <section className="flow">
      <div className="card">
        <p className="eyebrow">{t.boxTitle}</p>
        <h1>{st.name}</h1>
        {!st.onion ? (
          <>
            <div className="actions">
              <button className="btn btn-primary" disabled={opening} onClick={publish}>
                {t.openBox}
              </button>
            </div>
            {opening && <TorBar role="mailbox" t={t} idle={t.opening} />}
          </>
        ) : (
          <div className="published">
            <span className="pill">{t.open}</span>
            <p className="label">{t.address}</p>
            <p className="code mono break">{st.onion}</p>
            <Copy text={st.onion} t={t} />
            <p className="label">{t.codeLabel}</p>
            <ol className="code-grid" aria-label={t.codeLabel}>
              {st.code?.split("-").map((w, i) => <li key={i}>{w}</li>)}
            </ol>
            <p className="help">{t.publish}</p>
          </div>
        )}
        {boxError && <p className="error" role="alert">{boxError}</p>}
      </div>

      <div className="card">
        {!st.unlocked ? (
          <form
            onSubmit={(e) => {
              e.preventDefault();
              run(async () => {
                await api.mailboxUnlock(pass);
                setPass("");
              });
            }}
          >
            <h2>{t.unlockTitle}</h2>
            <div className="row">
              <input className="input" type="password" value={pass} onChange={(e) => setPass(e.target.value)} placeholder={t.pass} aria-label={t.pass} autoComplete="current-password" />
              <button className="btn btn-primary" disabled={busy || !pass}>{t.unlock}</button>
            </div>
          </form>
        ) : (
          <>
            <div className="inbox-head">
              <h2>{t.inbox(items.length)}</h2>
              <button className="btn btn-small" onClick={() => run(async () => (await api.mailboxLock(), setItems([])))}>
                {t.lock}
              </button>
            </div>
            <ul className="inbox">
              {items.map((it) => (
                <li key={it.id} className="parcel">
                  <p className="parcel-msg">{it.message.trim() || t.noMessage}</p>
                  {it.files.length > 0 && (
                    <ul className="parcel-files">
                      {it.files.map(([n, s], i) => (
                        <li key={`${n}-${i}`}><span className="mono">{n}</span> · {kb(s)}</li>
                      ))}
                    </ul>
                  )}
                  {confirmDelete === it.id ? (
                    <div className="actions actions-left" role="alert">
                      <span className="danger-text">{t.deleteSure}</span>
                      <button
                        className="btn btn-small btn-danger"
                        onClick={() =>
                          run(async () => {
                            await api.mailboxDelete(it.id);
                            setItems((x) => x.filter((y) => y.id !== it.id));
                            setConfirmDelete(null);
                          })
                        }
                      >
                        {t.deleteYes}
                      </button>
                      <button className="btn btn-small" onClick={() => setConfirmDelete(null)}>{t.deleteNo}</button>
                    </div>
                  ) : (
                    <div className="actions actions-left">
                      <button
                        className="btn btn-small"
                        onClick={() =>
                          run(async () => {
                            const folder = await open({ directory: true });
                            if (typeof folder === "string") setNote(t.savedTo(await api.mailboxSave(it.id, folder)));
                          })
                        }
                      >
                        {t.save}
                      </button>
                      {it.can_reply ? (
                        <button className="btn btn-small" onClick={() => (setReplyTo(it.id), setReplyText(""))}>{t.reply}</button>
                      ) : (
                        <span className="help small">{t.noReply}</span>
                      )}
                      <span className="spacer" />
                      <button className="link danger" onClick={() => setConfirmDelete(it.id)}>
                        {t.delete}
                      </button>
                    </div>
                  )}
                  {replyTo === it.id && (
                    <form
                      className="stack"
                      onSubmit={(e) => {
                        e.preventDefault();
                        run(async () => {
                          await api.mailboxReply(it.id, replyText);
                          setReplyTo(null);
                          setNote(t.replied);
                        });
                      }}
                    >
                      <textarea className="input" rows={3} value={replyText} onChange={(e) => setReplyText(e.target.value)} placeholder={t.replyPlaceholder} aria-label={t.reply} autoFocus />
                      <div className="actions actions-left">
                        <button className="btn btn-primary btn-small" disabled={busy || !replyText.trim()}>{t.sendReply}</button>
                      </div>
                    </form>
                  )}
                </li>
              ))}
            </ul>
          </>
        )}
        {note && <p className="note" role="status">{note}</p>}
        {error && <p className="error" role="alert">{error}</p>}
      </div>
    </section>
  );
}
