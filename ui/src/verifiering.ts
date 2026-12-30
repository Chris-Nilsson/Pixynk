// Verifiera: läser varje fil helt på båda sidor och visar de som kan vara
// skadade. Inget rättas här. Användaren jämför och kopierar som vanligt.

import { filer, ram } from "./andring.js";
import * as api from "./api.js";
import type { Fynd, Profil, Verifierat, Verifieringssida, Verifieringssvar } from "./api.js";
import { el, fraga, knapp } from "./dom.js";
import { dela, mapptext, radvis } from "./grupper.js";
import { HASTIGHET, KVAR, kvartext, Takt } from "./kopieringslage.js";
import { sidklass, sidnamn } from "./kopieringsrapport.js";
import { mappnamn, storlek } from "./resultat.js";
import { feltext, t, tal, tt } from "./sprak.js";

export interface Vagar {
  tillbaka(): HTMLElement;
  /** Jämför mapparna, så att en hel version kan kopieras. */
  jamfor(): void;
}

const SIDOR = ["kallan", "malet"] as const;

/** Tider utan sekunder. */
const minut = (tid: string) => tid.slice(0, 16);

const rubrik = () => t("Verifiera", "Verify");

export async function visaVerifiering(
  plats: HTMLElement,
  profil: Profil,
  par: number,
  vagar: Vagar,
  besked = "",
): Promise<void> {
  const yta = ram(plats, "verifiera", rubrik(), vagar.tillbaka());
  let forut: Verifierat;
  try {
    forut = await api.verifierat(profil, par);
  } catch (orsak) {
    yta.append(el("p", { className: "fel", role: "alert" }, feltext(orsak)));
    return;
  }
  const starta = (borjaOm: boolean) => void kor(plats, profil, par, vagar, borjaOm);
  const { klar, paborjad } = forut;
  const mappar = profil.par[par]!;
  yta.append(
    ...(besked ? [el("p", { className: "varning", role: "status" }, besked)] : []),
    el("h2", {}, mappnamn(mappar)),
    el(
      "p",
      {},
      t(
        "Varje fil läses helt på båda sidor. En fil vars innehåll har ändrats, fast storlek och ändringstid är desamma, kan vara skadad.",
        "Every file is read in full on both sides. A file whose content has changed, although the size and modified time are the same, may be damaged.",
      ),
    ),
    el(
      "p",
      { className: "tyst" },
      t(
        "Inget ändras i mapparna. En kontrollsumma för varje fil sparas i Pixynks egen mapp på datorn och används nästa gång. Det kan ta flera timmar för ett stort arkiv, men går att pausa och fortsätta senare.",
        "Nothing is changed in the folders. A checksum for each file is saved in Pixynk's own folder on the computer and used next time. This can take several hours for a large archive, but you can pause and continue later.",
      ),
    ),
    el(
      "p",
      {},
      klar
        ? t(`Senast klar: ${minut(klar)}`, `Last finished: ${minut(klar)}`)
        : t(
            "De här mapparna har inte verifierats förut. Den första gången jämförs bara de två sidorna med varandra.",
            "These folders have not been verified before. The first time, the two sides are only compared with each other.",
          ),
    ),
    ...(paborjad
      ? [
          el(
            "p",
            {},
            t(
              `En verifiering från ${minut(paborjad[0])} är inte klar. ${filer(paborjad[1])} är lästa.`,
              `A verification from ${minut(paborjad[0])} is not finished. ${filer(paborjad[1])} read so far.`,
            ),
          ),
          el(
            "div",
            { className: "knappar" },
            knapp(t("Börja om", "Start over"), () => starta(true)),
            knapp(t("Fortsätt där du slutade", "Continue where you left off"), () => starta(false), "viktig"),
          ),
        ]
      : [el("div", { className: "knappar" }, knapp(t("Starta", "Start"), () => starta(false), "viktig"))]),
  );
}

/** Tiden som är kvar, i sekunder. Sidorna läses samtidigt eller efter varandra. */
function kvar(sidor: Verifieringssida[], takter: Takt[], samtidigt: boolean): number | null {
  const tider = sidor.map((sida, i) => {
    const rest = Math.max(sida.att_lasa - sida.last, 0);
    if (rest === 0) return 0;
    // Den andra sidan har inte börjat än. Räkna med samma fart som den första.
    const fart = takter[i]!.under(KVAR) || (samtidigt ? null : takter[0]!.under(KVAR));
    return fart ? rest / fart : null;
  });
  if (tider.includes(null)) return null;
  return samtidigt ? Math.max(...(tider as number[])) : (tider as number[]).reduce((a, b) => a + b, 0);
}

