# Lagkontroll: vilka lagar och krav Bokis uppfyller

Kontrollerad 2026-11-15 mot lagtexterna på riksdagen.se, BFN:s vägledning Bokföring och
Skatteverkets sidor. Bokslutet och inkomstdeklarationen kontrollerades 2026-11-16 mot
inkomstskattelagen, årsredovisningslagen, BFN:s vägledning K2 och Skatteverkets SRU-format. Identitetsnumren, arkivplanen, motpartens adress och momsdeklarationens
fält 07 och 37–38 kontrollerades 2026-11-22. Årsredovisningen kontrollerades 2026-11-29 mot årsredovisningslagen, K2 och BAS 2026 mot lagen om identitetsbeteckning för juridiska personer,
folkbokföringslagen, lagen om samordningsnummer, bokföringslagen 7 kap., BFNAR 2013:2 (punkt 5.6,
8.2, 8.3 och 9.2), mervärdesskattelagen och Skatteverkets "Fylla i momsdeklarationen". Lagar och belopp ändras: kontrollera igen minst en gång om året och när
Skatteverket eller BFN ändrar något.

Bokis är ett verktyg. Ansvaret för bokföringen ligger kvar hos företaget, som också lämnar
deklarationer och årsredovisning.

## Kartläggning

| Krav | Lagrum | Så gör Bokis | Läge |
|------|--------|--------------|------|
| En verifikation för varje affärshändelse | BFL 5 kap. 6 § | Varje bokföring är en verifikation med länk till sitt underlag. Ett förslag utan underlag eller bankrad får en varning. | Uppfyllt |
| Verifikationens innehåll: när, vad, belopp, motpart | BFL 5 kap. 7–8 §§, BFNAR 2013:2 p. 5.5–5.7 | Affärshändelsens datum, beskrivning, rader och motpart sparas. Bokis sätter sammanställningsdatum och verifikationsnummer. Saknas motpart får förslaget en varning, eftersom motpart bara får utelämnas vid anonym kontantförsäljning. Motparten identifieras med namn och organisationsnummer, momsregistreringsnummer eller adress (kommentaren till p. 5.6); adressen finns sedan schemaversion 5 och täcks av verifikationens signatur. Har agentens motpart bara ett namn får förslaget en varning. | Uppfyllt |
| Företagets och motpartens identitet | Lag (1974:174) om identitetsbeteckning för juridiska personer m.fl. 4 §, folkbokföringslagen (1991:481) 18 §, lag (2022:1697) om samordningsnummer 2 kap. 8 § | `bok init`, motpartsregistret, `bok propose` och agentens förslag prövar numret: tio siffror där den sista är kontrollsiffra, personnummer för enskild firma (plustecken från det år personen fyller 100) och samordningsnummer (dagen plus 60). Lagtexterna anger inte hur kontrollsiffran räknas; Bokis använder Luhn (modulus 10, vikterna 2-1), som stämmer med Skatteverkets exempel 556000-0100. Ett utländskt nummer anges med landskod och prövas inte. | Uppfyllt för svenska nummer |
| Obruten verifikationsserie | BFNAR 2013:2 p. 5.9 | Numret tas först när förslaget bokförs, i samma transaktion. `bok verify` letar luckor. | Uppfyllt |
| Det bokförda går inte att radera eller ändra | BFL 5 kap. 5 §, BFNAR 2013:2 p. 2.1 och 5.4 | Databasen vägrar ändringar och raderingar (spärrar i schemat), och historiken är en hashkedja. | Uppfyllt |
| Första räkenskapsåret börjar när bokföringsskyldigheten inträder | BFL 2 kap. 1 § och 3 kap. 3 §, ABL 2 kap. 25 § | För ett aktiebolag dagen för registreringen hos Bolagsverket. En felaktig första dag rättas med `bok ar ratta-start`, en signerad händelse med orsak; `bok verify` prövar den. Det bokförda rörs inte. |
| Rättelse med rättelsepost i rätt period | BFL 5 kap. 5 §, BFNAR 2013:2 p. 2.17–2.18 | Rättelsen blir en ny verifikation i serie R, kopplad åt båda hållen. Är originalets period stängd bokförs rättelsen i den senaste öppna perioden i originalets räkenskapsår, annars i perioden som omfattar i dag, så att ett fel rättas i samma år. En verifikation rättas en gång (spärr i schemat sedan version 6); en felaktig rättelse rättas i sin tur. | Uppfyllt |
| Grundbok och huvudbok | BFL 5 kap. 1 § | `bok grundbok` i registreringsordning, `bok huvudbok` per konto. | Uppfyllt |
| Behandlingshistorik | BFL 5 kap. 11 § | Varje händelse loggas med vem, när och vad, i en kedja som `bok verify` kontrollerar. | Uppfyllt |
| Tidsstämpel på behandlingshistoriken | BFL 5 kap. 11 §, RFC 3161 | `bok tidsstampel skapa` stämplar kedjans senaste hash hos varje tidsstämpeltjänst i listan som företaget väljer (tom från början); varje svar sparas som händelse, och `bok verifiera` prövar hashen och signaturen mot respektive tjänsts rotcertifikat. Exempel på en daglig systemd-timer i `docs/systemd/`. | Utöver lagen |
| Åtkomst för revisor och myndighet | BFL 7 kap. 2 § (lätt åtkomliga) | `bok insyn` visar allt utan att kunna ändra något. Som tjänst får varje person en namngiven länk med slutdatum som kan återkallas, och varje inloggning loggas med vem och när. | Utöver lagen |
| Systemdokumentation | BFL 5 kap. 11 §, BFNAR 2013:2 p. 9.2 | `bok systemdokumentation` skrivs ur databasen: spärrar, operationer, nycklar, perioder, momskoder, arkivplan och kontroll. | Uppfyllt; kontoplanen och samlingsplanen (9.2 a–c) är din |
| Arkivplan: vad som arkiverats och var | BFNAR 2013:2 p. 8.3 och 9.2 d | Företagets arkivplan är data (`bok arkivplan satt <fil>`), versionerad i behandlingshistoriken och med i systemdokumentationen och insynen. Bokis visar bevarandetiden per räkenskapsår och den senaste kopian till varje plats. | Uppfyllt när planen är inlagd |
| Säkerhetskopia, åtskild från originalet | BFNAR 2013:2 p. 8.2 | `bok kopia skapa` och `bok kopia kontrollera`. Arkivplanen markerar vilka kopior som är åtskilda, och systemdokumentationen säger till om ingen är det. `bok kopia ova` övar återläsningen av den senaste kopian (veckovis med `docs/systemd/bok-ova.timer`), sparar resultatet i behandlingshistoriken och visar i insynen och systemdokumentationen när den senast gick igenom. | Bokis stödjer, du väljer platsen |
| Förvaring i sju år, i Sverige | BFL 7 kap. 2–4 §§ | Databas och underlag ligger på din egen dator. Kopior (`bok kopia`) och arkivpaket per år (`bok arkivpaket`). Systemdokumentationen räknar ut sista bevarandedag per räkenskapsår (31 december det sjunde året efter det kalenderår året avslutades). En del av arkivplanen i ett annat EU-land utan angiven anmälan till Skatteverket pekas ut (7 kap. 3 a §). | Bokis stödjer, du väljer platsen |
| Momsdeklarationens fält | Skatteverkets fält 05–62 (SKV 4700 utg. 22) | `bok moms` räknar fälten ur kontoplanens momskoder. Rubrikerna följer blanketten. Fälten står i hela kronor med öret struket och fält 49 räknas ur dem, som Skatteverket gör; öresavrundningen mot det bokförda visas. | Uppfyllt för konton med momskod |
| Vinstmarginalbeskattning (fält 07) | ML 20 kap. 11, 14, 16 och 20 §§, 19 kap. 5 §; Skatteverket, fält 07 | Försäljnings- och inköpskonto med momskod 07 ger marginalen minskad med momsen; momsen redovisas i fält 10–12. En negativ marginal redovisas som 0 kr och rapporten säger till. Regeln `vinstmarginal-trepartshandel` för agenten. | Uppfyllt för konton med momskod 07; vilka varor som omfattas bedömer du |
| Trepartshandel (fält 37–38) | ML 6 kap. 15–17 §§; Skatteverket, fält 37 och 38 | Mellanmannens inköp (momskod 37) och försäljning (38) utan utgående moms. Rapporten påminner om att fält 38 också ska med i den periodiska sammanställningen. | Uppfyllt för konton med momskod; den periodiska sammanställningen lämnar du |
| Betalningar via Stripe | BFNAR 2013:2 kommentaren till p. 3.3, BAS 2026 (1686, 6570) | Stripes saldohistorik (`balance_history.csv`) läses som kontoutdrag för fordran på Stripe (1686): nettot per transaktion, brutto och avgift i texten, stabila id ur Stripes transaktions-id, bara SEK. Regeln `stripe`: brutto mot intäkt och moms enligt Stripes kvitto, avgift på 6570, utbetalning 1930/1686. | Uppfyllt; momsen på Stripes avgift bedömer du |
| Momsavdrag bara mot faktura eller kvitto som visar momsen | ML 13 kap. 31–32 §§, 17 kap. 24, 26 och 28 §§ | Agentens instruktion och regeln `momsavdrag`. Agenten räknar aldrig fram moms som inte står på underlaget. | Uppfyllt när regeln är inlagd |
| Privata kostnader ger inget avdrag | IL 9 kap. 2 §, ML 13 kap. 6 § | Regeln `privata-kostnader`: agenten frågar i stället för att föreslå en kostnad. | Uppfyllt när regeln är inlagd |
| Representation: moms och inkomstskatt | ML 13 kap. 24–25 §§, IL 16 kap. 2 § | Regeln `representation`: moms på högst 300 kr per person, måltider ej avdragsgilla, enklare förtäring högst 60 kr. | Uppfyllt när regeln är inlagd |
| Gåvor till affärsförbindelser | IL 9 kap. 2 § och 16 kap. 2 §, ML 13 kap. 24 § | Regeln `gavor`: högst 300 kr exklusive moms per person. | Uppfyllt när regeln är inlagd |
| Omvänd betalningsskyldighet och import | ML, Skatteverkets fält 20–24, 30–32, 48, 50 och 60–62 | Regeln `omvand-betalningsskyldighet` och momskoderna. | Uppfyllt när regeln är inlagd |
| Bara en människa bokför | Krävs inte av lag | Agenten kan bara föreslå. Varje bokföring signeras av en människa, med den säkerhetsnivå du valt. | Utöver lagen |
| Anläggningstillgångar skrivs av systematiskt över nyttjandeperioden | ÅRL 4 kap. 4 §, K2 punkt 10.23–10.27 | Inventarieregistret (`bok inventarie`) med avskrivning enligt plan, lika mycket varje månad från månaden inventariet tas i bruk. K2:s fem år godtas som nyttjandeperiod. Årets avskrivningar blir ett förslag (`bok bokslut avskrivningar`), och registret stäms av mot huvudboken. | Uppfyllt |
| Avyttring och utrangering | K2 punkt 7.13–7.14 | `bok inventarie avyttra`: avskrivning fram till avgången, och vinst eller förlust som övrig rörelseintäkt eller rörelsekostnad (3973, 7973). Momsen anges från fakturan. | Uppfyllt |
| Inventarier av mindre värde och korttidsinventarier | IL 18 kap. 4 §, IL 2 kap. 27 §, K2 punkt 10.5–10.6 | Anskaffningsvärde utan moms under ett halvt prisbasbelopp (29 600 kr 2026, förordning 2025:872) eller livslängd högst tre år: `bok inventarie lagg-till` säger att inventariet får dras av direkt. Prisbasbeloppet för året då beskattningsåret går ut. Regeln `inventarier` för agenten. | Uppfyllt; samband mellan inventarier bedömer du |
| Periodisering och beloppsgränsen | ÅRL 2 kap. 4 § första stycket 4, K2 punkt 2.4, 2.4B och 7.9 (BFNAR 2025:2) | `bok bokslut periodisera` räknar andelen per dag och föreslår periodiseringen och återföringen. Under 7 000 kr per faktura eller avtal (5 000 kr för år som började före 2026) föreslås den bara med `--anda`. | Uppfyllt; väsentlighet och återkommande utgifter (7.9) bedömer du |
| Överavskrivningar (räkenskapsenlig avskrivning) | IL 18 kap. 13–17 §§ | `bok bokslut overavskrivningar` föreslår högst det som 30- eller 20-regeln tillåter (8853 mot 2153), ur inventarieregistret. Ett år kortare än tolv månader jämkas i hela månader, också i 20-regeln, vilket aldrig ger mer än lagen medger. Ersättning för sålda inventarier minskar underlaget (15 §). | Uppfyllt för maskiner och inventarier; immateriella tillgångar räknas inte, och värdet för inventarier skaffade före Bokis räknas med tolvmånadersår |
| Periodiseringsfond | IL 30 kap. 5 § och 7 § | `bok bokslut periodiseringsfond` föreslår avsättningen (8811 mot kontot "Periodiseringsfond <år>"), högst 25 % av överskottet utan avdraget för avsättningen, avrundat nedåt till hela kronor; ett större belopp vägras. Underlag och tak stämmer med Accounted (`periodiseringsfond-service.ts`, 2026-12-07). | Delvis: schablonintäkten (IL 30 kap. 6 a §, INK2S 4.6a) och återföringen senast sjätte året görs för hand; förslaget påminner om schablonintäkten när fonder finns vid årets ingång |
| Bolagsskatt | IL 65 kap. 10 §, IL 1 kap. 7 § | 20,6 % av överskottet avrundat nedåt till helt tiotal kronor. `bok bokslut skatt` föreslår skatten (8910 mot 2512), eller skillnaden mot den bokförda. | Uppfyllt |
| Kostnader som inte får dras av och skattefria intäkter | IL 9 kap. 2, 4, 8 och 9 §§, 16 kap. 2 §, 8 kap. 7 § | Läggs tillbaka i INK2S 4.3a och 4.3c, och skattefri ränta dras av i 4.5c, enligt kontokopplingen [`ink2s-bas.txt`](ink2s-bas.txt). Regeln `bolagsskatt` för agenten. | Uppfyllt för konton i kopplingen |
| Inkomstdeklaration 2 som fil | Skatteverket, Teknisk information om filöverföring och fältförteckningarna för 2026P4 | `bok deklaration ink2` skriver `INFO.SRU` och `BLANKETTER.SRU` (ISO 8859-1, `INK2-2026P4`, `INK2R-2026P4`, `INK2S-2026P4`) och kontrollerar balans, resultat, fältkoder, datatyper och fält som utesluter varandra. Kontokopplingen följer BAS kopplingstabell ([`ink2r-bas.txt`](ink2r-bas.txt)). | Uppfyllt för 2026P4; uppgifter som inte syns i bokföringen anges för hand |
| Årsredovisningens delar | ÅRL 2 kap. 1 § | `bok arsredovisning skriv` ger förvaltningsberättelse, resultaträkning, balansräkning och noter (kassaflödesanalys krävs bara av större företag). | Uppfyllt för mindre aktiebolag enligt K2 |
| Uppställning av resultat- och balansräkning | ÅRL 3 kap. 3 § och 4 § femte stycket, bilaga 1 och 2; K2 punkt 3.5, 4.3–4.4, 4.6–4.8, 4.10–4.12 | Resultaträkningen kostnadsslagsindelad med K2:s rubriker och summeringsrader (4.4), kostnader med minustecken (4.3). Balansräkningen i förkortad form (4.8), eget kapital med aktiebolagets poster (4.12). Poster utan belopp utelämnas (3.5). Siffrorna ur INK2R-kopplingen och, för eget kapital, ur BAS-kontona 208x och 209x. Föregående år när det finns i bokföringen. | Uppfyllt; den fullständiga balansräkningen (4.7) går inte att ta fram ur INK2R |
| Belopp i hela kronor | ÅRL 2 kap. 6 §, K2 punkt 3.8–3.9 | Hela kronor, avrundade via den löpande summan så att summorna och balansräkningen går jämnt ut; redovisningsvalutan anges i noten om principer. | Uppfyllt |
| Förvaltningsberättelsen | ÅRL 6 kap. 1–2 §§, K2 punkt 4.9, 5.2, 5.5 och 5.8 | Verksamheten och sätet, väsentliga händelser (styrelsens text), flerårsöversikt med nettoomsättning, resultat efter finansiella poster och soliditet för upp till fyra år, förändringar i eget kapital och resultatdisposition av hela det fria egna kapitalet i hela kronor. Soliditeten räknar obeskattade reserver med 79,4 % (minus bolagsskatt 20,6 %); K2 anger inte procentsatsen. | Uppfyllt; texterna är styrelsens |
| Noter | ÅRL 5 kap. 4, 8, 14, 15, 20 och 22 §§; K2 punkt 18.2–18.4, 18.9–18.10 | Redovisningsprinciper med avskrivningsgrund per tillgångskonto ur inventarieregistret, medelantal anställda, anläggningstillgångarnas anskaffningsvärden och avskrivningar, och ställda säkerheter, eventualförpliktelser och händelser efter räkenskapsårets slut när styrelsen anger dem. | Uppfyllt för noter som följer av bokföringen och texterna |
| Underskrifter och datering | ÅRL 2 kap. 7 §, K2 punkt 3.11 (upphävd) och kommentaren | Samtliga företrädare ur texterna med ort och datum, gemensamt eller per företrädare (tomt datum lämnar en rad att fylla i). I iXBRL-filen taggas varje företrädares dag (`UndertecknandeDatum`) och årsredovisningens dag är den sista; utan dag för alla skrivs ingen iXBRL-fil (Bolagsverkets kontroll 1214, enligt Accounted). | Uppfyllt; underskriften görs utanför Bokis |
| Fastställelseintyg | ÅRL 8 kap. 3 § | Intyget med fastställelsedagen och stämmans beslut om vinsten eller förlusten när texterna anger stämman. | Uppfyllt; inlämningen till Bolagsverket ingår inte |
| Digital inlämning: årsredovisningen som iXBRL | ÅRL 8 kap. 3 och 3 a §§; taxonomierna på taxonomier.se: K2 aktiebolag 2024-09-12 (rev. 2026-08-31), fastställelseintyg 2020-12-01 | `bok arsredovisning ixbrl` skriver XHTML med inline-XBRL (ingångspunkten `risab`: resultaträkning och förkortad balansräkning) och fastställelseintyget som eget dokument (`rplc`), med organisationsnumret under schemat `http://www.bolagsverket.se`, kronor med `decimals="INF"`, `sign="-"` för negativa faktavärden enligt taxonomier.se:s tillämpningsexempel. Värdelistorna (språk, redovisningsvaluta, beloppsformat, land, vem som avger) som QName i `ix:hidden`; fastställelseintygets fasta texter ordagrant ur se-comp-base 2020-12-01, också `IntygandeOriginalInnehall`; förändringar i eget kapital per slag; anläggningsnoten per post enligt taxonomins BAS-referenser; kassa och bank skild från redovisningsmedel. Kontrolleras utan nät mot taxonomins elementlista och mot de tillåtna värdena ur taxonomipaketet 2026-08-31 (`scripts/taxonomi-varden.py`). | Delvis: Bolagsverkets egna tekniska anvisningar gick inte att läsa (webbplatsen stoppar automatiska hämtningar). Båda filerna, ur en provbokföring, gick igenom Arelle 2.48 mot hela taxonomipaketet 2026-08-31 utan fel eller varningar 2026-12-07, med XHTML-schemat, summeringarna (Calc 1.1) och taxonomins formler; Bolagsverkets egna kontroller vid inlämningen är inte prövade; förändringar i eget kapital som inte går att föra till ett slag och anläggningsnoter utan not i K2 taggas inte (varning); inlämningen gör företaget |
| Personuppgifter i underlag | Dataskyddsförordningen (GDPR) | Allt lagras hos dig. En AI-agent i molnet ser de underlag den hämtar. | Ditt ansvar |

