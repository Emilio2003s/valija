import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { api, type CleanView, type Finding, type Kind, type Report } from "./api";
import type { Strings } from "./i18n";
import { Icon, kb } from "./parts";
import { Redactor } from "./Redactor";

type Props = { t: Strings; onSend: () => void };
type Row = CleanView & { busy?: boolean };

const ORDER: Kind[] = ["location", "person", "device", "date", "software", "hidden", "other"];
const FORMATS = "JPEG PNG WEBP GIF PDF DOCX XLSX PPTX ODT ODS ODP MP4 MOV M4A MP3";
const FACES = ["jpeg", "png", "webp"];

const key = (f: Finding) => `${f.kind}\u0000${f.field}\u0000${f.value}`;
/** Findings of the original that are no longer in the clean copy. */
function gone(it: Row): Set<Finding> {
  const left = new Set(it.after?.findings.map(key));
  return new Set(it.report?.findings.filter((f) => !left.has(key(f))));
}
const leftOf = (it: Row) => it.after?.findings.length ?? 0;

export default function Clean({ t, onSend }: Props) {
  const c = t.clean;
  const [items, setItems] = useState<Row[]>([]);
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [editing, setEditing] = useState<Row | null>(null);
  const [dragging, setDragging] = useState(false);
  const modal = useRef(false);
  modal.current = !!editing;

  // The list lives in the Rust side; start empty each time the page opens.
  useEffect(() => {
    api.cleanReset();
  }, []);

  const fail = (e: unknown) => setProblem(String(e));
  const merge = (views: CleanView[]) => setItems((all) => all.map((i) => views.find((v) => v.id === i.id) ?? i));

  const addFiles = useCallback(async (files: File[]) => {
    setSaved(null);
    setProblem(null);
    for (const f of files) {
      try {
        const v = await api.cleanAddBytes(f.name, new Uint8Array(await f.arrayBuffer()));
        setItems((all) => [...all, v]);
      } catch (e) {
        fail(`${f.name}: ${e}`);
      }
    }
  }, []);

  const pick = async () => {
    setSaved(null);
    setProblem(null);
    const chosen = await open({ multiple: true, directory: false });
    if (!chosen) return;
    try {
      const views = await api.cleanAdd(Array.isArray(chosen) ? chosen : [chosen]);
      setItems((all) => [...all, ...views]);
    } catch (e) {
      fail(e);
    }
  };

  const sample = async () => {
    const r = await fetch(new URL("samples/foto-reunion.jpg", document.baseURI));
    addFiles([new File([await r.arrayBuffer()], "foto-reunion.jpg")]);
  };

  // Drop anywhere in the window.
  useEffect(() => {
    const over = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      if (!modal.current) setDragging(true);
    };
    const leave = (e: DragEvent) => !e.relatedTarget && setDragging(false);
    const drop = (e: DragEvent) => {
      e.preventDefault();
      setDragging(false);
      // Not while the face editor is open: the file would land unseen behind it.
      if (!modal.current && e.dataTransfer?.files.length) addFiles([...e.dataTransfer.files]);
    };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
    };
  }, [addFiles]);

  const pending = items.filter((i) => !i.after && !i.error);
  const done = items.filter((i) => i.after);
  const found = useMemo(() => items.reduce((n, i) => n + (i.after ? 0 : i.report?.findings.length ?? 0), 0), [items]);
  const removedAll = done.reduce((n, i) => n + gone(i).size, 0);
  const leftAll = done.reduce((n, i) => n + leftOf(i), 0);

  const cleanAll = async () => {
    setBusy(true);
    setProblem(null);
    setItems((all) => all.map((i) => (!i.after && !i.error ? { ...i, busy: true } : i)));
    try {
      merge(await api.cleanRun());
    } catch (e) {
      fail(e);
    }
    setItems((all) => all.map((i) => ({ ...i, busy: false })));
    setBusy(false);
  };

  const save = async () => {
    setProblem(null);
    const folder = await open({ directory: true, multiple: false, title: c.saveTitle });
    if (!folder || Array.isArray(folder)) return;
    try {
      await api.cleanSave(folder, c.suffix, c.suffixPartial);
      setSaved(folder);
    } catch (e) {
      console.error("save failed", e);
      setProblem(c.saveError);
    }
  };

  const restart = async () => {
    await api.cleanReset();
    setItems([]);
    setSaved(null);
    setProblem(null);
  };

  const remove = async (id: number) => {
    await api.cleanRemove(id);
    setItems((all) => all.filter((x) => x.id !== id));
  };

  return (
    <>
    <div className={`clean ${dragging ? "is-dragging" : ""}`} inert={!!editing}>
      {items.length === 0 ? (
        <section className="card dropzone" onClick={pick}>
          <div className="drop-mark" aria-hidden="true">
            <Icon name="sparkles" size={30} />
          </div>
          <h2>{c.dropTitle}</h2>
          <p className="help">{c.dropHint}</p>
          <div className="actions drop-actions">
            <button type="button" className="btn" onClick={(e) => (e.stopPropagation(), sample())}>
              {c.sample}
            </button>
            <button type="button" className="btn btn-primary" onClick={(e) => (e.stopPropagation(), pick())}>
              {c.choose}
            </button>
          </div>
          <p className="formats">
            <span>{c.formats}</span> {FORMATS}
          </p>
          <p className="drop-local">
            <Icon name="lock" size={12} /> {c.local}
          </p>
        </section>
      ) : (
        <div className="clean-list">
          {items.map((it) => (
            <FileCard key={it.id} item={it} t={t} onFaces={() => setEditing(it)} onRemove={() => remove(it.id)} />
          ))}
          <button type="button" className="link link-quiet add-more" onClick={pick}>
            + {c.addMore}
          </button>
        </div>
      )}

      {items.length > 0 && (
        <footer className="dock">
          <p className={`dock-summary ${problem ? "is-warn" : ""}`} aria-live={problem ? "assertive" : "polite"}>
            {problem ?? (saved ? c.saved(saved) : pending.length === 0 && done.length > 0 ? c.summaryDone(removedAll, leftAll) : c.summary(items.length - done.length, found))}
            <span>{c.original}</span>
          </p>
          <div className="dock-actions">
            <button type="button" className="btn" onClick={restart}>
              {c.restart}
            </button>
            {pending.length > 0 ? (
              <button type="button" className="btn btn-primary" disabled={busy} onClick={cleanAll}>
                {busy ? c.cleaning : c.cleanAll(pending.length)}
              </button>
            ) : (
              done.length > 0 && (
                <button type="button" className="btn btn-primary" onClick={save}>
                  {leftAll ? c.saveMixed(done.length) : c.save(done.length)}
                </button>
              )
            )}
          </div>
        </footer>
      )}

      {done.length > 0 && pending.length === 0 && (
        <button type="button" className="link link-quiet send-them" onClick={onSend}>
          <Icon name="send" size={13} /> {c.sendThem}
        </button>
      )}
    </div>

      {editing?.preview && editing.report && (
        <Redactor
          src={editing.preview}
          mime={`image/${editing.report.format}`}
          t={t}
          onCancel={() => setEditing(null)}
          onApply={async (data, covered) => {
            try {
              const v = await api.cleanRedacted(editing.id, covered, data);
              merge([v]);
            } catch (e) {
              fail(e);
            }
            setEditing(null);
          }}
        />
      )}
    </>
  );
}

