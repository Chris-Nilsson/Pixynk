// Medan filer flyttas, återställs, raderas eller ångras: hur långt det har
// kommit, och en knapp som avbryter mellan två filer.

import * as api from "./api.js";
import type { Kopieringsrapport, Kopieringssvar } from "./api.js";
import { el, knapp } from "./dom.js";
import { storlek } from "./resultat.js";
import { antal, feltext, t, tal, tt } from "./sprak.js";

/** Så många hinder visas. */
const MAX_HINDER = 5;

export const filer = (n: number) => antal(n, t("fil", "file"), t("filer", "files"));

/** Filer och tomma mappar var för sig, till exempel "3 filer och 1 tom mapp". */
export function innehall(poster: { mapp?: boolean }[]): string {
  const mappar = poster.filter(({ mapp }) => mapp).length;
  const n = poster.length - mappar;
  return [
    ...(n > 0 || mappar === 0 ? [filer(n)] : []),
    ...(mappar > 0 ? [antal(mappar, t("tom mapp", "empty folder"), t("tomma mappar", "empty folders"))] : []),
  ].join(t(" och ", " and "));
}

/** Sidhuvudet, och ytan som resten ritas i. */
export function ram(plats: HTMLElement, steg: string, rubrik: string, tillbaka: HTMLElement | null): HTMLElement {
  const yta = el("div", { className: "kopieringsyta" });
  plats.dataset["steg"] = steg;
  plats.replaceChildren(el("header", {}, ...(tillbaka ? [tillbaka] : []), el("h1", {}, rubrik)), yta);
  return yta;
}

/** Kör en ändring och visar den i `plats`. Svaret är rapporten, eller varför inget gjordes. */
export async function utfor(
  plats: HTMLElement,
  rubrik: string,
  valda: { sokvag: string; storlek: number }[],
  starta: () => Promise<Kopieringssvar>,
): Promise<Kopieringsrapport | string> {
  const yta = ram(plats, "andrar", rubrik, null);
  const stapel = el("progress", { max: valda.length, value: 0 });
  const status = el("p", { role: "status" }, t(`0 av ${filer(valda.length)}`, `0 of ${filer(valda.length)}`));
  const fil = el("p", { className: "tyst" });
  const stangning = el(
    "p",
    { className: "varning", role: "alert", hidden: true },
    t("Fönstret kan stängas när det är klart eller stoppat.", "The window can be closed when this has finished or been stopped."),
  );
  const stopp = knapp(t("Stoppa", "Stop"), () => {
    stopp.disabled = true;
    void api.avbrytKopiering(false);
  });
  yta.append(stapel, status, fil, stangning);
  plats.querySelector("header")!.append(stopp);

  let klara = 0;
  let fragar = false;
  const klocka = setInterval(() => {
    // En fråga i taget, så att ingen händelse räknas två gånger.
    if (fragar) return;
    fragar = true;
    void api
      .kopieringslage(klara)
      .then((lage) => {
        if (!lage) return;
        klara += lage.handelser.length;
        stangning.hidden = !lage.vill_stanga;
        const nu = lage.fil && lage.fil[0] >= klara ? lage.fil : null;
        const del = nu ? nu[1] / Math.max(valda[nu[0]]?.storlek ?? 0, 1) : 0;
        stapel.value = klara + Math.min(del, 1);
        status.textContent = t(`${tal(klara)} av ${filer(valda.length)}`, `${tal(klara)} of ${filer(valda.length)}`);
        const planfil = valda[nu ? nu[0] : klara];
        fil.textContent = !planfil
          ? ""
          : nu
            ? t(
                `Läser original och kopia: ${planfil.sokvag}, ${storlek(nu[1])} av ${storlek(planfil.storlek)}`,
                `Reading original and copy: ${planfil.sokvag}, ${storlek(nu[1])} of ${storlek(planfil.storlek)}`,
              )
            : planfil.sokvag;
      })
      .finally(() => (fragar = false));
  }, 300);
  try {
    const svar = await starta();
    if ("klar" in svar) return svar.klar;
    const hinder = svar.stoppad.slice(0, MAX_HINDER).map((h) => (h.sokvag === null ? "" : `${h.sokvag}: `) + tt(h.orsak));
    return t(`Inget har ändrats. ${hinder.join(". ")}`, `Nothing was changed. ${hinder.join(". ")}`);
  } catch (orsak) {
    return feltext(orsak);
  } finally {
    clearInterval(klocka);
  }
}
