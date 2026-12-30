// Den gamla och den nya versionen av en fil som ersattes, sida vid sida. Den
// gamla läses ur papperskorgen.

import { ram } from "./andring.js";
import { jamforVersioner, visaIUtforskaren, type Rad } from "./api.js";
import { storBild } from "./bilder.js";
import { el, knapp } from "./dom.js";
import { dela } from "./grupper.js";
import { sidklass, sidnamn, type Rapportfil } from "./kopieringsrapport.js";
import { avbrytLasning, grundrader, Skillnadsvy } from "./skillnad.js";
import { feltext, t, tt } from "./sprak.js";

/** De två filerna är det enda som jämförs. */
const RADEN = 0;

export async function visaVersioner(
  plats: HTMLElement,
  fil: Rapportfil,
  tillbaka: HTMLElement,
  bytTillbaka: () => void,
): Promise<void> {
  const yta = ram(plats, "laser", t("Jämför versionerna", "Compare the versions"), tillbaka);
  const fel = el("p", { className: "fel", role: "alert" });
  const status = el("p", { className: "tyst", role: "status" }, t("Läser versionerna", "Reading the versions"));
  yta.append(fel, status);
  avbrytLasning();
  let rad: Rad | undefined;
  try {
    const utfall = (await jamforVersioner(fil.rapport.tid, fil.nr))[0]!.utfall;
    if (typeof utfall === "object" && "klar" in utfall) rad = utfall.klar.rader[RADEN];
  } catch (orsak) {
    fel.textContent = feltext(orsak);
  }
  if (!yta.isConnected) return;
  status.remove();
  const [mapp, namn] = dela(fil.sokvag);
  const om = [
    el("div", { className: "rad" }, el("h3", {}, namn)),
    el("p", { className: "tyst" }, el("span", { className: `sidmarke ${sidklass(fil.till)}` }, sidnamn(fil.till)), ` ${mapp}`),
  ];
  plats.dataset["steg"] = "versioner";
  if (!rad?.a || !rad.b) {
    const lika = fel.textContent === "";
    yta.append(
      el("div", { className: "detalj" }, ...om, ...(lika ? [el("p", {}, t("Versionerna ser likadana ut.", "The versions look the same."))] : [])),
    );
    return;
  }

  const bilder = rad.a.bild && rad.b.bild;
  const skillnad = new Skillnadsvy(grundrader(rad, false), [false, true], bilder && rad.kategori !== "datum");
  const sida = (b: boolean) => {
    const version = (b ? rad.b : rad.a)!;
    const var_ = { par: 0, rad: RADEN, b };
    const visa = knapp(
      t("Visa i Utforskaren", "Show in File Explorer"),
      () => {
        fel.textContent = "";
        visaIUtforskaren(var_, true).catch((orsak: unknown) => (fel.textContent = feltext(orsak)));
      },
      "lank",
    );
    return el(
      "div",
      { className: "sida" },
      el("div", { className: "sidhuvud" }, el("h4", {}, b ? t("Den nya versionen", "The new version") : t("Den gamla versionen", "The old version")), visa),
      el("p", { className: "tyst" }, b ? t(`Ligger i ${sidnamn(fil.till)}`, `In the ${sidnamn(fil.till)}`) : t("Ligger i papperskorgen", "In the recycle bin")),
      ...(version.bild ? storBild(version, var_, true, [], (duk) => skillnad.ritad(duk)) : []),
    );
  };
  yta.append(
    el(
      "div",
      { className: "detalj" },
      ...om,
      ...(rad.vad ? [el("div", { className: "besked" }, el("p", {}, el("b", {}, tt(rad.vad))))] : []),
      el("div", { className: "sidor" }, sida(false), sida(true)),
      el("div", { className: "knappar" }, knapp(t("Byt tillbaka till den gamla versionen", "Swap back to the old version"), bytTillbaka)),
      skillnad.beskrivning,
      skillnad.tabell,
    ),
  );
  skillnad.las(0, RADEN, `${fil.rapport.tid}/${fil.nr}`);
}
