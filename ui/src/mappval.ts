// Rutan där en mapp väljs. Den visar bara mappar och kan inte ändra något.

import { mappstart, valjMapp, visaMapp, type Mapp, type Visning } from "./api.js";
import { el, knapp } from "./dom.js";
import { feltext, t, tt } from "./sprak.js";

const SERVRAR = "servrar";

/** Datorerna och NAS:arna som användaren har skrivit namnet på. */
function sparadeServrar(): string[] {
  const text = localStorage.getItem(SERVRAR);
  return text ? text.split("\\") : [];
}

/** Ett datornamn kan inte innehålla `\`, så det skiljer namnen åt. */
const sparaServrar = (servrar: string[]) => localStorage.setItem(SERVRAR, servrar.join("\\"));

const sammaNamn = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

function minnsServer(server: string): void {
  const servrar = sparadeServrar();
  if (!servrar.some((s) => sammaNamn(s, server))) sparaServrar([...servrar, server]);
}

/** Tidigare versioner sparade använda mappar, och bara en enda server. */
function stadaGamla(): void {
  const nas = localStorage.getItem("nas");
  if (nas) minnsServer(nas);
  localStorage.removeItem("nas");
  for (const namn of ["natverk", "mapp-kalla", "mapp-mal", "mapp-rapport"]) localStorage.removeItem(namn);
}

