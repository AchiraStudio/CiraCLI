// CiraCLI adds this to CiraCode's page. CiraCLI draws its logo, mode switch and
// window buttons over the editor's title bar, so this makes room for them there
// and lets the empty parts of the bar move the window.
(() => {
  if (window.parent === window) return;
  // The CiraCLI window, installed or in development.
  const CIRACLI = /^http:\/\/(tauri\.localhost|localhost:\d+)$/;

  const style = document.createElement("style");
  style.textContent = `
.monaco-workbench .part.titlebar > .titlebar-container {
  box-sizing: border-box;
  padding-left: var(--ciracli-left, 0px);
  padding-right: var(--ciracli-right, 0px);
}
/* CiraCLI shows the logo. */
.monaco-workbench .part.titlebar .window-appicon { display: none !important; }
`;
  document.head.append(style);

  /** "dark" or "light", from whatever theme the editor wears. */
  const toneOf = (bar) => {
    const [r, g, b] = (getComputedStyle(bar).backgroundColor.match(/[\d.]+/g) ?? []).map(Number);
    if (b === undefined) return null;
    return 0.299 * r + 0.587 * g + 0.114 * b < 128 ? "dark" : "light";
  };

  let height = -1;
  let last = "";
  const report = () => {
    const bar = document.querySelector(".part.titlebar");
    const box = bar?.getBoundingClientRect();
    height = Math.round(box?.height ?? 0);
    // A banner, such as the one for an untrusted folder, sits above the title bar.
    const top = Math.round(box?.top ?? 0);
    const tone = bar ? toneOf(bar) : null;
    const now = `${height} ${top} ${tone}`;
    if (now === last) return;
    last = now;
    window.parent.postMessage({ type: "ciracli:shell", height, top, tone }, "*");
  };

  addEventListener("message", (event) => {
    if (event.source !== window.parent || !CIRACLI.test(event.origin) || event.data?.type !== "ciracli:room") return;
    for (const side of ["left", "right"]) {
      const width = Number(event.data[side]) || 0;
      document.documentElement.style.setProperty(`--ciracli-${side}`, `${width}px`);
    }
    // CiraCLI may have reloaded and be asking again.
    last = "";
    report();
  });

  // The workbench builds itself after this runs, and can hide its title bar later.
  setInterval(report, 250);

  const CONTROLS =
    "a, button, input, textarea, [role=button], [role=menu], [role=menuitem], .menubar, .action-item, .command-center, .monaco-menu-container";
  addEventListener(
    "mousedown",
    (event) => {
      const target = event.target;
      if (event.button !== 0 || !target.closest?.(".part.titlebar") || target.closest(CONTROLS)) return;
      event.preventDefault();
      window.parent.postMessage({ type: event.detail === 2 ? "ciracli:maximize" : "ciracli:drag" }, "*");
    },
    true,
  );
})();
