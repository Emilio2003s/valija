import type { ErrorCode, Kind } from "./core";

export type Lang = "es" | "en";

const es = {
  tagline: "Antes de compartir un archivo, mira lo que dice de ti.",
  local: "Todo pasa en este equipo. Nada se sube a internet.",
  dropTitle: "Suelta aquí lo que vas a compartir",
  dropHint: "Fotos, documentos, audios o videos. Puedes soltar varios a la vez.",
  choose: "Elegir archivos",
  samples: "Probar con archivos de ejemplo",
  formats: "Formatos",
  addMore: "Añadir más archivos",
  kinds: {
    location: "Dónde",
    person: "Quién",
    device: "Con qué aparato",
    date: "Cuándo",
    software: "Con qué programa",
    hidden: "Lo que no se ve",
    other: "Otros datos",
  } satisfies Record<Kind, string>,
  headline: {
    location: "Este archivo dice dónde se hizo.",
    person: "Este archivo lleva el nombre de una persona.",
    device: "Este archivo identifica el aparato con que se hizo.",
    hidden: "Este archivo esconde contenido que no se ve.",
    other: "Este archivo guarda datos que no necesita.",
    none: "No encontramos nada que te identifique.",
  },
  where: (lat: number, lon: number) =>
    `Coordenadas ${lat.toFixed(5)}, ${lon.toFixed(5)}. Quien reciba el archivo puede ver el lugar exacto.`,
  items: (n: number) => (n === 1 ? "1 dato" : `${n} datos`),
  more: (n: number) => `y ${n} más`,
  less: "ver menos",
  faces: "Tapar caras y zonas",
  facesDone: (n: number) => (n === 1 ? "1 zona tapada" : `${n} zonas tapadas`),
  remove: "Quitar de la lista",
  cleanAll: (n: number) => (n === 1 ? "Limpiar 1 archivo" : `Limpiar ${n} archivos`),
  cleaning: "Limpiando…",
  save: (n: number) => (n === 1 ? "Guardar copia limpia" : `Guardar ${n} copias limpias`),
  saveTitle: "Elige dónde guardar las copias limpias",
  saved: (where: string) => (where === "downloads" ? "Copias guardadas en Descargas." : `Copias guardadas en ${where}`),
  original: "El archivo original no se modifica.",
  restart: "Empezar de nuevo",
  summary: (files: number, found: number) =>
    `${files === 1 ? "1 archivo" : `${files} archivos`} · ${found === 1 ? "1 dato" : `${found} datos`} que te delatan`,
  stamp: "Limpio",
  removed: (n: number) => (n === 1 ? "Quitamos 1 dato de este archivo." : `Quitamos ${n} datos de este archivo.`),
  verified: "Comprobado: el archivo limpio ya no contiene nada de esto.",
  leftover: "Atención: quedan datos que no pudimos quitar.",
  suffix: "limpio",
  errors: {
    unsupported: "Todavía no sabemos limpiar este tipo de archivo. No lo compartas pensando que está limpio.",
    malformed: "El archivo está dañado o no es lo que dice ser.",
    encrypted: "El archivo tiene contraseña. Quítasela y vuelve a intentarlo.",
    refused: "Contiene datos que no podemos quitar sin riesgo, así que no lo limpiamos.",
  } satisfies Record<ErrorCode, string>,
  redactor: {
    title: "Tapar caras y zonas",
    detecting: "Buscando caras…",
    found: (n: number) => (n === 0 ? "No encontramos caras. Arrastra sobre la foto para tapar una zona." : n === 1 ? "Encontramos 1 cara." : `Encontramos ${n} caras.`),
    help: "Toca un recuadro para dejarlo sin tapar. Arrastra sobre la foto para tapar otra zona: una placa, un nombre, una notificación.",
    why: "Usamos bloques sólidos: el desenfoque y el pixelado a veces se pueden revertir.",
    apply: "Tapar y volver",
    cancel: "Cancelar",
    reencode: "La foto se vuelve a guardar con la misma calidad.",
  },
};

const en: typeof es = {
  tagline: "Before you share a file, see what it says about you.",
  local: "Everything happens on this computer. Nothing is uploaded.",
  dropTitle: "Drop what you are about to share",
  dropHint: "Photos, documents, audio or video. You can drop several at once.",
  choose: "Choose files",
  samples: "Try with sample files",
  formats: "Formats",
  addMore: "Add more files",
  kinds: {
    location: "Where",
    person: "Who",
    device: "Which device",
    date: "When",
    software: "Which software",
    hidden: "What you can't see",
    other: "Other data",
  },
  headline: {
    location: "This file says where it was made.",
    person: "This file carries a person's name.",
    device: "This file identifies the device that made it.",
    hidden: "This file hides content you can't see.",
    other: "This file stores data it doesn't need.",
    none: "We found nothing that identifies you.",
  },
  where: (lat, lon) => `Coordinates ${lat.toFixed(5)}, ${lon.toFixed(5)}. Anyone who gets the file can see the exact place.`,
  items: (n) => (n === 1 ? "1 item" : `${n} items`),
  more: (n) => `and ${n} more`,
  less: "show less",
  faces: "Cover faces and areas",
  facesDone: (n) => (n === 1 ? "1 area covered" : `${n} areas covered`),
  remove: "Remove from list",
  cleanAll: (n) => (n === 1 ? "Clean 1 file" : `Clean ${n} files`),
  cleaning: "Cleaning…",
  save: (n) => (n === 1 ? "Save clean copy" : `Save ${n} clean copies`),
  saveTitle: "Choose where to save the clean copies",
  saved: (where) => (where === "downloads" ? "Copies saved to Downloads." : `Copies saved to ${where}`),
  original: "The original file is not changed.",
  restart: "Start again",
  summary: (files, found) => `${files === 1 ? "1 file" : `${files} files`} · ${found === 1 ? "1 item" : `${found} items`} that give you away`,
  stamp: "Clean",
  removed: (n) => (n === 1 ? "We removed 1 item from this file." : `We removed ${n} items from this file.`),
  verified: "Checked: the clean file contains none of this.",
  leftover: "Warning: some data could not be removed.",
  suffix: "clean",
  errors: {
    unsupported: "We can't clean this kind of file yet. Don't share it thinking it is clean.",
    malformed: "The file is damaged or not what it claims to be.",
    encrypted: "The file is password protected. Remove the password and try again.",
    refused: "It contains data we can't remove safely, so we did not clean it.",
  },
  redactor: {
    title: "Cover faces and areas",
    detecting: "Looking for faces…",
    found: (n) => (n === 0 ? "No faces found. Drag over the photo to cover an area." : n === 1 ? "Found 1 face." : `Found ${n} faces.`),
    help: "Tap a box to leave it uncovered. Drag over the photo to cover something else: a plate, a name, a notification.",
    why: "We use solid blocks: blur and pixelation can sometimes be reversed.",
    apply: "Cover and go back",
    cancel: "Cancel",
    reencode: "The photo is saved again at the same quality.",
  },
};

export const strings = { es, en };
export type Strings = typeof es;

export function initialLang(): Lang {
  const saved = localStorage.getItem("lang");
  if (saved === "es" || saved === "en") return saved;
  return navigator.language.toLowerCase().startsWith("es") ? "es" : "en";
}