Förkortningar: BFL = bokföringslagen (1999:1078), BFNAR 2013:2 = BFN:s allmänna råd med
vägledning Bokföring, ML = mervärdesskattelagen (2023:200), IL = inkomstskattelagen (1999:1229),
ÅRL = årsredovisningslagen (1995:1554), K2 = BFNAR 2016:10 Årsredovisning i mindre företag, i
lydelsen efter BFNAR 2025:2.

## Grundregler för agenten

Agenten följer reglerna den hämtar med `hamta_regler` och anger dem i sina förslag. Grundreglerna
ligger i [`docs/regler/`](regler/), en fil per regel med lagrum och källor. De gäller först när du
har granskat dem och lagt in dem med din nyckel:

```bash
for f in docs/regler/*.json; do bok regel lagg-till "$(basename "$f" .json)" --file "$f"; done
```

| Regel | Innehåll |
|-------|----------|
| `verifikation` | Vad en verifikation ska visa, och när motpart får utelämnas |
| `momsavdrag` | Avdrag bara med faktura eller kvitto som visar momsen; förenklad faktura upp till 4 000 kr |
| `privata-kostnader` | Inget avdrag och ingen moms; agenten frågar vem som betalade |
| `agarens-utlagg` | Bolagets inköp som ägaren betalade privat: skuld till ägaren, bankens belopp i kronor, sent lämnade utlägg |
| `bolagsbildning` | Första räkenskapsåret börjar vid registreringen, aktiekapitalet, och registreringsavgiften som aldrig är avdragsgill |
| `representation` | Momsgränsen 300 kr per person, måltider ej avdragsgilla, enklare förtäring 60 kr, livsmedel 6 % från 1 april 2026 |
| `gavor` | Högst 300 kr exklusive moms per person, inte vid helger eller högtidsdagar |
| `omvand-betalningsskyldighet` | Konton och fält för inköp från EU, från länder utanför EU, byggtjänster och import, och när säljaren ändå tagit ut moms |
| `inventarier` | Halvt prisbasbelopp och treårsregeln för direktavdrag, annars tillgång och inventarieregistret |
| `periodisering` | Interimskonton, K2:s gräns 7 000 kr per faktura och återkommande utgifter |
| `bolagsskatt` | 20,6 %, avrundning till tiotal kronor, och kostnader som läggs tillbaka |

