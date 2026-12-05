import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { clean, inspect, type CoreError, type Finding, type Kind, type Report } from "./core";
import { initialLang, strings, type Lang, type Strings } from "./i18n";
import { cleanName, saveFiles } from "./platform";
import { Redactor } from "./Redactor";

type Status = "ready" | "cleaning" | "clean" | "error";
interface Item {
  id: string;
  name: string;
  bytes: Uint8Array;
  mime: string;
  preview?: string;
  report?: Report;
  error?: CoreError;
  redacted?: Uint8Array;
  covered?: number;
  cleaned?: Uint8Array;
  after?: Report;
  status: Status;
}

const ORDER: Kind[] = ["location", "person", "device", "date", "software", "hidden", "other"];
const IMAGE = ["jpeg", "png", "webp"];
const MIME: Record<string, string> = { jpeg: "image/jpeg", png: "image/png", webp: "image/webp", gif: "image/gif" };
const FORMATS = "JPEG PNG WEBP GIF PDF DOCX XLSX PPTX ODT ODS ODP MP4 MOV M4A MP3";

let seq = 0;

export default function App() {
  const [lang, setLang] = useState<Lang>(initialLang);
  const t = strings[lang];
  const [items, setItems] = useState<Item[]>([]);
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [editing, setEditing] = useState<Item | null>(null);
  const [dragging, setDragging] = useState(false);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    document.documentElement.lang = lang;
    localStorage.setItem("lang", lang);
  }, [lang]);

  const update = (id: string, patch: Partial<Item>) => setItems((all) => all.map((i) => (i.id === id ? { ...i, ...patch } : i)));

  const add = useCallback(async (files: FileList | File[]) => {
    setSaved(null);
    for (const f of Array.from(files)) {
      const bytes = new Uint8Array(await f.arrayBuffer());
      const id = `f${++seq}`;
      const { report, error } = await inspect(bytes);
      const preview = report && (IMAGE.includes(report.format) || report.format === "gif") ? URL.createObjectURL(new Blob([bytes as BlobPart], { type: MIME[report.format] })) : undefined;
      setItems((all) => [
        ...all,
        { id, name: f.name, bytes, mime: report ? MIME[report.format] ?? "" : "", preview, report, error, status: error ? "error" : "ready" },
      ]);
    }
  }, []);

  // Drop anywhere in the window.
  useEffect(() => {
    const over = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes("Files")) {
        e.preventDefault();
        setDragging(true);
      }
    };
    const leave = (e: DragEvent) => {
      if (!e.relatedTarget) setDragging(false);
    };
    const drop = (e: DragEvent) => {
      e.preventDefault();
      setDragging(false);
      if (e.dataTransfer?.files.length) add(e.dataTransfer.files);
    };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
    };
  }, [add]);

  // Example files with planted, fictitious metadata (see scripts/make-fixtures.py).
  const loadSamples = async () => {
    const names = ["foto-reunion.jpg", "carta.docx", "informe.pdf", "video.mov"];
    const files = await Promise.all(
      names.map(async (n) => new File([await (await fetch(new URL(`samples/${n}`, document.baseURI))).arrayBuffer()], n)),
    );
    add(files);
  };

  const pending = items.filter((i) => i.status === "ready");
  const done = items.filter((i) => i.status === "clean");
  const found = useMemo(() => items.reduce((n, i) => n + (i.report?.findings.length ?? 0), 0), [items]);

  const cleanAll = async () => {
    setBusy(true);
    for (const it of pending) {
      update(it.id, { status: "cleaning" });
      const source = it.redacted ?? it.bytes;
      const { data, error } = await clean(source);
      if (!data) {
        update(it.id, { status: "error", error });
        continue;
      }
      const { report: after } = await inspect(data);
      update(it.id, { status: "clean", cleaned: data, after });
    }
    setBusy(false);
  };

  const save = async () => {
    const out = done.map((i) => ({ name: cleanName(i.name, t.suffix), data: i.cleaned! }));
    const where = await saveFiles(out, t.saveTitle);
    if (where) setSaved(where);
  };

  const restart = () => {
    items.forEach((i) => i.preview && URL.revokeObjectURL(i.preview));
    setItems([]);
    setSaved(null);
  };

  return (
    <div className={`app ${dragging ? "is-dragging" : ""}`}>
      <header className="masthead">
        <div>
          <h1 className="wordmark">Sin Rastro</h1>
          <p className="tagline">{t.tagline}</p>
        </div>
        <div className="lang" role="group" aria-label="Idioma / Language">
          {(["es", "en"] as Lang[]).map((l) => (
            <button key={l} type="button" aria-pressed={lang === l} onClick={() => setLang(l)}>
              {l.toUpperCase()}
            </button>
          ))}
        </div>
      </header>

      <input ref={input} type="file" multiple hidden onChange={(e) => e.target.files && add(e.target.files)} />

      {items.length === 0 ? (
        <section className="drop" onClick={() => input.current?.click()}>
          <div className="drop-mark" aria-hidden="true">
            <span />
          </div>
          <h2>{t.dropTitle}</h2>
          <p>{t.dropHint}</p>
          <button type="button" className="btn primary" onClick={(e) => (e.stopPropagation(), input.current?.click())}>
            {t.choose}
          </button>
          <button type="button" className="btn ghost samples" onClick={(e) => (e.stopPropagation(), loadSamples())}>
            {t.samples}
          </button>
          <p className="formats">
            <span>{t.formats}</span> {FORMATS}
          </p>
          <p className="local">{t.local}</p>
        </section>
      ) : (
        <main className="list">
          {items.map((it) => (
            <FileCard
              key={it.id}
              item={it}
              t={t}
              onFaces={() => setEditing(it)}
              onRemove={() => setItems((all) => all.filter((x) => x.id !== it.id))}
            />
          ))}
          <button type="button" className="btn ghost add" onClick={() => input.current?.click()}>
            + {t.addMore}
          </button>
        </main>
      )}

      {items.length > 0 && (
        <footer className="dock">
          <p className="dock-summary" aria-live="polite">
            {saved ? t.saved(saved) : t.summary(items.length, found)}
            <span>{t.original}</span>
          </p>
          <div className="dock-actions">
            <button type="button" className="btn ghost" onClick={restart}>
              {t.restart}
            </button>
            {pending.length > 0 ? (
              <button type="button" className="btn primary" disabled={busy} onClick={cleanAll}>
                {busy ? t.cleaning : t.cleanAll(pending.length)}
              </button>
            ) : (
              done.length > 0 && (
                <button type="button" className="btn primary" onClick={save}>
                  {t.save(done.length)}
                </button>
              )
            )}
          </div>
        </footer>
      )}

      {editing?.preview && (
        <Redactor
          src={editing.preview}
          mime={editing.mime}
          t={t}
          onCancel={() => setEditing(null)}
          onApply={(data, covered) => {
            const preview = URL.createObjectURL(new Blob([data as BlobPart], { type: editing.mime }));
            update(editing.id, { redacted: data, covered, preview, status: "ready", cleaned: undefined, after: undefined });
            setEditing(null);
          }}
        />
      )}
    </div>
  );
}

