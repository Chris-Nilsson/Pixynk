// Medan filer jämförs: hur långt det har kommit.

import { ram } from "./andring.js";
import * as api from "./api.js";
import { el, knapp } from "./dom.js";
import { t, tt } from "./sprak.js";

/** Visar läget i stapeln och texten tills funktionen i svaret anropas. */
export function visaLage(stapel: HTMLProgressElement, text: HTMLElement): () => void {
  stapel.max = 1000;
  stapel.removeAttribute("value");
  text.textContent = t("Startar", "Starting");
  const klocka = setInterval(() => {
    void api.lage().then((lage) => {
      if (!lage || lage.par === 0) return;
      const del =
        lage.antal_par > 1
          ? t(`Mappar ${lage.par} av ${lage.antal_par}. `, `Folders ${lage.par} of ${lage.antal_par}. `)
          : "";
      text.textContent = del + tt(lage.text);
      if (lage.andel === null) stapel.removeAttribute("value");
      else stapel.value = lage.andel;
    });
  }, 250);
  return () => clearInterval(klocka);
}

/** Visar en egen sida medan något jämförs, med en knapp som avbryter. */
export async function foljJamforelsen<T>(
  plats: HTMLElement,
  rubrik: string,
  forklaring: string,
  starta: () => Promise<T>,
  /** Knappen som stoppar, och vad som händer när den trycks. */
  stoppa: { namn: string; tryckt?: () => void } = { namn: t("Stoppa", "Stop") },
): Promise<T> {
  const yta = ram(plats, "jamfor", rubrik, null);
  const stapel = el("progress");
  const text = el("p", { role: "status" });
  const stopp = knapp(stoppa.namn, () => {
    stopp.disabled = true;
    stoppa.tryckt?.();
    void api.avbryt(false);
  });
  yta.append(el("p", { className: "tyst" }, forklaring), stapel, text);
  plats.querySelector("header")!.append(stopp);
  const sluta = visaLage(stapel, text);
  try {
    return await starta();
  } finally {
    sluta();
  }
}
