// Jämför, väljer och kopierar som en användare. Körs inuti sidan av
// prova_kopiera.ps1. `steg` är "kopiera", "rapport", "papperskorg", "pausa" eller
// "fortsatt".
async (steg, mappar) => {
  const vanta = async (vad, villkor) => {
    for (let i = 0; i < 600; i++) {
      const svar = villkor();
      if (svar) return svar;
      await new Promise((klar) => setTimeout(klar, 100));
    }
    throw new Error(`Hände inte: ${vad}. Sidan visar: ${document.body.innerText}`);
  };
  const vila = (tid) => new Promise((klar) => setTimeout(klar, tid));
  const alla = (vad, i = document) => [...i.querySelectorAll(vad)];
  const knapp = (text, i = document) =>
    vanta(`knappen ${text}`, () => alla("button", i).find((k) => k.textContent === text && !k.disabled && !k.hidden));
  const klicka = async (text, i) => (await knapp(text, i)).click();
  const kontrollera = (vad, sant) => {
    if (!sant) throw new Error(`Fel: ${vad}. Sidan visar: ${document.body.innerText}`);
  };
  const resultat = document.getElementById("resultatvy");
  const vy = document.getElementById("kopieringsvy");
  const rapporten = async () => {
    await vanta("rapporten", () => vy.dataset.steg === "rapport");
    for (const mapp of alla("details", vy)) mapp.open = true;
    // Det som fälls ut byggs strax efteråt.
    await vila(300);
    return vy.innerText;
  };

  await vanta("start", () => document.body.dataset.klar);
  const sprak = document.getElementById("sprak");
  sprak.value = "sv";
  sprak.dispatchEvent(new Event("change"));

  if (steg === "rapport") {
    // De tidigare rapporterna går att läsa utan att jämföra.
    await klicka("Tidigare rapporter");
    (await vanta("listan över rapporter", () => vy.querySelector(".rapporter button"))).click();
    const text = await rapporten();
    // En fil och en mapp som finns går att visa. Fönstret säger ifrån annars.
    await klicka("Visa den ersatta filen", vy);
    await klicka("Visa mappen", vy);
    await vila(3000);
    const fel = vy.querySelector("[role=alert]").textContent;
    if (fel) throw new Error(`Filen kunde inte visas: ${fel}`);
    // Den gamla och den nya versionen sida vid sida.
    await klicka("Jämför versionerna", vy);
    await vanta("versionerna", () => vy.dataset.steg === "versioner" && alla(".sida", vy).length === 2);
    const versioner = vy.innerText;
    kontrollera("båda versionerna", versioner.includes("Den gamla versionen") && versioner.includes("Den nya versionen"));
    kontrollera("inget fel", !vy.querySelector("[role=alert]").textContent);
    await klicka("Till rapporten", vy);
    await rapporten();
    return `${text}\n${versioner}`;
  }

  const pausad = document.getElementById("pausat");
  if (steg === "fortsatt") {
    // Pausen finns kvar fast Pixynk har varit stängt.
    await vanta("den pausade kopieringen", () => !pausad.hidden && pausad.innerText.includes("Kopieringen är pausad"));
    const kvar = pausad.innerText;
    kontrollera("vad som är kvar", kvar.includes("1 fil") && kvar.includes("kvar"));
    await klicka("Fortsätt", pausad);
    await vanta("att kopieringen är klar", () => vy.dataset.steg === "rapport" && vy.innerText.includes("Kopieringen är klar"));
    const text = await rapporten();
    kontrollera("filen", text.includes("bara.jpg"));
    await klicka("Till mapparna", vy);
    await vanta("att inget är pausat", () => pausad.hidden);
    return `${kvar}\n${text}`;
  }

  const filter = (text) => alla(".filter button", resultat).find((k) => k.textContent.startsWith(text));
  const profil = document.getElementById("profiler");
  profil.value = "";
  profil.dispatchEvent(new Event("change"));
  for (const [nummer, sokvag] of [mappar.kalla, mappar.mal].entries()) {
    alla("[data-sida]")[nummer].click();
    const ruta = await vanta("mapprutan", () => document.querySelector("dialog.mappval"));
    // Rutan visar först systemdisken.
    await vanta("mapplistan", () => ruta.querySelector("input").value && !ruta.querySelector("[aria-busy=true]"));
    ruta.querySelector("input").value = sokvag;
    await klicka("Välj den här mappen", ruta);
    await vanta(`${sokvag} vald`, () => !ruta.isConnected);
  }

  if (steg === "pausa") {
    await klicka("Jämför");
    await vanta("resultatet", () => !resultat.hidden);
    filter("Bara i Mål").click();
    for (const mapp of alla(".mapprad[aria-expanded=false]", resultat)) mapp.click();
    alla(".filrad", resultat).find((rad) => rad.innerText.includes("bara.jpg")).click();
    await klicka("Till Källa", resultat.querySelector(".detalj"));
    await klicka("Kopiera 1 fil", resultat);
    await vanta("planen", () => vy.dataset.steg === "plan" && !vy.hidden);
    await klicka("Kopiera 1 fil", vy);
    await klicka("Pausa", vy);
    await vanta("pausen", () => vy.dataset.steg === "rapport" && vy.innerText.includes("Kopieringen är pausad"));
    const text = vy.innerText;
    await knapp("Fortsätt", vy);
    await klicka("Till resultatet", vy);
    await klicka("Till mapparna", resultat);
    await vanta("pausen på startsidan", () => !pausad.hidden && pausad.innerText.includes("Kopieringen är pausad"));
    return text;
  }

  if (steg === "papperskorg") {
    // En fil flyttas till papperskorgen från resultatet.
    await klicka("Jämför");
    await vanta("resultatet", () => !resultat.hidden);
    filter("Alla som skiljer").click();
    for (const mapp of alla(".mapprad[aria-expanded=false]", resultat)) mapp.click();
    alla(".filrad", resultat).find((rad) => rad.innerText.includes("inte heller.jpg")).click();
    await klicka("Till papperskorgen", resultat);
    const tillat = await vanta("frågan om papperskorgen", () => document.querySelector("dialog.fraga .tillat input"));
    kontrollera("papperskorgen är av från början", !tillat.checked);
    tillat.click();
    await klicka("Fortsätt", document.querySelector("dialog.fraga"));
    await klicka("Flytta 1 fil till papperskorgen", vy);
    // Filen finns bara här, så det krävs ett ja till.
    await klicka("Flytta ändå");
    await vanta("resultatet igen", () => !resultat.hidden);
    kontrollera("filen räknas som flyttad", filter("✓ I papperskorgen").textContent.includes("1"));

    // Papperskorgen visar den och filen som ersattes. Den ena återställs.
    await klicka("Öppna papperskorgen", resultat);
    const oppen = () => vanta("papperskorgen", () => vy.dataset.steg === "papperskorg");
    const rad = (namn) =>
      vanta(`${namn} i papperskorgen`, () => alla("tbody tr", vy).find((rad) => rad.innerText.includes(namn)));
    await oppen();
    const lista = vy.innerText;
    kontrollera("två filer", alla("tbody tr", vy).length === 2);
    kontrollera("den ersatta filen", (await rad("olika.jpg")).innerText.includes("Ersatt vid kopiering"));
    (await rad("inte heller.jpg")).querySelector("input").click();
    await klicka("Återställ 1 fil", vy);
    await vanta("återställningen", () => vy.innerText.includes("✓ 1 fil tillbaka på sin plats."));
    await oppen();
    kontrollera("en fil kvar", alla("tbody tr", vy).length === 1);

    // Den ersatta filen byter plats med den nya.
    await klicka("Byt tillbaka", await rad("olika.jpg"));
    await klicka("Byt tillbaka", await vanta("frågan om att byta", () => document.querySelector("dialog.fraga")));
    await vanta("bytet", () => vy.innerText.includes("✓ 1 fil tillbaka på sin plats. Den nya versionen"));
    await oppen();
    kontrollera("den nya versionen", (await rad("olika.jpg")).innerText.includes("Bytt mot en äldre"));
    kontrollera("fortfarande en fil", alla("tbody tr", vy).length === 1);

    // Filerna som ser likadana ut visas för sig, och kan inte kopieras.
    await klicka("Till resultatet", vy);
    await vanta("resultatet igen", () => !resultat.hidden);
    filter("Ser likadana ut").click();
    const likamapp = await vanta("de lika filerna", () => alla(".mapprad", resultat).find((rad) => rad.innerText.includes("2010")));
    kontrollera("de räknas som lika", likamapp.innerText.includes("Ser likadana ut 1"));
    kontrollera("bara papperskorgen går att välja", alla("button", likamapp).length === 1);
    if (likamapp.ariaExpanded === "false") likamapp.click();
    (await vanta("en lik fil", () => alla(".filrad", resultat).find((rad) => rad.innerText.includes("bara.jpg")))).click();
    kontrollera("båda sidorna visas", alla(".detalj .sida", resultat).length === 2);
    kontrollera("den kan inte kopieras", !resultat.querySelector(".versionsval, .kopiering button"));
    await klicka("Tillbaka till översikten", resultat);
    kontrollera("översikten", resultat.querySelector(".oversikt"));

    // Kopieringen av en fil ångras.
    await klicka("Till mapparna", resultat);
    await klicka("Tidigare rapporter");
    const kopiering = () =>
      alla(".rapporter button", vy).find((k) => / Kopiering$/.test(k.textContent));
    (await vanta("rapporten över kopieringen", kopiering)).click();
    await rapporten();
    const fil = alla("li li", vy).find((rad) => rad.innerText.includes("bara.jpg"));
    await klicka("Ångra", fil);
    await klicka("Ångra kopieringen");
    await vanta("att kopieringen är ångrad", () => vy.innerText.includes("✓ Kopieringen av 1 fil är ångrad."));
    const angrad = await rapporten();
    kontrollera("rubriken säger vad som är ångrat", vy.querySelector("h2").textContent.includes("1 är ångrad"));

    // Båda filerna raderas för gott, efter en egen fråga.
    await klicka("Tidigare rapporter", vy);
    await klicka("Till mapparna", vy);
    await klicka("Papperskorg");
    await oppen();
    kontrollera("den ångrade kopian", (await rad("bara.jpg")).innerText.includes("Ångrad kopiering"));
    vy.querySelector("thead input").click();
    await klicka("Radera 2 filer för gott", vy);
    await klicka("Radera för gott");
    await vanta("raderingen", () => vy.innerText.includes("✓ 2 filer raderade för gott."));
    await vanta("en tom papperskorg", () => vy.innerText.includes("Papperskorgen är tom."));
    return `${lista}\n${angrad}`;
  }

  const tillat = () => document.querySelector(".tillat input");
  await vanta("rutan för kopiering", () => tillat() && !tillat().disabled);
  kontrollera("kopiering är av från början", !tillat().checked);
  await klicka("Jämför");
  await vanta("resultatet", () => !resultat.hidden);

  // En tom mapp som saknas i Mål visas för sig.
  filter("Tomma mappar").click();
  for (const mapp of alla(".mapprad[aria-expanded=false]", resultat)) mapp.click();
  kontrollera("den tomma mappen", alla(".filrad", resultat).length === 1 && resultat.innerText.includes("Höst"));

  // Allt som bara finns på en sida, och en fil som ersätts.
  await klicka("Markera allt i Källa (4)", resultat);
  await klicka("Markera allt i Mål (2)", resultat);
  filter("Innehållet skiljer").click();
  alla(".mapprad", resultat)[0].click();
  alla(".filrad", resultat).find((rad) => rad.innerText.includes("olika.jpg")).click();
  resultat.querySelector(".detalj .versionsval .kalla").click();
  await klicka("Kopiera 6 filer och 1 tom mapp", resultat);
  const fraga = await vanta("frågan om kopiering", () => document.querySelector("dialog.fraga"));
  const kryss = await vanta("rutan för kopiering", () => fraga.querySelector(".tillat input"));
  kontrollera("båda mapparna visas", fraga.innerText.includes(mappar.kalla) && fraga.innerText.includes(mappar.mal));
  kontrollera("ingen nätverksmapp", !fraga.querySelector(".natverk"));
  kryss.click();
  await klicka("Fortsätt", fraga);
  await vanta("planen", () => vy.dataset.steg === "plan" && !vy.hidden);

  // Under tiden ändras en fil. Den nya kontrollen måste hitta det.
  await vila(2000);
  for (const mapp of alla("details", vy)) mapp.open = true;
  await vila(300);
  for (const fil of ["inte vald.jpg", "inte heller.jpg"]) {
    (await vanta(fil, () => vy.querySelector(`button[aria-label="Hoppa över ${fil}"]`))).click();
  }
  const stopp = await vanta("spärren", () => vy.querySelector(".planstatus [role=alert]"));
  const hinder = stopp.innerText;
  kontrollera("ingen kopiering när en fil är ändrad", alla(".viktig", vy).every((k) => k.disabled));
  await klicka("Hoppa över 1 fil", stopp);
  const start = await knapp("Kopiera 3 filer och 1 tom mapp", vy);
  const plan = vy.innerText;
  // Det som vyn visar medan kopieringen pågår.
  const lagen = new Set();
  const matare = setInterval(() => vy.dataset.steg === "kopierar" && lagen.add(vy.innerText), 50);
  start.click();
  const rapport = await rapporten();
  clearInterval(matare);
  const visat = [...lagen];
  for (const [vad, krav] of [
    ["antalet filer under kopieringen", /[1-3]\s+av 3 filer/],
    ["filen som arbetas med", /(Kopieras|Verifieras) just nu.*\n+.*\.jpg/],
    ["en klar fil i listan", /✓ .*\.jpg\s+Kopierad/],
  ]) {
    if (!visat.some((text) => krav.test(text))) throw new Error(`Visades inte: ${vad}. ${visat.join("\n---\n")}`);
  }

  // Resultatet säger tydligt vad som är gjort, och det räknas inte igen.
  await klicka("Till resultatet", vy);
  await vanta("resultatet igen", () => !resultat.hidden);
  kontrollera("beskedet överst", resultat.querySelector(".kopierat").innerText.includes("Kopieringen är klar"));
  kontrollera("de kopierade räknas", filter("✓ Kopierade").textContent.includes("4"));
  kontrollera("det som är kopierat skiljer inte", !filter("Innehållet skiljer"));
  filter("Markerade").click();
  await klicka("Avmarkera alla", resultat);
  const klar = alla("nav button", resultat).find((k) => k.textContent === "✓ Klar, 3 filer och 1 tom mapp kopierade");
  kontrollera("knappen säger att det är klart", klar?.disabled);
  await klicka("Till mapparna", resultat);
  await vanta("kopiering är på", () => tillat()?.checked);
  return `${hinder}\n${plan}\n${visat.at(-1)}\n${rapport}`;
};
