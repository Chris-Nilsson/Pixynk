// Filer samlade under mappen som de ligger i, i listor som byggs lite i taget.

import { el, knapp } from "./dom.js";
import { t, tal } from "./sprak.js";

/** Så många rader läggs till i taget, så att även stora listor visas direkt. */
const RADER = 200;

export function dela(sokvag: string): [mapp: string, namn: string] {
  const slut = sokvag.lastIndexOf("\\");
  return [sokvag.slice(0, Math.max(slut, 0)), sokvag.slice(slut + 1)];
}

/** Delar in i mappar, i den ordning som mapparna kommer första gången. */
export function gruppera<T>(filer: T[], sokvag: (fil: T) => string): [mapp: string, filer: T[]][] {
  const mappar = new Map<string, T[]>();
  for (const fil of filer) {
    const mapp = dela(sokvag(fil))[0];
    const redan = mappar.get(mapp);
    if (redan) redan.push(fil);
    else mappar.set(mapp, [fil]);
  }
  return [...mappar];
}

export const mapptext = (mapp: string) =>
  mapp || t("Direkt i den valda mappen", "Directly in the selected folder");

/** De första raderna, och en knapp för resten. */
export function radvis<T>(poster: T[], rad: (post: T) => HTMLElement): HTMLElement[] {
  const ruta = el("ul", { className: "filer" });
  let visade = 0;
  const fler = knapp("", visaFler, "lank");
  function visaFler(): void {
    ruta.append(...poster.slice(visade, visade + RADER).map(rad));
    visade = Math.min(visade + RADER, poster.length);
    fler.hidden = visade === poster.length;
    const kvar = tal(poster.length - visade);
    fler.textContent = t(`Visa fler, ${kvar} kvar`, `Show more, ${kvar} left`);
  }
  visaFler();
  return [ruta, fler];
}

/** Något som fälls ut. Innehållet byggs först när det behövs. */
export function utfallbar(
  rubrik: (Node | string)[],
  oppen: boolean,
  innehall: () => HTMLElement[],
  klass = "",
): HTMLDetailsElement {
  const element = el("details", { open: oppen, className: klass }, el("summary", {}, ...rubrik));
  if (oppen) element.append(...innehall());
  else element.addEventListener("toggle", () => element.append(...innehall()), { once: true });
  return element;
}
