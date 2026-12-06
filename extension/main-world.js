// Sin Rastro — runs in the page's own world, before any page script. Many upload
// buttons open a file input that is never added to the page; its events then reach
// nobody but the input itself. Put such inputs, hidden, into the document right
// before they open, so the content script sees their events like any other input.
(() => {
  let shelf;
  const park = (el) => {
    if (!(el instanceof HTMLInputElement) || el.type !== "file" || el.isConnected) return;
    if (!shelf?.isConnected) {
      shelf = document.createElement("sinrastro-inputs");
      shelf.style.display = "none";
      (document.body || document.documentElement).appendChild(shelf);
    }
    shelf.appendChild(el);
  };
  const proto = HTMLInputElement.prototype;
  for (const name of ["click", "showPicker"]) {
    const original = proto[name];
    if (typeof original !== "function") continue;
    Object.defineProperty(proto, name, {
      configurable: true,
      writable: true,
      value: {
        [name](...args) {
          park(this);
          return original.apply(this, args);
        },
      }[name],
    });
  }
})();
