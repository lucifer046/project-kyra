// Runs in Google Meet's own world just before Kyra presses its share button. Meet then calls
// getDisplayMedia(), and this adds Chrome's standard hint so the picker opens on the kind of
// surface you asked for (window.__kyraShareSurface: "monitor", "window" or "browser"). It never
// shares anything without the picker, and does nothing unless Kyra asked.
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
