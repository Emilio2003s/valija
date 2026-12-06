const api = globalThis.browser ?? globalThis.chrome;
const es = navigator.language.toLowerCase().startsWith("es");
document.documentElement.lang = es ? "es" : "en";
const T = es
  ? {
      intro: "Limpia fotos y documentos en el momento de subirlos a cualquier web.",
      lbl: "Limpiar al subir",
      stats: ["Archivos limpiados: ", " · datos quitados: "],
      local: "Todo pasa en tu navegador. Nada se envía a ningún servidor.",
    }
  : {
      intro: "Cleans photos and documents the moment you upload them to any website.",
      lbl: "Clean on upload",
      stats: ["Files cleaned: ", " · items removed: "],
      local: "Everything happens in your browser. Nothing is sent to any server.",
    };

document.getElementById("intro").textContent = T.intro;
document.getElementById("lbl").textContent = T.lbl;
document.getElementById("local").textContent = T.local;
const box = document.getElementById("on");
api.runtime.sendMessage({ type: "state" }).then((s) => {
  box.checked = s.enabled;
  const stat = (n) => Object.assign(document.createElement("span"), { className: "stat", textContent: String(Number(n) || 0) });
  document.getElementById("stats").append(T.stats[0], stat(s.cleaned), T.stats[1], stat(s.removed));
});
box.addEventListener("change", () => api.storage.local.set({ enabled: box.checked }));
