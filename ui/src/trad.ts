// Mappträdet med kryssrutor. Varje sida visar sina egna mappar i en egen
// spalt, och samma mapp står på samma rad. Varje nivå läses först när den öppnas.

import { grenar, type Gren, type Mappar, type Profil, type Text } from "./api.js";
import { el } from "./dom.js";
import { feltext, t, tt } from "./sprak.js";
import { arBlandad, arVald, kryssa } from "./urval.js";

type Sida = "a" | "b";

/** Grenarna som är öppna, så att trädet ser likadant ut när det läses om. */
const oppnade = new WeakMap<Mappar, Set<string>>();

export function byggTrad(profil: Profil, par: Mappar, vidAndring: () => void): HTMLElement {
  const rutor: { ruta: HTMLInputElement; nyckel: string }[] = [];
  const oppna = oppnade.get(par) ?? new Set();
  oppnade.set(par, oppna);
  const sidnamn = (sida: Sida) => (sida === "a" ? t("Källa", "Source") : t("Mål", "Target"));

  function uppdatera(): void {
    for (const { ruta, nyckel } of rutor) {
      ruta.checked = arVald(par.urval, nyckel);
      ruta.indeterminate = arBlandad(par.urval, nyckel);
    }
  }

  /** En mapp på båda sidor har en ruta i varje spalt, och de följs åt. */
  function kryssruta(sida: Sida, nyckel: string, namn: string): HTMLLabelElement {
    const ruta = el("input", { type: "checkbox", ariaLabel: `${namn}, ${sidnamn(sida)}` });
    ruta.addEventListener("change", () => {
      kryssa(par.urval, nyckel, ruta.checked);
      uppdatera();
      vidAndring();
    });
    rutor.push({ ruta, nyckel });
    return el("label", {}, ruta, namn);
  }

  function rad(niva: number, a: Node[], b: Node[]): HTMLElement {
    const element = el(
      "div",
      { className: "gren" },
      el("div", { className: "cell" }, ...a),
      el("div", { className: "cell" }, ...b),
    );
    element.style.setProperty("--niva", String(niva));
    return element;
  }

  const text = (innehall: string, klass = "tyst") => el("span", { className: klass }, innehall);

  async function fyll(lista: HTMLElement, gren: Gren, niva: number): Promise<void> {
    lista.replaceChildren(el("li", {}, rad(niva, [text(t("Läser…", "Reading…"))], [])));
    try {
      const svar = await grenar(par, profil.filter, gren.nyckel, gren.a, gren.b);
      lista.replaceChildren();
      if (svar.fel_a || svar.fel_b) {
        const fel = (orsak: Text | null) => (orsak ? [text(tt(orsak), "fel")] : []);
        lista.append(el("li", {}, rad(niva, fel(svar.fel_a), fel(svar.fel_b))));
      }
      lista.append(...svar.mappar.map((under) => mapprad(under, niva)));
      if (!lista.hasChildNodes()) {
        const tomt = (finns: string[]) => (finns.length > 0 ? [text(t("Inga undermappar", "No subfolders"))] : []);
        lista.append(el("li", {}, rad(niva, tomt(gren.a), tomt(gren.b))));
      }
      uppdatera();
    } catch (fel) {
      lista.replaceChildren(el("li", { className: "fel" }, feltext(fel)));
    }
  }

  function mapprad(gren: Gren, niva: number): HTMLLIElement {
    const lista = el("ul");
    lista.hidden = true;
    const pilar: HTMLButtonElement[] = [];

    function vik(): void {
      lista.hidden = !lista.hidden;
      for (const pil of pilar) pil.ariaExpanded = String(!lista.hidden);
      if (lista.hidden) oppna.delete(gren.nyckel);
      else oppna.add(gren.nyckel);
      if (!lista.hidden && !lista.hasChildNodes()) void fyll(lista, gren, niva + 1);
    }

    function cell(sida: Sida): Node[] {
      if (gren[sida].length === 0) return [text(t("Finns inte här", "Not here"))];
      const pil = el("button", { type: "button", className: "vik", ariaExpanded: "false" });
      pil.ariaLabel = `${t("Visa undermappar i", "Show subfolders in")} ${gren.namn}, ${sidnamn(sida)}`;
      pil.addEventListener("click", vik);
      pilar.push(pil);
      return [pil, kryssruta(sida, gren.nyckel, gren.namn)];
    }

    const element = el("li", {}, rad(niva, cell("a"), cell("b")), lista);
    if (oppna.has(gren.nyckel)) vik();
    return element;
  }

  const allt = t("Alla undermappar och filer", "All subfolders and files");
  const overst = el("ul");
  void fyll(overst, { nyckel: "", namn: "", a: [""], b: [""] }, 1);
  const trad = el(
    "div",
    {
      className: "trad",
      title: t(
        "En mapp som finns i både Källa och Mål väljs på båda ställena samtidigt.",
        "A folder that is in both Source and Target is selected in both at the same time.",
      ),
    },
    rad(0, [kryssruta("a", "", allt)], [kryssruta("b", "", allt)]),
    overst,
  );
  uppdatera();
  return trad;
}
