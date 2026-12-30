// Kanten mellan listan och den valda filen. Den går att dra, och bredden finns
// kvar till nästa gång.

import { el } from "./dom.js";
import { t } from "./sprak.js";

const MINNE = "listbredd";
const STEG = 24;

export function byggAvdelare(): HTMLElement {
  const avdelare = el("div", {
    className: "avdelare",
    role: "separator",
    tabIndex: 0,
    ariaOrientation: "vertical",
    ariaLabel: t("Listans bredd", "Width of the list"),
    title: t(
      "Dra för att ändra bredden. Dubbelklicka för att återställa.",
      "Drag to change the width. Double-click to reset.",
    ),
  });
  // Bredden sätts på ytan runt om. Stilmallen håller den inom fönstret.
  const satt = (bredd: number) =>
    avdelare.parentElement?.style.setProperty("--listbredd", `${Math.round(bredd)}px`);
  const kant = () => avdelare.parentElement?.getBoundingClientRect().left ?? 0;
  const nu = () => avdelare.getBoundingClientRect().left - kant();
  const spara = () => localStorage.setItem(MINNE, String(Math.round(nu())));

  avdelare.addEventListener("pointerdown", (handelse) => {
    if (handelse.button !== 0) return;
    handelse.preventDefault();
    avdelare.setPointerCapture(handelse.pointerId);
  });
  avdelare.addEventListener("pointermove", (handelse) => {
    if (avdelare.hasPointerCapture(handelse.pointerId)) satt(handelse.clientX - kant());
  });
  avdelare.addEventListener("lostpointercapture", spara);
  avdelare.addEventListener("dblclick", () => {
    avdelare.parentElement?.style.removeProperty("--listbredd");
    localStorage.removeItem(MINNE);
  });
  avdelare.addEventListener("keydown", (handelse) => {
    const steg = { ArrowLeft: -STEG, ArrowRight: STEG }[handelse.key];
    if (!steg) return;
    // Annars byter pilen också fil i listan.
    handelse.stopPropagation();
    handelse.preventDefault();
    satt(nu() + steg);
    spara();
  });

  const sparad = Number(localStorage.getItem(MINNE));
  // Ytan finns först när vyn är byggd.
  if (sparad > 0) queueMicrotask(() => satt(sparad));
  return avdelare;
}