## Ändrat vid kontrollen 2026-11-15

- Momsdeklarationens rubriker följde blanketten från före den nya mervärdesskattelagen, till
  exempel "skattskyldig" och "näringsidkare". De följer nu SKV 4700 utgåva 22.
- Momskoderna ([`momskoder-bas.txt`](momskoder-bas.txt)) är granskade mot BAS 2026 och
  Skatteverkets beskrivning av fälten. Egna uttag (fält 06) och frivilligt momspliktiga
  hyresintäkter (fält 08) är tillagda.
- Saknad motpart ger varning på alla förslag, inte bara på dem med underlag.
- Agentens instruktion säger vad en verifikation ska innehålla, när ingående moms får dras av och
  att privata kostnader inte hör till verksamheten.
- Grundreglerna ovan.

## Tillagt vid kontrollen 2026-11-16

- Inventarieregistret, avskrivning enligt plan, avyttring och förslag om årets avskrivningar.
- Periodisering med K2:s beloppsgräns. Gränsen höjdes från 5 000 till 7 000 kr genom BFNAR 2025:2,
  för räkenskapsår som börjar efter den 31 december 2025.
- Bolagsskatten och inkomstdeklaration 2 som SRU-filer, med fältförteckningen för 2026P4.
- Grundreglerna `inventarier`, `periodisering` och `bolagsskatt`.

