import { useEffect, useRef, useState } from "react";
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
  const [areas, setAreas] = useState<Area[]>([]);
  const [state, setState] = useState<"loading" | "ready" | "saving">("loading");
  const [draft, setDraft] = useState<Box | null>(null);
  const start = useRef<{ x: number; y: number } | null>(null);
  const [size, setSize] = useState({ w: 1, h: 1 });

  useEffect(() => {
    const el = img.current!;
    const run = async () => {
      await el.decode();
      setSize({ w: el.naturalWidth, h: el.naturalHeight });
      try {
        const faces = await detectFaces(el);
        setAreas(faces.map((box) => ({ box, on: true, manual: false })));
      } catch (e) {
        console.error("face detection failed", e);
      }
      setState("ready");
    };
    run();
  }, [src]);

  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onCancel();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onCancel]);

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
    const chosen = areas.filter((a) => a.on).map((a) => a.box);
    const data = await redact(img.current!, chosen, mime);
    onApply(data, chosen.length);
  };

  const pct = (b: Box) => ({
    left: `${(b.x / size.w) * 100}%`,
    top: `${(b.y / size.h) * 100}%`,
    width: `${(b.w / size.w) * 100}%`,
    height: `${(b.h / size.h) * 100}%`,
  });
  const found = areas.filter((a) => !a.manual).length;

  return (
    <div className="modal" role="dialog" aria-modal="true" aria-labelledby="redactor-title">
      <div className="modal-sheet">
        <header className="modal-head">
          <h2 id="redactor-title">{t.redactor.title}</h2>
          <p aria-live="polite" className="modal-status">
            {state === "loading" ? t.redactor.detecting : t.redactor.found(found)}
          </p>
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
                  aria-label={`${i + 1}`}
                  onClick={() => setAreas((all) => all.map((x, j) => (j === i ? { ...x, on: !x.on } : x)))}
                />
              ))}
              {draft && <div className="area is-draft" style={pct(draft)} />}
            </div>
          </div>
        </div>
        <p className="modal-help">{t.redactor.help}</p>
        <p className="modal-note">{t.redactor.why} {t.redactor.reencode}</p>
        <footer className="modal-actions">
          <button type="button" className="btn ghost" onClick={onCancel}>
            {t.redactor.cancel}
          </button>
          <button type="button" className="btn primary" disabled={state !== "ready"} onClick={apply} autoFocus>
            {t.redactor.apply}
          </button>
        </footer>
      </div>
    </div>
  );
}
