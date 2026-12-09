/* Driven by `host::post_view_message("progress", "{...}")`:
   `{ type: "progress", theme, showPercent, width, height, value, done, total,
      label, state }`. `value` is null while the denominator is unknown, which
   turns the stage into a shimmer. The page also resizes the overlay to the
   width and height the settings asked for. */
(() => {
  "use strict";

  const THEMES = ["mario", "pacman", "cat"];
  const DOT_GAP = 14;
  const PAW_GAP = 40;

  const card = document.getElementById("card");
  const label = document.getElementById("label");
  const pct = document.getElementById("pct");
  const dotsBox = document.getElementById("dots");
  const pawsBox = document.getElementById("paws");

  const dots = [];
  const paws = [];

  /** Refills a row of marks, keeping its spacing sensible at any width. */
  function spread(box, items, count, className, place) {
    if (items.length === count) return;
    box.replaceChildren();
    items.length = 0;
    for (let i = 0; i < count; i += 1) {
      const item = document.createElement("i");
      item.className = className;
      place(item, i, count);
      box.append(item);
      items.push(item);
    }
  }

  /** A wider bar gets more dots and paw prints, a narrow one fewer. */
  function fitCounts(width) {
    const dotCount = Math.max(12, Math.min(64, Math.round(width / DOT_GAP)));
    spread(dotsBox, dots, dotCount, "dot", () => {});

    const pawCount = Math.max(6, Math.min(20, Math.round(width / PAW_GAP)));
    spread(pawsBox, paws, pawCount, "paw", (paw, i) => {
      // A print where the cat has already walked, spread over the whole bar.
      paw.style.left = `calc(${((i + 0.5) / pawCount) * 100}% - 3px)`;
    });
  }

  fitCounts(480);

  let size = { width: 0, height: 0 };

  /** Keeps the floating frame the size the settings asked for. */
  function fit(width, height) {
    if (!Number.isFinite(width) || !Number.isFinite(height)) return;
    if (width === size.width && height === size.height) return;
    size = { width, height };
    const overlay = window.openidea && window.openidea.overlay;
    if (!overlay || typeof overlay.place !== "function") return;
    Promise.resolve(overlay.place({ anchor: "bottom-center", width, height })).catch(() => {});
  }

  function apply(message) {
    if (!message || message.type !== "progress") return;

    const theme = THEMES.indexOf(message.theme) >= 0 ? message.theme : "mario";
    const known = typeof message.value === "number" && Number.isFinite(message.value);
    const progress = known ? Math.min(1, Math.max(0, message.value)) : 0;
    const percent = Math.round(progress * 100);
    const text = typeof message.label === "string" ? message.label.trim() : "";

    card.dataset.theme = theme;
    card.dataset.state = typeof message.state === "string" ? message.state : "running";
    card.dataset.unknown = known ? "false" : "true";
    card.dataset.percent = message.showPercent === false ? "false" : "true";
    card.style.setProperty("--p", progress.toFixed(4));

    if (text) label.textContent = text;
    pct.textContent = known ? `${percent}%` : "…";

    card.setAttribute("aria-valuenow", String(percent));
    card.setAttribute(
      "aria-valuetext",
      `${text ? `${text} ` : ""}${known ? `${percent}%` : "working"}`,
    );

    const width = Number(message.width);
    if (Number.isFinite(width) && width > 0) fitCounts(width);

    for (let i = 0; i < dots.length; i += 1) {
      dots[i].classList.toggle("eaten", (i + 0.5) / dots.length <= progress);
    }
    for (let i = 0; i < paws.length; i += 1) {
      paws[i].classList.toggle("on", (i + 0.5) / paws.length <= progress);
    }

    fit(width, Number(message.height));
  }

  if (window.openidea && typeof window.openidea.onMessage === "function") {
    window.openidea.onMessage((text) => {
      try {
        apply(JSON.parse(text));
      } catch {
        /* Not ours: ignore it. */
      }
    });
  }
})();
