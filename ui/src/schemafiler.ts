// Filerna från ett schemas senaste körning som inte är kopierade: raderade på
// ena sidan, sådana som skiljer, och nya som väntar.

import { filer, ram } from "./andring.js";
import type { Schemafiler, Schemagrupp } from "./api.js";
import { el, knapp } from "./dom.js";
import { radvis } from "./grupper.js";
import { t, tal, tt } from "./sprak.js";

interface Sida {
  rubrik: string;
  nar: string;
  tillbaka: HTMLElement;
  /** Jämför filerna som väntar, och visar den här sida vid sida. */
  oppna: (par: number, sokvag: string) => void;
}

const RUBRIKER: Record<Schemagrupp["slag"], () => [string, string]> = {
  raderad: () => [
    t("Raderade på ena sidan", "Deleted on one side"),
    t(
      "De har funnits på båda sidor men är borta från den ena. Vid varje fil står varför den väntar.",
      "They have been on both sides but are gone from one. Each file says why it is waiting.",
    ),
  ],
  skiljer: () => [
    t("Skiljer mellan Källa och Mål", "Differ between Source and Target"),
    t("Schemat har inte ersatt någon av dem.", "The schedule has not replaced any of them."),
  ],
  ny: () => [
    t("Finns bara på en sida och är inte kopierade", "On one side only and not copied"),
    "",
  ],
};

function varFinns({ slag }: Schemagrupp, { kalla, mal }: Schemagrupp["filer"][number]): string {
  const iKalla = kalla !== null;
  if (iKalla && mal !== null) return "";
  if (slag === "raderad") {
    return iKalla
      ? t("Finns i Källa, borta från Mål", "In Source, gone from Target")
      : t("Finns i Mål, borta från Källa", "In Target, gone from Source");
  }
  return iKalla ? t("Bara i Källa", "Only in Source") : t("Bara i Mål", "Only in Target");
}

/** Med `oppna` går det att klicka på filerna. */
export function byggGrupp(g: Schemagrupp, oppna?: (sokvag: string) => void): HTMLElement {
  const [rubrik, forklaring] = RUBRIKER[g.slag]();
  const rad = (fil: Schemagrupp["filer"][number]) => {
    const { kalla, mal, vad } = fil;
    const namn = kalla !== null && mal !== null && kalla !== mal ? `${kalla} → ${mal}` : (kalla ?? mal ?? "");
    const under = [varFinns(g, fil), vad ? tt(vad) : ""].filter(Boolean).join(". ");
    const sokvag = kalla ?? mal ?? "";
    return el(
      "li",
      {},
      el("p", {}, oppna ? knapp(namn, () => oppna(sokvag), "lank") : namn),
      el("span", { className: "tyst" }, under),
    );
  };
  const flera = g.antal - g.filer.length;
  return el(
    "section",
    { className: "del" },
    el("h3", {}, `${rubrik}: ${tal(g.antal)}`),
    ...(forklaring ? [el("p", { className: "tyst" }, forklaring)] : []),
    ...radvis(g.filer, rad),
    ...(flera > 0
      ? [el("p", { className: "tyst" }, t(`Och ${filer(flera)} till. Alla syns i jämförelsen.`, `And ${filer(flera)} more. All of them are in the comparison.`))]
      : []),
  );
}

export function visaFilerna(plats: HTMLElement, par: Schemafiler[], sida: Sida): void {
  const yta = ram(plats, "schemafiler", t("Filer som väntar", "Files waiting"), sida.tillbaka);
  const medFiler = par.filter(({ grupper }) => grupper.length > 0);
  yta.append(
    el(
      "div",
      { className: "topp" },
      el(
        "span",
        {},
        `${sida.rubrik}, ${sida.nar}. `,
        el(
          "span",
          { className: "tyst" },
          t(
            "Klicka på en fil för att se den och välja vad som ska hända: kopiera, lägga i papperskorgen eller välja version. Sedan går det att bläddra bland filerna.",
            "Click a file to see it and choose what to do: copy, move to the recycle bin or choose a version. You can then step through the files.",
          ),
        ),
      ),
    ),
    ...(medFiler.length === 0 ? [el("p", {}, t("Det finns inga filer att visa.", "There are no files to show."))] : []),
    ...par.flatMap(({ mappar, grupper }, nr) => [
      ...(medFiler.length > 1 && grupper.length > 0 ? [el("h2", {}, mappar.join(t(" och ", " and ")))] : []),
      ...grupper.map((grupp) => byggGrupp(grupp, (sokvag) => sida.oppna(nr, sokvag))),
    ]),
  );
}