## Kvar

- Den periodiska sammanställningen (fält 38 och försäljning till andra EU-länder) skrivs inte av
  Bokis. Kontonummer för vinstmarginal och trepartshandel finns inte i `momskoder-bas.txt`,
  eftersom BAS-planen inte ingår i repot; sätt momskoderna 07, 37 och 38 på dina egna konton.
- Själva inlämningen av iXBRL-filerna till Bolagsverket (kräver avtal med Bolagsverket), och
  Bolagsverkets egna kontroller vid inlämningen. Arelle mot hela taxonomin är provat, se
  `docs/anvandning.md`. Förändringar
  i eget kapital som inte går att föra till ett slag, och anläggningsnoter för egna
  utvecklingsutgifter, förskott och pågående nyanläggningar, visas men taggas inte.
- Årsredovisningen tas bara fram för perioder där Skatteverkets fältförteckning för INK2R finns
  (2026P4), eftersom posterna räknas via INK2R-kopplingen.
- Fältförteckningen för INK2 finns bara för 2026P4. Ett räkenskapsår som slutar i en annan period
  kräver Skatteverkets förteckning för den perioden. BAS kopplingstabell anger "Konton i BAS 2023";
  stäm av konton som är nya i BAS 2026 mot din kontoplan.
- Lagen säger inget om avrundning av själva skatten; Bokis bokför skatten i öre, och Skatteverkets
  beslut om slutlig skatt gäller.