function headline(c: Strings["clean"], r: Report | null) {
  if (!r || r.findings.length === 0) return c.headline.none;
  const has = (k: Kind) => r.findings.some((f) => f.kind === k);
  if (has("location")) return c.headline.location;
  if (has("person")) return c.headline.person;
  if (has("device")) return c.headline.device;
  if (has("hidden")) return c.headline.hidden;
  return c.headline.other;
}

function refusedWhy(c: Strings["clean"], detail?: string) {
  if (!detail) return null;
  if (detail.includes("telemetry")) return c.refusedWhy.telemetry;
  if (detail.includes("archive too large")) return c.refusedWhy.archive;
  return null;
}

function FileCard({ item, t, onFaces, onRemove }: { item: Row; t: Strings; onFaces: () => void; onRemove: () => void }) {
  const c = t.clean;
  const [more, setMore] = useState<Record<string, boolean>>({});
  const r = item.report;
  const groups = ORDER.map((k) => [k, r?.findings.filter((f) => f.kind === k) ?? []] as [Kind, Finding[]]).filter(([, f]) => f.length);
  const isDone = !!item.after;
  const left = leftOf(item);
  const isClean = isDone && !left;
  const removed = isDone ? gone(item) : new Set<Finding>();
  const why = item.error?.code === "refused" ? refusedWhy(c, item.error.detail) : null;
  let n = 0;

  return (
    <article
      className={`card clean-item ${isClean ? "is-clean" : ""} ${isDone && left ? "is-partial" : ""} ${item.error ? "is-error" : ""}`}
      aria-busy={item.busy}
    >
      <header className="clean-head">
        {item.preview ? <img className="thumb" src={item.preview} alt="" /> : <span className="thumb thumb-format">{r?.format ?? "?"}</span>}
        <div className="clean-title">
          <h3 title={item.name}>{item.name}</h3>
          <p className="clean-headline">
            {item.error
              ? c.errors[item.error.code]
              : item.busy
                ? c.cleaning
                : isClean
                  ? c.removed(removed.size)
                  : isDone
                    ? c.partial(removed.size, left)
                    : headline(c, r)}
          </p>
          <p className="clean-meta">
            {r?.format?.toUpperCase()} · {kb(item.size)}
            {r && r.findings.length > 0 && <span className="count">{c.items(r.findings.length)}</span>}
          </p>
          {why && <p className="help">{why}</p>}
          {item.error?.code === "refused" && item.error.detail && (
            <details className="detail">
              <summary>{c.technical}</summary>
              <span lang="en">{item.error.detail}</span>
            </details>
          )}
        </div>
        {isClean ? (
          <span className="clean-stamp" aria-hidden="true">
            {c.stamp}
          </span>
        ) : (
          <button type="button" className="close" aria-label={c.remove} title={c.remove} onClick={onRemove}>
            ×
          </button>
        )}
      </header>

      {groups.length > 0 && (
        <dl className="facts">
          {groups.map(([kind, fs]) => {
            const shown = more[kind] ? fs : fs.slice(0, 4);
            return (
              <div key={kind} className={`fact fact-${kind}`}>
                <dt>{c.kinds[kind]}</dt>
                <dd>
                  {kind === "location" && r?.gps && <p className={`where ${isDone && !item.after?.gps ? "is-gone" : ""}`}>{c.where(r.gps.lat, r.gps.lon)}</p>}
                  <ul>
                    {shown.map((f, i) => (
                      <li key={i}>
                        <span className="field">{f.field}</span>
                        <mark className={removed.has(f) ? "is-gone" : undefined} style={{ "--i": n++ } as CSSProperties}>
                          {f.value}
                        </mark>
                      </li>
                    ))}
                  </ul>
                  {fs.length > 4 && (
                    <button type="button" className="link more" onClick={() => setMore((o) => ({ ...o, [kind]: !o[kind] }))}>
                      {more[kind] ? c.less : c.more(fs.length - 4)}
                    </button>
                  )}
                </dd>
              </div>
            );
          })}
        </dl>
      )}

      {isDone && left > 0 && (
        <div className="alert" role="alert">
          <strong>{c.leftTitle}</strong>
          <ul className="left">
            {item.after!.findings.map((f, i) => (
              <li key={i}>
                {c.kinds[f.kind]} · {f.field}: <mark>{f.value}</mark>
              </li>
            ))}
          </ul>
        </div>
      )}

      {(isDone || (item.preview && r && FACES.includes(r.format)) || item.covered > 0) && (
        <footer className="clean-foot">
          {!isDone && item.preview && r && FACES.includes(r.format) && (
            <button type="button" className="btn btn-small" onClick={onFaces}>
              <Icon name="face" size={13} /> {c.faces}
            </button>
          )}
          {item.covered > 0 && <span className="covered">{c.facesDone(item.covered)}</span>}
          {isDone && <p className={`verdict ${left ? "warn" : ""}`}>{left ? c.leftover : c.verified}</p>}
        </footer>
      )}
    </article>
  );
}
