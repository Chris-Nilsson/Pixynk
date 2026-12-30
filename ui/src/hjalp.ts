// Om och hjälp: vad appen gör, på svenska och engelska. Texten är kontrollerad
// mot koden i version 1.0. "**Fet.** resten" ger en fet början.

import { ram } from "./andring.js";
import { el, knapp } from "./dom.js";
import { sprak, t } from "./sprak.js";

type Rad = [sv: string, en: string];
type Block = { h: Rad } | { p: Rad } | { ul: Rad[] } | { ol: Rad[] };

const TEXT: Block[] = [
  { h: ["Vad Pixynk gör", "What Pixynk does"] },
  {
    p: [
      "Pixynk jämför två mappar med bilder, Källa och Mål, och visar exakt vad som skiljer. Du väljer vad som ska kopieras, och Pixynk kopierar det och kontrollerar varje kopia. Ett schema kan göra samma sak av sig självt, från Källa till Mål eller åt båda håll.",
      "Pixynk compares two photo folders, Source and Target, and shows exactly what differs. You choose what to copy, and Pixynk copies it and checks every copy. A schedule can do the same on its own, from Source to Target or both ways.",
    ],
  },
  {
    p: [
      "Mapparna kan ligga på samma dator, på en annan disk eller på en nätverksenhet, till exempel en NAS.",
      "The folders can be on the same computer, on another drive or on a network drive, such as a NAS.",
    ],
  },
  { h: ["Grundregler", "Ground rules"] },
  {
    ul: [
      [
        "**Jämförelsen ändrar ingenting.** Den läser bara. Inget kopieras, flyttas eller raderas förrän du själv väljer Kopiera, eller slår på ett schema som får kopiera.",
        "**Comparing changes nothing.** It only reads. Nothing is copied, moved or deleted until you choose Copy yourself, or turn on a schedule that may copy.",
      ],
      [
        "**Inget raderas för gott av appen.** Det som ersätts eller tas bort läggs i en papperskorg på samma disk. Bara du kan tömma den.",
        "**The app never deletes anything for good.** What is replaced or removed goes to a recycle bin on the same drive. Only you can empty it.",
      ],
      [
        "**Varje kopia kontrolleras.** Efter kopieringen läses kopian och jämförs med originalet. Det går inte att välja bort.",
        "**Every copy is checked.** After copying, each copy is read and compared with the original. This cannot be turned off.",
      ],
      [
        "**Kopiering är avstängd från början.** Den slås på för varje par av mappar med rutan ”Tillåt kopiering mellan de här mapparna”.",
        "**Copying is off from the start.** It is turned on for each pair of folders with the box “Allow copying between these folders”.",
      ],
      [
        "**Pixynk ansluter aldrig till internet.** Inget skickas någonstans, och appen samlar ingen statistik.",
        "**Pixynk never connects to the internet.** Nothing is sent anywhere, and the app collects no statistics.",
      ],
      [
        "**Pixynk ändrar inga inställningar i Windows.** Utöver mapparna du kopierar till skriver appen bara i sin egen mapp, i papperskorgarna, i Schemaläggaren när du sparar ett schema, och appens namn för notiser i registret.",
        "**Pixynk changes no Windows settings.** Besides the folders you copy to, the app only writes in its own folder, in the recycle bins, in Task Scheduler when you save a schedule, and the app’s name for notifications in the registry.",
      ],
    ],
  },
  { h: ["Mappar och profiler", "Folders and profiles"] },
  {
    p: [
      "På startsidan, Mappar att synka, väljer du Källa och Mål. Mappväljaren visar diskar, Skrivbordet, Bilder och de NAS:ar och datorer du har lagt till under Nätverk. Ett par av mappar kan sparas som en profil, och en profil kan ha flera par.",
      "On the start page, Folders to sync, you choose Source and Target. The folder picker shows drives, Desktop, Pictures and the NAS devices and computers you have added under Network. A pair of folders can be saved as a profile, and a profile can hold several pairs.",
    ],
  },
  {
    p: [
      "I mappträdet kan du välja bort undermappar. De jämförs inte, och det står i resultatet hur många som är bortvalda.",
      "In the folder tree you can leave out subfolders. They are not compared, and the result says how many are left out.",
    ],
  },
  {
    p: [
      "**Filtret** döljer filer som inte är bilder du vill synka: ._*, .DS_Store, Thumbs.db, desktop.ini, *.db, @eaDir, #recycle, System Volume Information och $RECYCLE.BIN. Dolda filer räknas och visas under ”Dolda av filtret”, så att du ser vad som inte är med. Pixynks egna papperskorgar döljs alltid.",
      "**The filter** hides files that are not photos you want to sync: ._*, .DS_Store, Thumbs.db, desktop.ini, *.db, @eaDir, #recycle, System Volume Information and $RECYCLE.BIN. Hidden files are counted and listed under “Hidden by the filter”, so you can see what is left out. Pixynk’s own recycle bins are always hidden.",
    ],
  },
  { h: ["Jämförelsen", "The comparison"] },
  {
    p: [
      "Jämför läser båda mapparna samtidigt och parar bara ihop filer med samma plats och namn. Namn som bara skiljer i stora och små bokstäver räknas som samma fil, precis som i Windows. Pixynk letar aldrig efter samma bild i en annan mapp.",
      "Compare reads both folders at the same time and only pairs files with the same place and name. Names that differ only in upper and lower case count as the same file, just as in Windows. Pixynk never looks for the same photo in another folder.",
    ],
  },
  {
    ul: [
      [
        "**Samma storlek och samma ändringsdatum** (högst 2 sekunders skillnad): filen visas som Ser likadana ut. Innehållet läses inte, precis som i SyncBack och rclone som standard. Vill du läsa allt använder du Verifiera.",
        "**Same size and same modified date** (at most 2 seconds apart): the file is shown as Look the same. The content is not read, just as in SyncBack and rclone by default. To read everything, use Verify.",
      ],
      [
        "**Storlek eller datum skiljer:** båda filerna läses och jämförs. Pixynk säger om bara datumet skiljer, om bara bildinformationen skiljer, eller om själva bilden är olika. RAW-filer läses med ExifTool.",
        "**Size or date differs:** both files are read and compared. Pixynk says whether only the date differs, only the photo information differs, or the image itself is different. RAW files are read with ExifTool.",
      ],
      [
        "**Bara på en sida:** filen visas under Bara i Källa eller Bara i Mål. Mappar som saknas helt, även tomma, visas också.",
        "**Only on one side:** the file is shown under Only in Source or Only in Target. Folders that are missing completely, even empty ones, are shown too.",
      ],
    ],
  },
  { p: ["Jämförelsen går att pausa och fortsätta.", "The comparison can be paused and continued."] },
  { h: ["Resultatet", "The result"] },
  {
    p: [
      "Till vänster finns grupperna Att granska, Bara i Källa, Bara i Mål, Alla som skiljer och Ser likadana ut. I mitten listan, ordnad efter mapp. Klickar du på en fil visas båda versionerna sida vid sida, med skillnaden beskriven i ord. När det är osäkert står det ”troligen”.",
      "On the left are the groups To review, Only in Source, Only in Target, All that differ and Look the same. In the middle is the list, sorted by folder. Click a file to see both versions side by side, with the difference described in words. When it is uncertain, it says “probably”.",
    ],
  },
  {
    p: [
      "Till höger finns sammanfattningen: antal och mängd per grupp, mappar som saknas helt eller har många filer bara på ena sidan, och varningar, till exempel ändringsdatum i framtiden eller filer som inte gick att läsa.",
      "On the right is the summary: count and size per group, folders that are missing completely or have many files on only one side, and warnings, such as modified dates in the future or files that could not be read.",
    ],
  },
  {
    p: [
      "Markera väljer vad som ska kopieras. En fil som ser likadan ut kan aldrig markeras. Spara rapport sparar resultatet som HTML eller CSV.",
      "Mark chooses what to copy. A file that looks the same can never be marked. Save report saves the result as HTML or CSV.",
    ],
  },
  { h: ["Kopiera", "Copy"] },
  {
    p: [
      "Kopiera tar exakt de filer och mappar du har markerat. Kopieringen görs av rclone, som följer med appen.",
      "Copy takes exactly the files and folders you have marked. The copying is done by rclone, which comes with the app.",
    ],
  },
  {
    ol: [
      [
        "**Tillåtelse.** Första gången för ett par av mappar frågar appen om kopiering ska tillåtas. En nätverksmapp måste tillåtas för sig, och rutan visar hela sökvägen.",
        "**Permission.** The first time for a pair of folders, the app asks whether copying should be allowed. A network folder must be allowed on its own, and the box shows the full path.",
      ],
      [
        "**Kontroll och provkörning.** Innan något kopieras kontrolleras varje fil igen, och rclone provkör. En fil som har ändrats sedan jämförelsen kopieras inte. Du ser vad som ska göras och bestämmer om det ska börja.",
        "**Check and dry run.** Before anything is copied, every file is checked again, and rclone does a dry run. A file that has changed since the comparison is not copied. You see what will be done and decide whether to start.",
      ],
      [
        "**Kopiering.** Fältet överst visar mängd, antal filer, hastighet, tid kvar och filen som kopieras just nu. Under det växer listan med kopierade filer. En fil som ersätts läggs först i papperskorgen på samma sida.",
        "**Copying.** The panel at the top shows size, number of files, speed, time left and the file being copied now. Below it, the list of copied files grows. A file that is replaced is first put in the recycle bin on the same side.",
      ],
      [
        "**Verifiering.** Varje kopia läses och jämförs med originalet. Fältet överst visar hur långt det har kommit och vilken fil som verifieras just nu. Stämmer en kopia inte läggs den i papperskorgen, och filen kopieras och verifieras en gång till.",
        "**Verification.** Each copy is read and compared with the original. The panel at the top shows how far it has come and which file is being verified now. If a copy does not match, it is put in the recycle bin, and the file is copied and verified once more.",
      ],
      [
        "**Rapporten.** Den visar vad som kopierades, ersattes och lades i papperskorgen, och vad som misslyckades. Äldre rapporter finns under Tidigare rapporter.",
        "**The report.** It shows what was copied, replaced and put in the recycle bin, and what failed. Older reports are under Earlier reports.",
      ],
    ],
  },
  {
    p: [
      "**Ångra** finns i rapporten, för en fil, en mapp eller allt. Kopian flyttas då till papperskorgen. En kopia som inte hann verifieras flyttas bara om den har samma innehåll som originalet. Tomma mappar som kopieringen skapade tas bort. En ersatt fil kan bytas tillbaka, och Jämför versionerna visar den gamla och den nya sida vid sida.",
      "**Undo** is in the report, for one file, a folder or everything. The copy is then moved to the recycle bin. A copy that was not verified yet is only moved if it has the same content as the original. Empty folders created by the copying are removed. A replaced file can be swapped back, and Compare the versions shows the old and the new side by side.",
    ],
  },
  {
    p: [
      "Fönstret kan stängas först när kopieringen är klar, pausad eller stoppad. Pausa och Stoppa beskrivs längre ned.",
      "The window can only be closed when the copying is finished, paused or stopped. Pause and Stop are described further down.",
    ],
  },
  { h: ["Papperskorgen", "The recycle bin"] },
  {
    p: [
      "Varje sida har en egen papperskorg på samma disk som filerna. Därför går en flytt dit alltid snabbt, och den skriver aldrig över något. Mappen heter ”Pixynk papperskorg” när Windows visas på svenska och annars ”Pixynk trashbin”. Finns redan en papperskorg, även en från Bildsynk, används den. Papperskorgen måste tillåtas för varje par av mappar med rutan ”Tillåt papperskorgen”.",
      "Each side has its own recycle bin on the same drive as the files. That is why a move there is always quick, and it never overwrites anything. The folder is called “Pixynk trashbin”, or “Pixynk papperskorg” when Windows is in Swedish. If there is already a recycle bin, even one from Bildsynk, it is used. The recycle bin must be allowed for each pair of folders with the box “Allow the recycle bin”.",
    ],
  },
  {
    p: [
      "I papperskorgen ser du varje fil med orsak, när den hamnade där och när den skapades. Orsaken är Vald av dig, Ersatt vid kopiering, Raderad på andra sidan, Ångrad kopiering, Bytt mot en äldre, Halvfärdig kopia eller Kopia som inte stämde. Du kan söka, välja sida och orsak, ordna listan, återställa och byta tillbaka en ersatt fil.",
      "In the recycle bin you see each file with its reason, when it got there and when it was created. The reason is Chosen by you, Replaced when copying, Deleted on the other side, Undone copying, Swapped for an older one, Unfinished copy or Copy that did not match. You can search, choose side and reason, sort the list, restore, and swap a replaced file back.",
    ],
  },
  {
    p: [
      "Papperskorgen töms bara när du själv väljer det och bekräftar. Det är det enda sättet filer raderas för gott. Undantaget är en halvfärdig kopia som rclone lämnade efter sig i samma kopiering. Den raderas direkt, eftersom filen kopieras om från början.",
      "The recycle bin is only emptied when you choose to and confirm. That is the only way files are deleted for good. The exception is an unfinished copy that rclone left behind in the same copying. It is deleted right away, since the file is copied again from the start.",
    ],
  },
  { h: ["Scheman", "Schedules"] },
  {
    p: [
      "Ett schema kör en sparad profil av sig självt. Du kan ha hur många som helst. Scheman körs ett i taget.",
      "A schedule runs a saved profile on its own. You can have as many as you like. Schedules run one at a time.",
    ],
  },
  {
    ul: [
      [
        "**Källa → Mål** kopierar det som saknas i Mål. Det som bara finns i Mål rörs inte. Filer som skiljer lämnas och visas. En fil som är raderad i Mål kopieras dit igen.",
        "**Source → Target** copies what is missing in Target. What is only in Target is left alone. Files that differ are left and shown. A file deleted in Target is copied there again.",
      ],
      [
        "**Källa ⇄ Mål** för över nytt, ändringar och raderingar åt båda håll, som SyncBacks intelligenta synk. Se nedan.",
        "**Source ⇄ Target** carries new files, changes and deletions both ways, like SyncBack’s intelligent sync. See below.",
      ],
      [
        "**Jämför bara** räknar och visar skillnaderna. Inget ändras.",
        "**Compare only** counts and shows the differences. Nothing is changed.",
      ],
    ],
  },
  {
    p: [
      "**Åt båda håll** minns Pixynk vilka filer som har funnits på båda sidor.",
      "**Both ways**, Pixynk remembers which files have been on both sides.",
    ],
  },
  {
    ul: [
      ["En ny fil kopieras till den andra sidan.", "A new file is copied to the other side."],
      [
        "En fil som är ändrad på ena sidan ersätter den andra. Den gamla läggs i papperskorgen. Har den ändrade filen ett äldre ändringsdatum än den andra väntar den på dig.",
        "A file changed on one side replaces the other. The old one goes to the recycle bin. If the changed file has an older modified date than the other, it waits for you.",
      ],
      [
        "En fil som är raderad på ena sidan läggs i papperskorgen på den andra.",
        "A file deleted on one side is put in the recycle bin on the other.",
      ],
      [
        "Ändrad på båda sidor, eller raderad på ena och ändrad på den andra, väntar på dig under Filer som väntar. Har båda fått samma innehåll räknas de som lika.",
        "Changed on both sides, or deleted on one and changed on the other, waits for you under Files waiting. If both got the same content, they count as equal.",
      ],
      [
        "Är papperskorgen inte tillåten för mapparna kopieras bara nya filer, och ändringar och raderingar väntar.",
        "If the recycle bin is not allowed for the folders, only new files are copied, and changes and deletions wait.",
      ],
      [
        "Raderingar görs bara när allt annat har gått att föra över.",
        "Deletions are only carried over when everything else has been transferred.",
      ],
      [
        "Första körningen kopierar bara det som saknas och visar det som skiljer, eftersom appen ännu inte vet vad som är raderat.",
        "The first run only copies what is missing and shows what differs, since the app does not yet know what has been deleted.",
      ],
    ],
  },
  {
    p: [
      "Rapporten visar ändrade filer överst: de som ersatte en äldre version och de som väntar på dig.",
      "The report shows changed files first: those that replaced an older version and those waiting for you.",
    ],
  },
  {
    p: [
      "**När det körs.** Du väljer dagar och tid på minuten. Med ”Även när Pixynk är stängt” startar Windows Schemaläggare appen i bakgrunden när du är inloggad, och fönstret öppnas bara om du behöver titta på något. Var datorn avstängd eller i vila vid tiden körs schemat en gång när den startar igen. Datorn väcks aldrig. Med ”Bara när Pixynk är öppet” hoppas tiden över om appen är stängd.",
      "**When it runs.** You choose days and a time to the minute. With “Even when Pixynk is closed”, Windows Task Scheduler starts the app in the background while you are signed in, and the window only opens if you need to look at something. If the computer was off or asleep at that time, the schedule runs once when it starts again. The computer is never woken. With “Only when Pixynk is open”, the time is skipped if the app is closed.",
    ],
  },
  {
    p: [
      "**Spärrar.** Schemat kopierar ingenting och säger varför om något ser ut att vara fel med mapparna: en mapp saknas eller går inte att nå, Källa är tom, Mål är tomt fast det hade filer förra gången, eller, åt båda håll, mer än 200 filer och mer än en femtedel av de kända filerna har försvunnit från en sida. ”Kopiera ändå” kör en gång utan spärren, efter en fråga.",
      "**Safety stops.** The schedule copies nothing and says why if something looks wrong with the folders: a folder is missing or cannot be reached, Source is empty, Target is empty although it had files last time, or, both ways, more than 200 files and more than a fifth of the known files have disappeared from one side. “Copy anyway” runs once without the stop, after a question.",
    ],
  },
  {
    p: [
      "**När något annat pågår.** Ska ett schema kopiera medan du själv kopierar, ångrar eller ändrar i papperskorgen, väntar det och försöker igen var 20:e sekund. Tiden räknas inte som körd.",
      "**When something else is running.** If a schedule should copy while you are copying, undoing or changing the recycle bin yourself, it waits and tries again every 20 seconds. The time does not count as run.",
    ],
  },
  {
    p: [
      "**Notiser.** En notis i Windows visar när schemat startar, hur det går och hur det slutade. Den kan stängas av för varje schema. ”Kör nu” startar schemat direkt. ”Stäng av schemat” gör att det inte körs igen förrän du slår på det.",
      "**Notifications.** A Windows notification shows when the schedule starts, how it is going and how it ended. It can be turned off for each schedule. “Run now” starts the schedule right away. “Turn off the schedule” stops it from running until you turn it on.",
    ],
  },
  { h: ["Paus, stopp och avbrott", "Pause, stop and interruptions"] },
  {
    p: [
      "**Pausa** finns i alla steg: jämförelsen, kopieringen, verifieringen, Verifiera och scheman. Det som är klart finns kvar, och diskarna släpps så att du kan använda dem till annat eller starta om datorn. Pausen finns kvar efter en omstart, och en pausad körning fortsätter aldrig av sig själv. Medan ett schema är pausat hoppas dess tider över.",
      "**Pause** is in every step: the comparison, copying, verification, Verify and schedules. What is done is kept, and the drives are released so you can use them for something else or restart the computer. The pause survives a restart, and a paused run never continues on its own. While a schedule is paused, its times are skipped.",
    ],
  },
  {
    p: [
      "**Fortsätt** finns på startsidan och, för ett schema, på schemats sida. Först verifieras filerna som kopierades före pausen. Sedan kontrolleras filerna som är kvar, eftersom något kan ha ändrats under pausen, och resten kopieras och verifieras. En fil som ändrades eller togs bort under pausen kopieras inte, och det står i rapporten.",
      "**Continue** is on the start page and, for a schedule, on the schedule’s page. First the files copied before the pause are verified. Then the files that are left are checked, since something may have changed during the pause, and the rest is copied and verified. A file that was changed or removed during the pause is not copied, and the report says so.",
    ],
  },
  {
    p: [
      "**Stoppa** avbryter direkt, även under verifieringen. Det som är kopierat finns kvar och står i rapporten. Kopior som inte hann verifieras märks och jämförs på innehållet nästa gång.",
      "**Stop** ends at once, even during verification. What is copied is kept and is in the report. Copies that were not verified are marked and compared on content next time.",
    ],
  },
  {
    p: [
      "**Om datorn stängs av mitt i**, till exempel vid strömavbrott, finns ingen paus sparad. Det som hann kopieras finns kvar. En halvfärdig kopia läggs i papperskorgen nästa gång samma fil kopieras. Kör Verifiera på mapparna efter ett sådant avbrott.",
      "**If the computer goes off in the middle**, for example in a power cut, no pause is saved. What was copied is kept. An unfinished copy goes to the recycle bin the next time the same file is copied. Run Verify on the folders after such an interruption.",
    ],
  },
  { h: ["Verifiera", "Verify"] },
  {
    p: [
      "Verifiera läser varje fil helt på båda sidor och jämför innehållet, även filer som ser likadana ut. En kontrollsumma för varje fil sparas i appens egen mapp. Nästa gång jämförs filerna också med förra gångens summor. En fil vars innehåll har ändrats utan att storlek eller ändringsdatum har det visas som ”Kan vara skadad”. Verifiera rättar aldrig något själv.",
      "Verify reads every file completely on both sides and compares the content, even files that look the same. A checksum for each file is saved in the app’s own folder. Next time, the files are also compared with last time’s checksums. A file whose content has changed although its size and modified date have not is shown as “May be damaged”. Verify never fixes anything itself.",
    ],
  },
  { h: ["Om Pixynk", "About Pixynk"] },
  {
    p: [
      "Pixynk är fri programvara under MIT-licensen, © 2026 Christian Nilsson. Tidigare hette appen Bildsynk. Med appen följer rclone, som kopierar filerna, och ExifTool av Phil Harvey, som läser RAW-filer. Licenstexterna för dem och för alla bibliotek som ingår ligger i mappen Licenses bredvid appen.",
      "Pixynk is free software under the MIT license, © 2026 Christian Nilsson. The app used to be called Bildsynk. It comes with rclone, which copies the files, and ExifTool by Phil Harvey, which reads RAW files. The license texts for them and for all included libraries are in the Licenses folder next to the app.",
    ],
  },
  {
    p: [
      "Appen finns på svenska och engelska. Språket byts direkt, utan en ny jämförelse.",
      "The app is in Swedish and English. The language changes at once, without a new comparison.",
    ],
  },
];