## Källor

- Bokföringslagen (1999:1078), ändrad t.o.m. SFS 2024:342:
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/bokforingslag-19991078_sfs-1999-1078/>
- BFN, vägledning Bokföring (BFNAR 2013:2), uppdaterad 2024-09-16:
  <https://www.bfn.se/wp-content/uploads/vl13-2-bokforing.pdf>
- Mervärdesskattelagen (2023:200):
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/mervardesskattelag-2023200_sfs-2023-200/>
- Inkomstskattelagen (1999:1229):
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/inkomstskattelag-19991229_sfs-1999-1229/>
- Skatteverket, Fylla i momsdeklarationen:
  <https://www.skatteverket.se/foretag/moms/deklareramoms/fyllaimomsdeklarationen.4.3a2a542410ab40a421c80004214.html>
- Skatteverket, Momslagens regler om fakturering:
  <https://www.skatteverket.se/foretag/moms/saljavarorochtjanster/momslagensregleromfakturering.4.58d555751259e4d66168000403.html>
- Skatteverket, Köpa varor eller tjänster till företaget:
  <https://www.skatteverket.se/foretag/moms/kopavarorochtjanster/kopavarorellertjanstertillforetaget.4.7459477810df5bccdd480005156.html>
- Skatteverket, Avdrag för moms vid representation:
  <https://www.skatteverket.se/foretag/moms/kopavarorochtjanster/avdragformomsvidrepresentation.4.15532c7b1442f256baec84b.html>
