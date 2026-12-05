import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type FileView, type MailboxView, type Warning } from "./api";
import type { Strings } from "./i18n";
import { Seal, Steps, Tag, TorBar, kb } from "./parts";

type Props = { t: Strings; onHome: () => void; startAtReplies?: boolean };

export default function Send({ t, onHome, startAtReplies }: Props) {
  const [step, setStep] = useState(startAtReplies ? 5 : 0);
  const [address, setAddress] = useState("");
  const [box, setBox] = useState<MailboxView | null>(null);
  const [codeOk, setCodeOk] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [warnings, setWarnings] = useState<Warning[]>([]);
  const [files, setFiles] = useState<FileView[]>([]);
  const [message, setMessage] = useState("");
  const [neutral, setNeutral] = useState(true);
  const [phrase, setPhrase] = useState("");
  const [acked, setAcked] = useState(false);
  const [stamped, setStamped] = useState(false);
  const [replies, setReplies] = useState<string[] | null>(null);

  const run = async (f: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await f();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (step === 1) api.deviceCheck().then((w) => setWarnings((old) => [...w, ...old.filter((x) => x.kind !== "managed")]));
  }, [step]);

  const pick = () =>
    run(async () => {
      const chosen = await open({ multiple: true, directory: false });
      if (!chosen) return;
      const [list, w] = await api.addFiles(Array.isArray(chosen) ? chosen : [chosen]);
      setFiles(list);
      const cloud = w.filter((x) => x.kind === "cloud_folder");
      if (cloud.length) setWarnings((old) => [...old, ...cloud]);
    });

  const managed = warnings.find((w) => w.kind === "managed");
  const clouds = warnings.filter((w): w is Extract<Warning, { kind: "cloud_folder" }> => w.kind === "cloud_folder");

  return (
    <section className="flow">
      {step < 5 && <Steps labels={t.steps} at={step} />}

      {step === 0 && (
        <div className="card">
          <h1>{t.addrTitle}</h1>
          <p className="help">{t.addrHelp}</p>
          <form
            className="row"
            onSubmit={(e) => {
              e.preventDefault();
              run(async () => setBox(await api.lookup(address)));
            }}
          >
            <input className="input mono" value={address} onChange={(e) => (setAddress(e.target.value), setBox(null), setCodeOk(false))} placeholder={t.addrPlaceholder} spellCheck={false} autoFocus />
            <button className="btn btn-primary" disabled={busy || address.trim().length < 20}>
              {t.connect}
            </button>
          </form>
          {busy && !box && <TorBar role="source" t={t} />}
          {box && (
            <div className="found">
              <p className="found-name">
                {t.found}: <strong>{box.name}</strong>
              </p>
              <p className="label">{t.codeLabel}</p>
              <p className="code mono">{box.code}</p>
              <p className="help">{t.codeHelp}</p>
              <label className="check">
                <input type="checkbox" checked={codeOk} onChange={(e) => setCodeOk(e.target.checked)} />
                {t.codeMatches}
              </label>
              <div className="actions">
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
          <h1>{t.deviceTitle}</h1>
          {managed ? (
            <div className="alert">
              <strong>{t.managed}</strong>
              <p>{t.managedHelp}</p>
              <p className="mono small">{managed.evidence}</p>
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
          <h1>{t.filesTitle}</h1>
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
                  <button className="link" onClick={() => api.removeFile(i).then(setFiles)}>
                    {t.remove}
                  </button>
                </li>
              ))}
            </ul>
          )}
          {clouds.map((c) => (
            <div className="alert" key={c.file}>
              <strong>{t.cloud(c.file, c.service)}</strong>
              <p>{t.cloudHelp}</p>
            </div>
          ))}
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
          <div className="actions">
            <button className="btn" onClick={() => setStep(1)}>
              {t.back}
            </button>
            <button className="btn btn-primary" disabled={!files.length && !message.trim()} onClick={() => setStep(3)}>
              {t.continue}
            </button>
          </div>
        </div>
      )}

      {step === 3 && (
        <div className="card card-seal">
          <h1>{t.sealTitle}</h1>
          <p className="help">{t.sealHelp}</p>
          <div className="seal-stage">
            <div className="envelope">
              <span className="envelope-to">{box?.name}</span>
              <span className="envelope-n">{files.length ? `${files.length} × ${files.map((f) => f.name.split(".").pop()).join(" · ")}` : "✉"}</span>
            </div>
            <Seal stamped={stamped} />
          </div>
          {busy && <p className="help">{t.sealing}</p>}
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
                  const r = await api.send(address, message, neutral);
                  setPhrase(r.codename);
                  setFiles([]);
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
          <h1>{t.sentTitle}</h1>
          <p className="label">{t.phraseLabel}</p>
          <Tag phrase={phrase} />
          <p className="help">{t.phraseHelp}</p>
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
          <h1>{t.repliesTitle}</h1>
          <p className="help">{t.repliesHelp}</p>
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              run(async () => setReplies(await api.replies(address, phrase)));
            }}
          >
            <input className="input mono" value={address} onChange={(e) => setAddress(e.target.value)} placeholder={t.addrPlaceholder} spellCheck={false} />
            <input className="input" value={phrase} onChange={(e) => setPhrase(e.target.value)} placeholder={t.phrasePlaceholder} spellCheck={false} autoComplete="off" />
            <div className="actions">
              <button type="button" className="btn" onClick={onHome}>
                {t.back}
              </button>
              <button className="btn btn-primary" disabled={busy || address.trim().length < 20 || phrase.trim().split(/\s+/).length !== 7}>
                {t.check}
              </button>
            </div>
          </form>
          {busy && <TorBar role="source" t={t} />}
          {replies && (replies.length === 0 ? <p className="help">{t.noReplies}</p> : (
            <ul className="replies">
              {replies.map((r, i) => (
                <li key={i}>{r}</li>
              ))}
            </ul>
          ))}
        </div>
      )}

      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
    </section>
  );
}
