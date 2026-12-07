// Size of an overlay object's content in physical pixels, reported to the
// backend, which gives the window exactly that size (see `pin_size` in
// src-tauri/src/windows.rs).
//
// 1.3 measured once per settings change. Anything that changed the layout
// later was missed and the window stayed too small: the class icons arriving
// from Census (larger than the built-in symbols), rows filling up (a squad
// row with faction badge and icon is taller than an empty one), late fonts,
// or a move onto a monitor with another scale (devicePixelRatio changes, the
// CSS size does not). The overlay was cut off at the bottom (third squad row,
// lower edge of the card). Now every real change is reported.

/** CSS pixels → whole physical pixels, never smaller than the content. */
export function physical(css: number, dpr: number): number {
  return Math.max(1, Math.ceil(css * dpr - 1e-6));
}

/** Watches `el` and calls `report(width, height)` (physical px) once at the
 *  start and after every change of its size or of the device pixel ratio,
 *  at most once per animation frame and only when the value changed.
 *  Returns the function that stops watching. */
export function watchContentSize(el: HTMLElement, report: (w: number, h: number) => void): () => void {
  let last = "";
  let frame = 0;
  const measure = () => {
    frame = 0;
    const r = el.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    const w = physical(r.width, dpr);
    const h = physical(r.height, dpr);
    const key = `${w}x${h}`;
    if (key === last) return;
    last = key;
    report(w, h);
  };
  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(measure);
  };
  const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(schedule) : null;
  ro?.observe(el);
  // a new scale changes the physical size without a CSS change
  let mq: MediaQueryList | null = null;
  const watchScale = () => {
    mq?.removeEventListener("change", onScale);
    mq = typeof matchMedia !== "undefined" ? matchMedia(`(resolution: ${window.devicePixelRatio || 1}dppx)`) : null;
    mq?.addEventListener("change", onScale);
  };
  const onScale = () => {
    watchScale();
    schedule();
  };
  watchScale();
  // fonts loaded late change the text metrics
  document.fonts?.ready.then(schedule).catch(() => {});
  schedule();
  return () => {
    ro?.disconnect();
    mq?.removeEventListener("change", onScale);
    if (frame) cancelAnimationFrame(frame);
  };
}