/** Ger den valda mappen, eller null om rutan stängs. */
export function valjMappIRuta(
  rubrik: string,
  borja = "",
): Promise<Mapp | null> {
  return new Promise((svara) => {
    let vald: Mapp | null = null;
    let senaste = 0;

    const falt = el("input", {
      type: "text",
      spellcheck: false,
      placeholder: t("D:\\Bilder eller \\\\server\\delning", "D:\\Pictures or \\\\server\\share"),
      ariaLabel: t("Sökväg", "Path"),
    });
    const fel = el("p", { className: "fel", role: "alert" });
    const genvagar = el("div", { className: "genvagar" });
    const lista = el("ul", { className: "mapplista" });
    const upp = knapp(t("Upp", "Up"), () => {});
    const valj = knapp(t("Välj den här mappen", "Select this folder"), () => void bekrafta(), "viktig");
    const serverrad = el(
      "p",
      { className: "tyst", hidden: true },
      t("Delade mappar. ", "Shared folders. "),
      knapp(t("Alla datorer och NAS:ar", "All computers and NAS devices"), visaServrar, "lank"),
    );
    const ruta = el("dialog", { className: "mappval" });

    const arServer = (sokvag: string) => /^\\\\[^\\]+$/.test(sokvag);

    function fyll(visning: Visning): void {
      const server = arServer(visning.sokvag);
      serverrad.hidden = !server;
      valj.disabled = server;
      const ovanfor = visning.upp;
      falt.value = visning.sokvag;
      upp.disabled = ovanfor === null;
      upp.onclick = () => ovanfor !== null && void visa(ovanfor);
      lista.replaceChildren(
        ...visning.mappar.map((mapp) =>
          el("li", {}, knapp(mapp.namn, () => void visa(mapp.sokvag))),
        ),
      );
      if (visning.mappar.length === 0) {
        const text = server ? t("Inga delade mappar", "No shared folders") : t("Inga undermappar", "No subfolders");
        lista.append(el("li", { className: "tyst" }, text));
      }
      lista.scrollTop = 0;
    }

    /** Visar de sparade datorerna och ett fält för en ny. */
    function visaServrar(): void {
      const namn = el("input", { type: "text", spellcheck: false });
      const skicka = () => {
        const [server] = namn.value.trim().replace(/^[\\/]+/, "").split(/[\\/]/);
        if (server) {
          void visaServer(server);
          return;
        }
        fel.textContent = t(
          "Skriv namnet på en NAS eller dator först.",
          "Enter the name of a NAS or computer first.",
        );
        namn.focus();
      };
      const servrar = sparadeServrar();
      namn.addEventListener("keydown", (handelse) => {
        if (handelse.key !== "Enter") return;
        handelse.preventDefault();
        skicka();
      });
      senaste++;
      fel.textContent = "";
      lista.ariaBusy = "false";
      serverrad.hidden = true;
      valj.disabled = true;
      upp.disabled = true;
      falt.value = "";
      lista.replaceChildren(
        ...servrar.map((server) => {
          const glom = knapp(t("Glöm", "Forget"), () => {
            sparaServrar(sparadeServrar().filter((s) => s !== server));
            visaServrar();
          });
          glom.ariaLabel = t(`Glöm ${server}`, `Forget ${server}`);
          return el("li", { className: "server" }, knapp(server, () => void visaServer(server)), glom);
        }),
        el(
          "li",
          { className: "nas" },
          el(
            "label",
            {},
            servrar.length > 0
              ? t("Lägg till en NAS eller dator", "Add a NAS or computer")
              : t("Namnet på din NAS eller dator", "The name of your NAS or computer"),
            namn,
          ),
          knapp(t("Visa delade mappar", "Show shared folders"), skicka, "viktig"),
          el(
            "p",
            { className: "tyst" },
            t(
              "Namnet står i Utforskaren under Nätverk. Det sparas när datorn har svarat.",
              "The name is shown in File Explorer under Network. It is saved once the computer has answered.",
            ),
          ),
        ),
      );
      namn.focus();
    }

    function visaServer(server: string): Promise<void> {
      return ladda(async () => {
        const nummer = senaste;
        const visning = await visaMapp(`\\\\${server}`);
        minnsServer(server);
        if (nummer === senaste) fyll(visning);
      });
    }

    // Ett långsamt svar får inte skriva över en mapp som öppnats senare.
    async function ladda(arbete: () => Promise<void>): Promise<void> {
      fel.textContent = "";
      lista.ariaBusy = "true";
      const nummer = ++senaste;
      try {
        await arbete();
      } catch (orsak) {
        if (nummer === senaste) fel.textContent = feltext(orsak);
      } finally {
        if (nummer === senaste) lista.ariaBusy = "false";
      }
    }

    function visa(sokvag: string): Promise<void> {
      return ladda(async () => {
        const nummer = senaste;
        const visning = await visaMapp(sokvag);
        if (nummer !== senaste) return;
        fyll(visning);
      });
    }

    /** Öppnar den första mappen som går att läsa. */
    function borjaVisa(): Promise<void> {
      return ladda(async () => {
        const nummer = senaste;
        const start = await mappstart();
        if (nummer !== senaste) return;
        genvagar.append(
          ...start.genvagar.map((g) => knapp(tt(g.namn), () => void visa(g.sokvag))),
          knapp(t("Nätverk", "Network"), visaServrar, "natverk"),
        );
        let problem = "";
        for (const plats of [borja, start.sokvag]) {
          if (plats === "") continue;
          try {
            const visning = await visaMapp(plats);
            if (nummer !== senaste) return;
            fyll(visning);
            fel.textContent = problem;
            return;
          } catch (orsak) {
            problem ||= feltext(orsak);
          }
        }
        if (nummer === senaste) fel.textContent = problem;
      });
    }

    function bekrafta(): Promise<void> {
      return ladda(async () => {
        const nummer = senaste;
        const mapp = await valjMapp(falt.value);
        if (nummer !== senaste) return;
        vald = mapp;
        ruta.close();
      });
    }

    falt.addEventListener("keydown", (handelse) => {
      if (handelse.key === "Enter") {
        handelse.preventDefault();
        void visa(falt.value);
      }
    });
    ruta.append(
      el("h2", {}, rubrik),
      genvagar,
      el("div", { className: "sokvag" }, falt, knapp(t("Öppna", "Open"), () => void visa(falt.value)), upp),
      fel,
      serverrad,
      lista,
      el("div", { className: "knappar" }, knapp(t("Avbryt", "Cancel"), () => ruta.close()), valj),
    );
    ruta.addEventListener("close", () => {
      senaste++;
      ruta.remove();
      svara(vald);
    });
    document.body.append(ruta);
    ruta.showModal();
    stadaGamla();
    void borjaVisa();
  });
}
