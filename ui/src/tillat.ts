// Rutorna som tillåter kopiering och papperskorgen för två mappar. Allt är av från början.

import * as api from "./api.js";
import type { Kopieringsval, Mappar, Till } from "./api.js";
import { el, knapp } from "./dom.js";
import { feltext, t, tt } from "./sprak.js";

export const alltTillatet = (val: Kopieringsval) =>
  val.hinder === null && val.pa && val.natverk.every((mapp) => mapp.pa);

/** Papperskorgen använder bara sidorna som filerna ligger på. */
export const papperskorgTillaten = (val: Kopieringsval, sidor: Till[]) =>
  val.hinder === null &&
  val.papperskorg &&
  val.natverk.every((mapp) => mapp.pa || !sidor.includes(mapp.sida === "mal" ? "malet" : "kallan"));

/** Vilka rutor som visas. */
type Vad = "allt" | "kopiering" | "papperskorg";

/**
 * Rutorna för mapparna och en till för varje nätverksmapp. `uppdatera` läser
 * om valen, som också går att göra på andra ställen.
 */
export function byggTillat(
  par: Mappar,
  andrad: (val: Kopieringsval) => void = () => {},
  vad: Vad = "allt",
): { element: HTMLElement; uppdatera: () => void } {
  const element = el("div", { className: "tillat" }, el("p", { className: "tyst" }, t("Kontrollerar mapparna", "Checking the folders")));

  function rita(val: Kopieringsval, fel = ""): void {
    const ruta = (text: string, pa: boolean, avstangd: boolean, spara: (pa: boolean) => Promise<null>) => {
      const kryss = el("input", { type: "checkbox", checked: pa, disabled: avstangd });
      kryss.addEventListener("change", () => {
        for (const annan of element.querySelectorAll("input")) annan.disabled = true;
        spara(kryss.checked).then(
          () => las(),
          (orsak: unknown) => las(feltext(orsak)),
        );
      });
      return el("label", {}, kryss, el("span", {}, text));
    };
    element.replaceChildren(
      ...(vad === "papperskorg"
        ? []
        : [
            ruta(
              t("Tillåt kopiering mellan de här mapparna", "Allow copying between these folders"),
              val.pa && val.hinder === null,
              val.hinder !== null,
              (pa) => api.tillatKopiering(par, pa),
            ),
          ]),
      ...(vad === "kopiering"
        ? []
        : [
            ruta(
              t(
                "Tillåt papperskorgen: flytta filer dit, återställ och töm",
                "Allow the recycle bin: move files there, restore and empty",
              ),
              val.papperskorg && val.hinder === null,
              val.hinder !== null,
              (pa) => api.tillatPapperskorg(par, pa),
            ),
          ]),
      ...val.natverk.map((mapp) => {
        const rad = ruta(
          t(`Tillåt också nätverksmappen ${mapp.sokvag}`, `Also allow the network folder ${mapp.sokvag}`),
          mapp.pa,
          !val.pa && !val.papperskorg,
          (pa) => api.tillatNatverk(par, mapp.sida, pa),
        );
        rad.classList.add("natverk");
        return rad;
      }),
      el(
        "p",
        { className: "tyst" },
        val.hinder
          ? tt(val.hinder)
          : t(
              "Inget kopieras eller flyttas förrän du har valt filer och sagt ja. Ett schema som du slår på gör det som står på schemats sida.",
              "Nothing is copied or moved until you have chosen files and said yes. A schedule that you turn on does what its page says.",
            ),
      ),
      ...(fel ? [el("p", { className: "fel", role: "alert" }, fel)] : []),
    );
    andrad(val);
  }

  async function las(fel = ""): Promise<void> {
    try {
      rita(await api.kopieringsval(par), fel);
    } catch (orsak) {
      element.replaceChildren(el("p", { className: "fel", role: "alert" }, feltext(orsak)));
    }
  }

  void las();
  return { element, uppdatera: () => void las() };
}

/**
 * Låter användaren tillåta kopieringen, eller papperskorgen för filer på
 * `korgsidor`. Svarar nej om något saknas.
 */
export function fragaOmTillat(par: Mappar, korgsidor: Till[] | null = null): Promise<boolean> {
  return new Promise((svara) => {
    const ruta = el("dialog", { className: "fraga" });
    const vidare = knapp(t("Fortsätt", "Continue"), () => ruta.close("ja"), "viktig");
    vidare.disabled = true;
    const { element } = byggTillat(
      par,
      (val) => (vidare.disabled = !(korgsidor ? papperskorgTillaten(val, korgsidor) : alltTillatet(val))),
      korgsidor ? "papperskorg" : "kopiering",
    );
    ruta.append(
      el(
        "p",
        {},
        korgsidor
          ? t("Papperskorgen är avstängd för mapparna:", "The recycle bin is turned off for the folders:")
          : t("Kopiering är avstängd för mapparna:", "Copying is turned off for the folders:"),
      ),
      el("p", { className: "sokvagar" }, par.a.sokvag, el("br"), par.b.sokvag),
      element,
      el(
        "p",
        { className: "tyst" },
        korgsidor
          ? t("Inget raderas av att flyttas till papperskorgen.", "Nothing is deleted by being moved to the recycle bin.")
          : t("Du ser vad som ska göras innan något kopieras.", "You see what will be done before anything is copied."),
      ),
      el("div", { className: "knappar" }, knapp(t("Avbryt", "Cancel"), () => ruta.close()), vidare),
    );
    ruta.addEventListener("close", () => {
      ruta.remove();
      svara(ruta.returnValue === "ja");
    });
    document.body.append(ruta);
    ruta.showModal();
  });
}
