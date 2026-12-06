import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { detectFaces, redact, type Box } from "./faces";
import type { Strings } from "./i18n";

interface Props {
  src: string;
  mime: string;
  t: Strings;
  onCancel: () => void;
  onApply: (data: Uint8Array, covered: number) => void;
}

interface Area { box: Box; on: boolean; manual: boolean }

export function Redactor({ src, mime, t, onCancel, onApply }: Props) {
  const img = useRef<HTMLImageElement>(null);
  const layer = useRef<HTMLDivElement>(null);
  const sheet = useRef<HTMLDivElement>(null);
  const title = useRef<HTMLHeadingElement>(null);
  const [areas, setAreas] = useState<Area[]>([]);
  const [state, setState] = useState<"loading" | "ready" | "saving" | "broken">("loading");
  const [problem, setProblem] = useState<"detect" | "save" | null>(null);
  const [detail, setDetail] = useState<string | null>(null);
  const [draft, setDraft] = useState<Box | null>(null);
  const start = useRef<{ x: number; y: number } | null>(null);
  const [size, setSize] = useState({ w: 1, h: 1 });

  useEffect(() => {
    const el = img.current!;
    const run = async () => {
      try {
        await el.decode();
      } catch (e) {
        console.error("image decode failed", e);
        setState("broken");
        return;
      }
      setSize({ w: el.naturalWidth, h: el.naturalHeight });
      try {
        const faces = await detectFaces(el);
        setAreas(faces.map((box) => ({ box, on: true, manual: false })));
      } catch (e) {
        console.error("face detection failed", e);
        setDetail(String(e));
        setProblem("detect");
      }
      setState("ready");
    };
    run();
  }, [src]);

  // Start on the title, give focus back to whatever opened the editor when it closes.
  // (Read during render: once the page behind turns inert, the opener loses focus.)
  const [opener] = useState(() => document.activeElement as HTMLElement | null);
  useEffect(() => {
    title.current?.focus();
    return () => {
      if (opener?.isConnected) opener.focus();
    };
  }, [opener]);

  // Escape closes; Tab stays inside the editor.
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape" && state !== "saving") onCancel();
      if (e.key !== "Tab" || !sheet.current) return;
      const els = [...sheet.current.querySelectorAll<HTMLElement>("button:not(:disabled)")];
      if (!els.length) return;
      const first = els[0];
      const last = els[els.length - 1];
      const at = document.activeElement;
      const inside = !!at && sheet.current.contains(at);
      if (e.shiftKey && (!inside || at === first || at === title.current)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (!inside || at === last)) {
        e.preventDefault();
        first.focus();
      }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onCancel, state]);

  const toImage = (e: React.PointerEvent) => {
    const r = layer.current!.getBoundingClientRect();
    return { x: ((e.clientX - r.left) / r.width) * size.w, y: ((e.clientY - r.top) / r.height) * size.h };
  };
  const down = (e: React.PointerEvent) => {
    if (e.target !== layer.current || state !== "ready") return;
    layer.current.setPointerCapture(e.pointerId);
    start.current = toImage(e);
  };
  const move = (e: React.PointerEvent) => {
    if (!start.current) return;
    const p = toImage(e);
    const s = start.current;
    setDraft({ x: Math.min(s.x, p.x), y: Math.min(s.y, p.y), w: Math.abs(p.x - s.x), h: Math.abs(p.y - s.y), score: 1 });
  };
  const up = () => {
    if (draft && draft.w > size.w * 0.01 && draft.h > size.h * 0.01) {
      setAreas((a) => [...a, { box: draft, on: true, manual: true }]);
    }
    start.current = null;
    setDraft(null);
  };

  const apply = async () => {
    setState("saving");
    setProblem(null);
    const chosen = areas.filter((a) => a.on).map((a) => a.box);
    try {
      const data = await redact(img.current!, chosen, mime);
      onApply(data, chosen.length);
    } catch (e) {
      console.error("redaction failed", e);
      setProblem("save");
      setState("ready");
    }
  };

  const pct = (b: Box) => ({
    left: `${(b.x / size.w) * 100}%`,
    top: `${(b.y / size.h) * 100}%`,
    width: `${(b.w / size.w) * 100}%`,
    height: `${(b.h / size.h) * 100}%`,
  });
  const found = areas.filter((a) => !a.manual).length;
  const status =
    state === "loading"
      ? t.clean.redactor.detecting
      : state === "broken"
        ? t.clean.redactor.loadError
        : problem === "save"
          ? t.clean.redactor.saveError
          : problem === "detect"
            ? t.clean.redactor.failed
            : t.clean.redactor.found(found);
  // Faces and hand-drawn areas are numbered separately: "Cara 1", "Zona 1".
  let faceNo = 0;
  let zoneNo = 0;

  return (
    // On <body>, so it covers the whole window: a transformed page would otherwise contain it.
    createPortal(<div className="modal" role="dialog" aria-modal="true" aria-labelledby="redactor-title">
      <div className="modal-sheet card" ref={sheet}>
        <header className="modal-head">
          <h2 id="redactor-title" ref={title} tabIndex={-1}>
            {t.clean.redactor.title}
          </h2>
          <p aria-live="polite" className={`modal-status ${state === "broken" || problem ? "is-warn" : ""}`}>
            {status}
          </p>
          {detail && (
            <details className="detail">
              <summary>{t.clean.technical}</summary>
              <span lang="en">{detail}</span>
            </details>
          )}
        </header>
        <div className="stage">
          <div className="stage-frame">
            <img ref={img} src={src} alt="" draggable={false} />
            <div
              ref={layer}
              className={`stage-layer ${state === "loading" ? "is-scanning" : ""}`}
              onPointerDown={down}
              onPointerMove={move}
              onPointerUp={up}
            >
              {areas.map((a, i) => (
                <button
                  key={i}
                  type="button"
                  className={`area ${a.on ? "is-on" : ""}`}
                  style={pct(a.box)}
                  aria-pressed={a.on}
                  aria-label={t.clean.redactor.area(a.manual ? ++zoneNo : ++faceNo, a.manual, a.on)}
                  onClick={() => setAreas((all) => all.map((x, j) => (j === i ? { ...x, on: !x.on } : x)))}
                />
              ))}
              {draft && <div className="area is-draft" style={pct(draft)} />}
            </div>
          </div>
        </div>
        <p className="modal-help">{t.clean.redactor.help}</p>
        <p className="modal-note">{t.clean.redactor.why} {t.clean.redactor.reencode}</p>
        <footer className="modal-actions">
          <button type="button" className="btn" onClick={onCancel}>
            {t.clean.redactor.cancel}
          </button>
          <button type="button" className="btn btn-primary" disabled={state !== "ready"} onClick={apply}>
            {t.clean.redactor.apply}
          </button>
        </footer>
      </div>
    </div>, document.body)
  );
}