async function kor(plats: HTMLElement, profil: Profil, par: number, vagar: Vagar, borjaOm: boolean): Promise<void> {
  const yta = ram(plats, "verifierar", t("Verifierar", "Verifying"), null);
  const stopp = knapp(t("Pausa", "Pause"), () => {
    stopp.disabled = true;
    void api.avbrytVerifiering();
  });
  plats.querySelector("header")!.append(stopp);
  const status = el("p", { role: "status" }, t("Läser in mapparna", "Reading the folders"));
  const rutor = SIDOR.map((till) => {
    const stapel = el("progress", { max: 1 });
    const text = el("p", { className: "tyst" });
    const element = el(
      "section",
      { className: `del ${sidklass(till)}`, hidden: true },
      el("h3", {}, sidnamn(till)),
      stapel,
      text,
    );
    return { element, stapel, text };
  });
  yta.append(
    status,
    ...rutor.map((ruta) => ruta.element),
    el(
      "p",
      { className: "tyst" },
      t(
        "Datorn hålls vaken så länge. Om du pausar eller stänger Pixynk sparas det som är läst.",
        "The computer is kept awake meanwhile. If you pause or close Pixynk, what has been read is saved.",
      ),
    ),
  );
  const takter = SIDOR.map(() => new Takt());
  const klocka = setInterval(() => {
    void api.verifieringslage().then((lage) => {
      if (!lage?.sidor) return;
      const nu = performance.now();
      for (const [i, sida] of lage.sidor.entries()) {
        takter[i]!.mat(nu, sida.last);
        const { element, stapel, text } = rutor[i]!;
        const fart = takter[i]!.under(HASTIGHET);
        element.hidden = false;
        stapel.value = sida.att_lasa > 0 ? sida.last / sida.att_lasa : 1;
        text.textContent = [
          t(`${tal(sida.filer)} av ${filer(sida.alla_filer)}`, `${tal(sida.filer)} of ${filer(sida.alla_filer)}`),
          t(`${storlek(sida.last)} av ${storlek(sida.att_lasa)}`, `${storlek(sida.last)} of ${storlek(sida.att_lasa)}`),
          ...(fart ? [`${storlek(fart)}/s`] : []),
        ].join(" · ");
      }
      const rest = kvar(lage.sidor, takter, lage.samtidigt);
      status.textContent =
        rest === null
          ? t("Läser filerna", "Reading the files")
          : t(`Läser filerna, ${kvartext(rest)} kvar`, `Reading the files, ${kvartext(rest)} left`);
    });
  }, 500);
  try {
    const svar = await api.verifiera(profil, par, borjaOm);
    if (svar) visaSvar(plats, svar, vagar);
    else await visaVerifiering(plats, profil, par, vagar, t("Verifieringen är pausad. Det som är läst är sparat.", "The verification is paused. What has been read is saved."));
  } catch (orsak) {
    await visaVerifiering(plats, profil, par, vagar, `${feltext(orsak)}.`);
  } finally {
    clearInterval(klocka);
  }
}

