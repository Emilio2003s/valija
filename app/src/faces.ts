// On-device face detection with YuNet (OpenCV Zoo, MIT) running in ONNX Runtime Web.
// Nothing leaves the computer: the model and the runtime ship with the app.
import * as ort from "onnxruntime-web/wasm";

export interface Box { x: number; y: number; w: number; h: number; score: number }

const SIZE = 640;
const STRIDES = [8, 16, 32];
const THRESHOLD = 0.55;

ort.env.wasm.wasmPaths = new URL("ort/", document.baseURI).href;
ort.env.wasm.numThreads = 1;

let session: Promise<ort.InferenceSession> | null = null;
const getSession = () =>
  (session ??= ort.InferenceSession.create(new URL("models/face_detection_yunet_2023mar.onnx", document.baseURI).href, {
    executionProviders: ["wasm"],
  }));

/** Detects faces in a region of the image (sx, sy, sw, sh in image pixels). */
async function detectRegion(img: CanvasImageSource, sx: number, sy: number, sw: number, sh: number): Promise<Box[]> {
  const s = SIZE / Math.max(sw, sh);
  const c = document.createElement("canvas");
  c.width = SIZE;
  c.height = SIZE;
  const g = c.getContext("2d", { willReadFrequently: true })!;
  g.fillStyle = "#000";
  g.fillRect(0, 0, SIZE, SIZE);
  g.drawImage(img, sx, sy, sw, sh, 0, 0, sw * s, sh * s);
  const px = g.getImageData(0, 0, SIZE, SIZE).data;
  const plane = SIZE * SIZE;
  const input = new Float32Array(3 * plane);
  for (let i = 0; i < plane; i++) {
    input[i] = px[i * 4 + 2]; // B
    input[plane + i] = px[i * 4 + 1]; // G
    input[2 * plane + i] = px[i * 4]; // R
  }
  const sess = await getSession();
  const out = await sess.run({ input: new ort.Tensor("float32", input, [1, 3, SIZE, SIZE]) });
  const boxes: Box[] = [];
  for (const st of STRIDES) {
    const n = SIZE / st;
    const cls = out[`cls_${st}`].data as Float32Array;
    const obj = out[`obj_${st}`].data as Float32Array;
    const bb = out[`bbox_${st}`].data as Float32Array;
    for (let i = 0; i < n * n; i++) {
      const score = Math.sqrt(Math.min(Math.max(cls[i], 0), 1) * Math.min(Math.max(obj[i], 0), 1));
      if (score < THRESHOLD) continue;
      const r = Math.floor(i / n);
      const col = i % n;
      const cx = (col + bb[i * 4]) * st;
      const cy = (r + bb[i * 4 + 1]) * st;
      const w = Math.exp(bb[i * 4 + 2]) * st;
      const h = Math.exp(bb[i * 4 + 3]) * st;
      boxes.push({ x: sx + (cx - w / 2) / s, y: sy + (cy - h / 2) / s, w: w / s, h: h / s, score });
    }
  }
  return boxes;
}

function iou(a: Box, b: Box) {
  const ix = Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x));
  const iy = Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
  const inter = ix * iy;
  return inter / (a.w * a.h + b.w * b.h - inter);
}

/** Full image plus overlapping tiles for big photos, so small faces in group shots are found too. */
export async function detectFaces(img: HTMLImageElement): Promise<Box[]> {
  const W = img.naturalWidth;
  const H = img.naturalHeight;
  let all = await detectRegion(img, 0, 0, W, H);
  if (Math.max(W, H) > 1000) {
    const tw = W * 0.6;
    const th = H * 0.6;
    for (const [x, y] of [[0, 0], [W - tw, 0], [0, H - th], [W - tw, H - th]]) {
      all = all.concat(await detectRegion(img, x, y, tw, th));
    }
  }
  all.sort((a, b) => b.score - a.score);
  const keep: Box[] = [];
  for (const b of all) {
    const overlaps = keep.some((k) => iou(k, b) > 0.3 || (b.x >= k.x && b.y >= k.y && b.x + b.w <= k.x + k.w && b.y + b.h <= k.y + k.h));
    if (!overlaps) keep.push(b);
  }
  // a margin so hair, ears and jaw are covered too
  return keep.map((b) => ({ ...b, x: b.x - b.w * 0.15, y: b.y - b.h * 0.15, w: b.w * 1.3, h: b.h * 1.3 }));
}

/** Paints solid blocks over the chosen areas (blur and pixelation can sometimes be reversed). */
export async function redact(img: HTMLImageElement, boxes: Box[], mime: string): Promise<Uint8Array> {
  const c = document.createElement("canvas");
  c.width = img.naturalWidth;
  c.height = img.naturalHeight;
  const g = c.getContext("2d")!;
  g.drawImage(img, 0, 0);
  g.fillStyle = "#111316";
  for (const b of boxes) g.fillRect(Math.floor(b.x), Math.floor(b.y), Math.ceil(b.w) + 1, Math.ceil(b.h) + 1);
  const type = ["image/png", "image/webp"].includes(mime) ? mime : "image/jpeg";
  const blob: Blob = await new Promise((res, rej) => c.toBlob((b) => (b ? res(b) : rej(new Error("encode"))), type, 0.95));
  return new Uint8Array(await blob.arrayBuffer());
}
