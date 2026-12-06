import { useEffect, useRef, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type FileView, type MailboxView, type Warning } from "./api";
import { explain, validAddress, type Strings } from "./i18n";
import { Seal, Steps, Tag, TorBar, kb } from "./parts";

type Props = {
  t: Strings;
  onHome: () => void;
  startAtReplies?: boolean;
  /** Tells the app whether leaving now would lose something (a send in progress or an unsaved codename). */
  onGuard: (locked: boolean) => void;
};

type Cloud = Extract<Warning, { kind: "cloud_folder" }>;

export default function Send({ t, onHome, startAtReplies, onGuard }: Props) {
  const [step, setStep] = useState(startAtReplies ? 5 : 0);
  const [address, setAddress] = useState("");
  const [box, setBox] = useState<MailboxView | null>(null);
  const [codeOk, setCodeOk] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [managed, setManaged] = useState<string | null>(null);
  const [clouds, setClouds] = useState<Cloud[]>([]);
  const [files, setFiles] = useState<FileView[]>([]);
  const [message, setMessage] = useState("");
  const [neutral, setNeutral] = useState(true);
  const [anyway, setAnyway] = useState(false);
  const [phrase, setPhrase] = useState("");
  const [acked, setAcked] = useState(false);
  const [stamped, setStamped] = useState(false);
  const [replies, setReplies] = useState<string[] | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  // Move focus to each step's title so keyboard and screen-reader users follow along.
  useEffect(() => {
    heading.current?.focus();
    setError(null);
  }, [step]);

  useEffect(() => {
    onGuard((step === 3 && busy) || (step === 4 && !acked));
  }, [step, busy, acked, onGuard]);

  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(explain(e, t));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (step === 1) api.deviceCheck().then((w) => setManaged(w.find((x) => x.kind === "managed")?.evidence ?? null));
  }, [step]);

  const pick = () =>
    run(async () => {
      const chosen = await open({ multiple: true, directory: false });
      if (!chosen) return;
      const [list, w] = await api.addFiles(Array.isArray(chosen) ? chosen : [chosen]);
      setFiles(list);
      const found = w.filter((x): x is Cloud => x.kind === "cloud_folder");
      setClouds((old) => [...old, ...found.filter((n) => !old.some((o) => o.file === n.file))]);
    });

  const remove = (i: number) =>
    run(async () => {
      const list = await api.removeFile(i);
      setFiles(list);
      if (!list.length) setClouds([]);
    });

  const unclean = files.filter((f) => f.status.status === "unsupported" || f.status.status === "failed");
  const addrOk = validAddress(address);
  const words = phrase.trim().split(/\s+/).filter(Boolean).length;

  return (
    <section className="flow">
      {step < 5 && <Steps labels={t.steps} at={step} label={t.stepsLabel} />}

      {step === 0 && (
        <div className="card">
          <h1 ref={heading} tabIndex={-1}>{t.addrTitle}</h1>
          <p className="help" id="addr-help">{t.addrHelp}</p>
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              if (addrOk) run(async () => setBox(await api.lookup(address.trim())));
            }}
          >
            <input
              className="input mono"
              value={address}
              onChange={(e) => (setAddress(e.target.value), setBox(null), setCodeOk(false))}
              placeholder={t.addrPlaceholder}
              aria-label={t.addrTitle}
              aria-describedby="addr-help"
              spellCheck={false}
              autoFocus
            />
            <button className="btn btn-primary" disabled={busy || !addrOk}>
              {t.connect}
            </button>
          </form>
          {address.trim().length >= 10 && !addrOk && <p className="help warn">{t.addrInvalid}</p>}
          {busy && !box && <TorBar role="source" t={t} idle={t.searching} />}
          {error && <p className="error" role="alert">{error}</p>}
          {box && (
            <div className="found">
              <p className="found-name">
                {t.found}: <strong>{box.name}</strong>
              </p>
              <p className="label">{t.codeLabel}</p>
              <ol className="code-grid" aria-label={t.codeLabel}>
                {box.code.split("-").map((w, i) => <li key={i}>{w}</li>)}
              </ol>
              <p className="help">{t.codeHelp}</p>
              <label className="check">
                <input type="checkbox" checked={codeOk} onChange={(e) => setCodeOk(e.target.checked)} />
                {t.codeMatches}
              </label>
              <div className="actions">
                <button className="btn" onClick={onHome}>
                  {t.back}
                </button>
                <button className="btn btn-primary" disabled={!codeOk} onClick={() => setStep(1)}>
                  {t.continue}
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {step === 1 && (
        <div className="card">
          <h1 ref={heading} tabIndex={-1}>{t.deviceTitle}</h1>
          {managed ? (
            <div className="alert" role="alert">
              <strong>{t.managed}</strong>
              <p>{t.managedHelp}</p>
              <p className="mono small">{managed}</p>
            </div>
          ) : (
            <div className="calm">
              <p>{t.deviceOk}</p>
              <p className="help">{t.deviceOkNote}</p>
            </div>
          )}
          <div className="actions">
            <button className="btn" onClick={() => setStep(0)}>
              {t.back}
            </button>
            <button className="btn btn-primary" onClick={() => setStep(2)}>
              {t.continue}
            </button>
          </div>
        </div>
      )}

      {step === 2 && (
        <div className="card">
          <h1 ref={heading} tabIndex={-1}>{t.filesTitle}</h1>
          <button className="btn" onClick={pick} disabled={busy}>
            {t.pick}
          </button>
          {files.length > 0 && (
            <ul className="files">
              {files.map((f, i) => (
                <li key={`${f.name}-${i}`} className={`file is-${f.status.status}`}>
                  <span className="file-name mono">{f.name}</span>
                  <span className="file-size">{kb(f.size)}</span>
                  <span className="file-status">{f.status.status === "cleaned" ? t.st.cleaned(f.status.removed) : t.st[f.status.status]}</span>
                  <button className="link" onClick={() => remove(i)} aria-label={`${t.remove} ${f.name}`}>
                    {t.remove}
                  </button>
                </li>
              ))}
            </ul>
          )}
          {clouds.map((c) => (
            <div className="alert" key={c.file} role="alert">
              <strong>{t.cloud(c.file, c.service)}</strong>
              <p>{t.cloudHelp}</p>
            </div>
          ))}
          {unclean.length > 0 && (
            <div className="alert" role="alert">
              <strong>{t.notClean}</strong>
              <label className="check">
                <input type="checkbox" checked={anyway} onChange={(e) => setAnyway(e.target.checked)} />
                {t.sendAnyway}
              </label>
            </div>
          )}
          <label className="label" htmlFor="msg">
            {t.messageLabel}
          </label>
          <textarea id="msg" className="input" rows={4} value={message} onChange={(e) => setMessage(e.target.value)} placeholder={t.messagePlaceholder} />
          <label className="check">
            <input type="checkbox" checked={neutral} onChange={(e) => setNeutral(e.target.checked)} />
            <span>
              {t.neutral}
              <small className="help block">{t.neutralHint}</small>
            </span>
          </label>
          {error && <p className="error" role="alert">{error}</p>}
          <div className="actions">
            <button className="btn" onClick={() => setStep(1)}>
              {t.back}
            </button>
            <button
              className="btn btn-primary"
              disabled={(!files.length && !message.trim()) || (unclean.length > 0 && !anyway)}
              onClick={() => setStep(3)}
            >
              {t.continue}
            </button>
          </div>
        </div>
      )}

      {step === 3 && (
        <div className="card card-seal">
          <h1 ref={heading} tabIndex={-1}>{t.sealTitle}</h1>
          <p className="help">{t.sealHelp}</p>
          <div className="seal-stage">
            <div className="envelope">
              <span className="envelope-to">{box?.name}</span>
              <span className="envelope-n">{files.length ? `${files.length} × ${files.map((f) => f.name.split(".").pop()).join(" · ")}` : "✉"}</span>
            </div>
            <Seal stamped={stamped} />
          </div>
          {busy && <p className="help" role="status">{t.sealing}</p>}
          {error && <p className="error" role="alert">{error}</p>}
          <div className="actions">
            <button className="btn" onClick={() => setStep(2)} disabled={busy}>
              {t.back}
            </button>
            <button
              className="btn btn-wax"
              disabled={busy}
              onClick={() =>
                run(async () => {
                  setStamped(true);
                  const r = await api.send(address.trim(), message, neutral, box?.code ?? "", anyway);
                  setPhrase(r.codename);
                  setFiles([]);
                  setClouds([]);
                  setAnyway(false);
                  setMessage("");
                  setStep(4);
                }).finally(() => setStamped(false))
              }
            >
              {t.sealBtn}
            </button>
          </div>
        </div>
      )}

      {step === 4 && (
        <div className="card">
          <h1 ref={heading} tabIndex={-1}>{t.sentTitle}</h1>
          <p className="label">{t.phraseLabel}</p>
          <Tag phrase={phrase} label={t.phraseLabel} />
          <p className="help">{t.phraseHelp}</p>
          <p className="help">{t.phraseEach}</p>
          <label className="check">
            <input type="checkbox" checked={acked} onChange={(e) => setAcked(e.target.checked)} />
            {t.phraseAck}
          </label>
          <div className="actions">
            <button className="btn" disabled={!acked} onClick={() => (setPhrase(""), setAcked(false), setStep(5))}>
              {t.readReplies}
            </button>
            <button className="btn btn-primary" disabled={!acked} onClick={() => (setPhrase(""), setAcked(false), setStep(2))}>
              {t.newSend}
            </button>
          </div>
        </div>
      )}

      {step === 5 && (
        <div className="card">
          <h1 ref={heading} tabIndex={-1}>{t.repliesTitle}</h1>
          <p className="help">{t.repliesHelp}</p>
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              run(async () => setReplies(await api.replies(address.trim(), phrase)));
            }}
          >
            <input className="input mono" value={address} onChange={(e) => setAddress(e.target.value)} placeholder={t.addrPlaceholder} aria-label={t.addrTitle} spellCheck={false} />
            <input className="input" value={phrase} onChange={(e) => setPhrase(e.target.value)} placeholder={t.phrasePlaceholder} aria-label={t.phraseLabel} spellCheck={false} autoComplete="off" />
            {words > 0 && words !== 7 && <p className="help warn">{t.needSeven}</p>}
            {address.trim().length >= 10 && !addrOk && <p className="help warn">{t.addrInvalid}</p>}
            <div className="actions">
              <button type="button" className="btn" onClick={onHome}>
                {t.back}
              </button>
              <button className="btn btn-primary" disabled={busy || !addrOk || words !== 7}>
                {t.check}
              </button>
            </div>
          </form>
          {busy && <TorBar role="source" t={t} idle={t.searching} />}
          {error && <p className="error" role="alert">{error}</p>}
          {replies &&
            (replies.length === 0 ? (
              <p className="help" role="status">{t.noReplies}</p>
            ) : (
              <ul className="replies">
                {replies.map((r, i) => (
                  <li key={i}>{r}</li>
                ))}
              </ul>
            ))}
        </div>
      )}
    </section>
  );
}