function visaSvar(plats: HTMLElement, svar: Verifieringssvar, vagar: Vagar): void {
  const yta = ram(plats, "verifierat", rubrik(), vagar.tillbaka());
  const fel = el("p", { className: "fel", role: "alert", hidden: true });
  const visaFel = (orsak: unknown) => {
    fel.textContent = feltext(orsak);
    fel.hidden = false;
  };

  const rad = ([nr, fynd]: [number, Fynd]) => {
    const [mapp, namn] = dela(fynd.sokvag);
    const berorda = SIDOR.filter((_, i) => fynd.sidor[i]);
    const knappar = el("div", { className: "knappar" });
    for (const [i, till] of SIDOR.entries()) {
      if (!fynd.finns[i]) continue;
      knappar.append(
        knapp(t(`Visa i ${sidnamn(till)}`, `Show in ${sidnamn(till)}`), () => void api.visaFynd(nr, i === 1).catch(visaFel)),
      );
    }
    if (fynd.slag !== "olast") {
      const godkann = knapp(t("Godkänn som den är", "Accept as it is"), () => void godkannFilen());
      const godkannFilen = async () => {
        const ja = await fraga(
          t(
            `Godkänna ${namn} som den är nu?\nNästa verifiering utgår från innehållet som filen har nu. Filen ändras inte.`,
            `Accept ${namn} as it is now?\nThe next verification starts from the content the file has now. The file is not changed.`,
          ),
          t("Godkänn", "Accept"),
          t("Låt vara", "Leave as is"),
        );
        if (!ja) return;
        try {
          await api.godkannFynd(nr);
          godkann.replaceWith(el("span", { className: "ok" }, t("✓ Godkänd", "✓ Accepted")));
        } catch (orsak) {
          visaFel(orsak);
        }
      };
      knappar.append(godkann);
    }
    return el(
      "li",
      { className: "fynd" },
      el(
        "p",
        {},
        ...berorda.flatMap((till) => [el("span", { className: `sidmarke ${sidklass(till)}` }, sidnamn(till)), " "]),
        el("b", {}, namn),
      ),
      el("p", { className: "tyst" }, mapptext(mapp)),
      el("p", {}, `${tt(fynd.vad)}.`),
      knappar,
    );
  };
  const del = (slag: Fynd["slag"], namn: string, forklaring: string) => {
    const dessa = [...svar.fynd.entries()].filter(([, fynd]) => fynd.slag === slag);
    if (dessa.length === 0) return [];
    return [
      el(
        "section",
        { className: "del misslyckade" },
        el("h3", {}, `${namn}: ${filer(dessa.length)}`),
        ...(forklaring ? [el("p", {}, forklaring)] : []),
        ...radvis(dessa, rad),
      ),
    ];
  };

  const molnet = svar.sidor[0].i_molnet + svar.sidor[1].i_molnet;
  const bra = svar.antal_fynd === 0;
  const forsta = svar.sidor.every((sida) => sida.som_forut === 0);
  yta.append(
    el(
      "h2",
      { className: bra ? "ok" : "varning" },
      bra
        ? t("✓ Inga skadade filer hittades", "✓ No damaged files were found")
        : t(`${filer(svar.antal_fynd)} att titta på`, `${filer(svar.antal_fynd)} to look at`),
    ),
    fel,
    ...del(
      "skadad",
      t("Kan vara skadad", "May be damaged"),
      t(
        "Välj Jämför nedan om det finns en hel version på den andra sidan. Då visas filen bland dem som skiljer, och du kan kopiera den hela versionen.",
        "Choose Compare below if there is an intact version on the other side. The file is then shown among those that differ, and you can copy the intact version.",
      ),
    ),
    ...del("olika", t("Innehållet skiljer", "The content differs"), ""),
    ...del("olast", t("Gick inte att läsa", "Could not be read"), ""),
    ...(svar.antal_fynd > svar.fynd.length
      ? [
          el(
            "p",
            { className: "varning" },
            t(`Bara de första ${filer(svar.fynd.length)} visas.`, `Only the first ${filer(svar.fynd.length)} are shown.`),
          ),
        ]
      : []),
    ...SIDOR.map((till, i) => {
      const sida = svar.sidor[i]!;
      return el(
        "section",
        { className: `del ${sidklass(till)}` },
        el("h3", {}, sidnamn(till)),
        el("p", {}, `${filer(sida.filer)}, ${storlek(sida.storlek)}`),
        ...(forsta
          ? []
          : [
              el(
                "p",
                { className: "tyst" },
                t(
                  `${filer(sida.som_forut)} har samma innehåll som förra gången`,
                  `${filer(sida.som_forut)} with the same content as last time`,
                ),
              ),
            ]),
      );
    }),
    el(
      "p",
      {},
      t(
        `${filer(svar.lika)} har samma innehåll på båda sidor.`,
        `${filer(svar.lika)} with the same content on both sides.`,
      ),
      ...(svar.skiljer + svar.ensamma > 0
        ? [
            t(
              ` ${filer(svar.skiljer + svar.ensamma)} skiljer eller finns bara på den ena sidan. Jämför visar vilka.`,
              ` ${filer(svar.skiljer + svar.ensamma)} differ or exist on one side only. Compare shows which.`,
            ),
          ]
        : []),
    ),
    ...(molnet > 0
      ? [
          el(
            "p",
            { className: "varning" },
            t(
              `${filer(molnet)} finns bara i molnet och har inte lästs.`,
              `${filer(molnet)} only in the cloud and not read.`,
            ),
          ),
        ]
      : []),
    ...(bra
      ? [
          el(
            "p",
            { className: "tyst" },
            t(
              "Skador som fanns redan vid den första verifieringen, och som är likadana på båda sidor, går inte att upptäcka.",
              "Damage that already existed at the first verification, and is identical on both sides, cannot be detected.",
            ),
          ),
        ]
      : []),
    el("div", { className: "planstatus" }, el("div", { className: "knappar" }, knapp(t("Jämför", "Compare"), vagar.jamfor, "viktig"))),
  );
}