- Skatteverket, Avdragslexikon:
  <https://www.skatteverket.se/foretag/skatterochavdrag/avdragforforetag/avdragslexikonforetag.4.3684199413c956649b550c8.html>
- Skatteverket, Omvänd betalningsskyldighet:
  <https://www.skatteverket.se/foretag/moms/sarskildamomsregler/omvandbetalningsskyldighet.4.47eb30f51122b1aaad28000258292.html>
- Lag (1974:174) om identitetsbeteckning för juridiska personer m.fl., ändrad t.o.m. SFS 2019:851:
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/lag-1974174-om-identitetsbeteckning-for_sfs-1974-174/>
- Folkbokföringslag (1991:481), ändrad t.o.m. SFS 2026:1613:
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/folkbokforingslag-1991481_sfs-1991-481/>
- Lag (2022:1697) om samordningsnummer, ändrad t.o.m. SFS 2026:1455:
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/lag-20221697-om-samordningsnummer_sfs-2022-1697/>
- Skatteverket, Personnummer (kontrollsiffran "räknas ut maskinellt", metoden anges inte):
  <https://www.skatteverket.se/privat/folkbokforing/personnummerochsamordningsnummer.4.3810a01c150939e893f18c29.html>
- BAS 2026: <https://www.bas.se/kontoplaner/>
- Årsredovisningslagen (1995:1554), ändrad t.o.m. SFS 2026:780:
  <https://www.riksdagen.se/sv/dokument-och-lagar/dokument/svensk-forfattningssamling/arsredovisningslag-19951554_sfs-1995-1554/>