function headline(t: Strings, r?: Report) {
  if (!r || r.findings.length === 0) return t.headline.none;
  const has = (k: Kind) => r.findings.some((f) => f.kind === k);
  if (has("location")) return t.headline.location;
  if (has("person")) return t.headline.person;
  if (has("device")) return t.headline.device;
  if (has("hidden")) return t.headline.hidden;
  return t.headline.other;
}

function FileCard({ item, t, onFaces, onRemove }: { item: Item; t: Strings; onFaces: () => void; onRemove: () => void }) {
  const [open, setOpen] = useState<Record<string, boolean>>({});
  const r = item.report;
  const groups = ORDER.map((k) => [k, r?.findings.filter((f) => f.kind === k) ?? []] as [Kind, Finding[]]).filter(([, f]) => f.length);
  const isClean = item.status === "clean";
  const leftovers = item.after?.findings.length ?? 0;
  let n = 0;

  return (
    <article className={`tag ${isClean ? "is-clean" : ""} ${item.status === "error" ? "is-error" : ""}`} aria-busy={item.status === "cleaning"}>
      <div className="tag-stub" aria-hidden="true">
        <span>{r?.format ?? "?"}</span>
      </div>
      <div className="tag-body">
        <header className="tag-head">
          {item.preview && <img className="thumb" src={item.preview} alt="" />}
          <div>
            <h3 className="tag-name" title={item.name}>
              {item.name}
            </h3>
            <p className="tag-headline">
              {item.error ? t.errors[item.error.code] : isClean && !leftovers ? t.removed(r?.findings.length ?? 0) : headline(t, r)}
              {r && r.findings.length > 0 && <span className="count">{t.items(r.findings.length)}</span>}
            </p>
            {item.error?.detail && item.error.code === "refused" && <p className="detail">{item.error.detail}</p>}
          </div>
          <button type="button" className="close" aria-label={t.remove} title={t.remove} onClick={onRemove}>
            ×
          </button>
        </header>

        {groups.length > 0 && (
          <dl className="facts">
            {groups.map(([kind, fs]) => {
              const shown = open[kind] ? fs : fs.slice(0, 4);
              return (
                <div key={kind} className={`fact fact-${kind}`}>
                  <dt>{t.kinds[kind]}</dt>
                  <dd>
                    {kind === "location" && r?.gps && <p className="where">{t.where(r.gps.lat, r.gps.lon)}</p>}
                    <ul>
                      {shown.map((f, i) => (
                        <li key={i}>
                          <span className="field">{f.field}</span>
                          <mark style={{ "--i": n++ } as React.CSSProperties}>{f.value}</mark>
                        </li>
                      ))}
                    </ul>
                    {fs.length > 4 && (
                      <button type="button" className="more" onClick={() => setOpen((o) => ({ ...o, [kind]: !o[kind] }))}>
                        {open[kind] ? t.less : t.more(fs.length - 4)}
                      </button>
                    )}
                  </dd>
                </div>
              );
            })}
          </dl>
        )}

        <footer className="tag-foot">
          {item.preview && r && ["jpeg", "png", "webp"].includes(r.format) && !isClean && (
            <button type="button" className="btn small" onClick={onFaces}>
              {t.faces}
            </button>
          )}
          {item.covered ? <span className="covered">{t.facesDone(item.covered)}</span> : null}
          {isClean && <p className={`verdict ${leftovers ? "warn" : ""}`}>{leftovers ? t.leftover : t.verified}</p>}
        </footer>
      </div>
      {isClean && !leftovers && (
        <div className="stamp" aria-hidden="true">
          {t.stamp}
        </div>
      )}
    </article>
  );
}
