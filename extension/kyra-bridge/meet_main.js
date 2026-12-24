// Kyra Bridge — runs inside the call page's own context (world: MAIN): Google Meet, and since
// 1.16.0 Zoom, Teams and Discord in the browser (§12 M4.5) — the same getDisplayMedia path.
//
// When Kyra is asked to "share my entire screen", it sets window.__kyraShareSurface =
// "monitor" (or "window" / "browser") and clicks Meet's share button. Meet then calls getDisplayMedia(); this wrapper
// adds Chrome's standard hint so the browser's picker opens on "Entire screen" instead of
// "Chrome tab". It only adds hints the page could have set itself — it never shares
// anything without the picker, and it does nothing unless Kyra asked.
(() => {
  const media = navigator.mediaDevices;
  if (!media || !media.getDisplayMedia || media.__kyraWrapped) return;
  const original = media.getDisplayMedia.bind(media);
  media.getDisplayMedia = function (constraints) {
    const surface = window.__kyraShareSurface;
    if (surface) {
      constraints = Object.assign({}, constraints || {});
      const video = typeof constraints.video === "object" ? Object.assign({}, constraints.video) : {};
      video.displaySurface = surface;            // "monitor" | "window" | "browser"
      constraints.video = video;
      constraints.monitorTypeSurfaces = "include";
      constraints.selfBrowserSurface = "exclude";
      window.__kyraShareSurface = null;          // one share only
    }
    if (window.__kyraShareAudio) {               // "share my screen with sound" (1.4.0)
      constraints = Object.assign({}, constraints || {});
      if (!constraints.audio) constraints.audio = true;
      constraints.systemAudio = "include";
      window.__kyraShareAudio = null;
    }
    return original(constraints);
  };
  media.__kyraWrapped = true;
})();