- Förordning (2025:872) om prisbasbelopp för 2026: <https://data.riksdagen.se/dokument/sfs-2025-872.text>
- BFN, vägledning Årsredovisning i mindre företag (K2, BFNAR 2016:10), för räkenskapsår som börjar
  efter 2025-12-31, enligt K-regelverkssidan uppdaterad 2026-11-24 (den tidigare adressen
  `vl16-10-k2-kons2026.pdf` ger 404):
  <https://www.bfn.se/wp-content/uploads/vl16-10-k2-kons-2026.pdf>
- Taxonomier.se: K2 aktiebolag 2024-09-12 och fastställelseintyg 2020-12-01, med
  dokumentationen som elementlistan är tagen ur: <https://www.taxonomier.se/taxonomier-k2-ab-20240912.html>,
  <https://www.taxonomier.se/taxonomier-fi-2020.html>, tillämpningsexempel
  <https://www.taxonomier.se/tillampning.html>
- BAS kontoplan 2026 (v 1.1), eget kapital 2080–2099:
  <https://www.bas.se/wp-content/uploads/2026/04/BAS_kontoplan_2026_v2.pdf>
- Skatteverket, Belopp och procent 2026:
  <https://skatteverket.se/foretag/skatterochavdrag/beloppochprocent/2026.106.1522bf3f19aea8075ba3294.html>
- Skatteverket, Skatteregler för aktie- och handelsbolag (SKV 294 utg. 24):
  <https://www.skatteverket.se/download/18.6491ed82199c4722daef0c/1761209691103/skatteregler-for-aktie-och-handelsbolag-skv294-utgava24.pdf>
- Skatteverket, Teknisk information om filöverföring (SRU-formatet och fältförteckningarna för 2026P4):
  <https://skatteverket.se/foretag/inkomstdeklaration/forredovisningsbyraer/tekniskinformationomfiloverforing.4.13948c0e18e810bfa0cca8.html>
- BAS, kopplingstabell BAS–INK2: <https://www.bas.se/kontoplaner/sru/>