/** "**Fet.** resten" blir en fet början och vanlig text. */
function stycke(tagg: "p" | "li", text: string): HTMLElement {
  const delar = text.split("**");
  return el(tagg, {}, ...delar.map((del, nr) => (nr % 2 === 1 ? el("strong", {}, del) : del)));
}

export function visaHjalp(plats: HTMLElement, tillbaka: () => void, version: string): void {
  const yta = ram(
    plats,
    "hjalp",
    t("Om och hjälp", "About and help"),
    knapp(t("Till mapparna", "Back to folders"), tillbaka, "bakat"),
  );
  const nr = sprak() === "sv" ? 0 : 1;
  const artikel = el(
    "article",
    { className: "hjalp" },
    el("p", { className: "tyst" }, `Pixynk ${version}. Compare, sync and verify photo folders.`),
  );
  for (const block of TEXT) {
    if ("h" in block) artikel.append(el("h2", {}, block.h[nr]));
    else if ("p" in block) artikel.append(stycke("p", block.p[nr]));
    else if ("ul" in block) artikel.append(el("ul", {}, ...block.ul.map((rad) => stycke("li", rad[nr]))));
    else artikel.append(el("ol", {}, ...block.ol.map((rad) => stycke("li", rad[nr]))));
  }
  yta.append(artikel);
}
