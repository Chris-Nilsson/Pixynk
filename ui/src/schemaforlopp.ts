// Hur långt ett schema som körs har kommit. Uppgifterna kommer från en fil i
// appens egen mapp, så de finns även när Windows har startat körningen.

import type { Schemaforlopp } from "./api.js";
import { filer } from "./andring.js";
import { el } from "./dom.js";
import { dela, mapptext } from "./grupper.js";
import { kvartext } from "./kopieringslage.js";
import { sidnamn } from "./kopieringsrapport.js";
import { storlek } from "./resultat.js";
import { t, tal, tt } from "./sprak.js";

/** Andelen som är klar i steget, eller `null` om den inte är känd än. */
function andel(f: Schemaforlopp): number | null {
  if (f.steg === "jamfor") return f.andel === null ? null : f.andel / 1000;
  if (f.steg === "forbereder") return null;
  const del = f.alla_byte > 0 ? f.byte / f.alla_byte : f.filer / Math.max(f.alla_filer, 1);
  return Math.min(del, 1);
}

function sattStapel(stapel: HTMLProgressElement, f: Schemaforlopp | null): void {
  const del = f && andel(f);
  if (del === null) stapel.removeAttribute("value");
  else stapel.value = del;
}

const kvar = (f: Schemaforlopp) => (f.kvar === null ? null : t(`${kvartext(f.kvar)} kvar`, `${kvartext(f.kvar)} left`));

/** "Kopierar 120 av 298 filer, ca 4 min kvar". */
function kort(f: Schemaforlopp | null): string {
  if (!f || f.steg === "jamfor") {
    const del = f && andel(f);
    return t("Jämför mapparna", "Comparing the folders") + (del === null ? "" : `, ${Math.floor(del * 100)} %`);
  }
  if (f.steg === "forbereder") return t("Förbereder kopieringen", "Preparing to copy");
  const [klara, alla] = [tal(f.filer), filer(f.alla_filer)];
  if (f.steg === "rensar") return t(`Flyttar ${klara} av ${alla} till papperskorgen`, `Moving ${klara} of ${alla} to the recycle bin`);
  const text =
    f.steg === "kopierar" ? t(`Kopierar ${klara} av ${alla}`, `Copying ${klara} of ${alla}`) : t(`Verifierar ${klara} av ${alla}`, `Verifying ${klara} of ${alla}`);
  const tid = kvar(f);
  return tid ? `${text}, ${tid}` : text;
}

/** Något som visar en körning och ändras på plats, så att knappar bredvid inte byts ut. */
export interface Visare {
  element: HTMLElement;
  visa: (forlopp: Schemaforlopp | null) => void;
}

export const snurra = () => {
  const element = el("span", { className: "snurra" });
  element.setAttribute("aria-hidden", "true");
  return element;
};

/** En liten stapel och en rad text, till startsidan och listan. */
export function litetForlopp(): Visare {
  const text = el("span");
  const stapel = el("progress", { max: 1 });
  return {
    element: el("span", { className: "litet-forlopp" }, text, stapel),
    visa(forlopp) {
      text.textContent = kort(forlopp);
      sattStapel(stapel, forlopp);
    },
  };
}

/** Hela förloppet, till schemats egen sida. */
export function stortForlopp(): Visare {
  const steg = el("ol", { className: "steg" });
  const mappar = el("p", { className: "tyst" });
  const stapel = el("progress", { max: 1 });
  const text = el("p", { role: "status" });
  const siffror = [0, 1, 2, 3].map(() => [el("b"), el("span")] as const);
  const rutor = el("div", { className: "siffror" }, ...siffror.map((par) => el("div", { className: "siffra" }, ...par)));
  const nu = el("section", { className: "just-nu" });

  function visa(f: Schemaforlopp | null): void {
    const vilket = !f || f.steg === "jamfor" ? 0 : f.steg === "rensar" ? 3 : f.steg === "verifierar" ? 2 : 1;
    steg.replaceChildren(
      ...[
        t("Jämför", "Comparing"),
        t("Kopierar", "Copying"),
        t("Verifierar kopiorna", "Verifying the copies"),
        // Steget finns bara åt båda håll, och bara om något är raderat.
        ...(vilket === 3 ? [t("Flyttar till papperskorgen", "Moving to the recycle bin")] : []),
      ].map((namn, i) => {
        const rad = el("li", { className: i < vilket ? "ok" : "" }, `${i < vilket ? "✓" : `${i + 1}.`} ${namn}`);
        if (i === vilket) rad.ariaCurrent = "step";
        return rad;
      }),
    );
    const flera = f !== null && f.antal_par > 1 && f.par > 0;
    mappar.hidden = !flera;
    if (flera) mappar.textContent = t(`Mappar ${f.par} av ${f.antal_par}`, `Folders ${f.par} of ${f.antal_par}`);
    sattStapel(stapel, f);
    const raknas = f !== null && (f.steg === "kopierar" || f.steg === "verifierar");
    rutor.hidden = !raknas;
    text.hidden = raknas;
    text.textContent = f?.steg === "jamfor" && f.text.sv ? tt(f.text) : kort(f);
    nu.hidden = !raknas || !f.fil;
    if (!raknas) return;
    const verifierar = f.steg === "verifierar";
    const varden: [string, string][] = [
      [tal(f.filer), t(`av ${filer(f.alla_filer)}`, `of ${filer(f.alla_filer)}`)],
      [storlek(f.byte), t(`av ${storlek(f.alla_byte)}`, `of ${storlek(f.alla_byte)}`)],
      [f.hastighet === null ? "–" : `${storlek(f.hastighet)}/s`, t("hastighet just nu", "current speed")],
      [
        f.kvar === null ? "–" : kvartext(f.kvar),
        verifierar ? t("kvar av verifieringen", "left of the verification") : t("kvar av kopieringen", "left of the copying"),
      ],
    ];
    for (const [i, [varde, under]] of varden.entries()) {
      siffror[i]![0].textContent = varde;
      siffror[i]![1].textContent = under;
    }
    if (!f.fil) return;
    const [mapp, namn] = dela(f.fil.sokvag);
    const mot = sidnamn(f.fil.till);
    const fran = sidnamn(f.fil.till === "malet" ? "kallan" : "malet");
    nu.replaceChildren(
      el(
        "p",
        { className: "tyst" },
        verifierar
          ? t(`Verifieras just nu: kopian i ${mot} mot originalet i ${fran}`, `Verifying now: the copy in ${mot} against the original in ${fran}`)
          : t(`Kopieras just nu, från ${fran} till ${mot}`, `Copying now, from ${fran} to ${mot}`),
      ),
      el(
        "p",
        { className: "filen" },
        el("b", {}, namn),
        el("span", {}, t(`${storlek(f.fil.byte)} av ${storlek(f.fil.storlek)}`, `${storlek(f.fil.byte)} of ${storlek(f.fil.storlek)}`)),
      ),
      el("p", { className: "tyst" }, mapptext(mapp)),
    );
  }

  visa(null);
  return { element: el("div", { className: "lage" }, steg, mappar, stapel, text, rutor, nu), visa };
}
