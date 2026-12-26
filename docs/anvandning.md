# Använda Bokis

Alla kommandon i `bok`, säkerhetsnivåerna och hur bank, moms, bokslut, inkomstdeklaration och
agenten hänger ihop.

## Bokföra med `bok`

`bok` är verktyget för den som granskar och bokför. Ett förslag får inget verifikationsnummer;
numret tas ur serien först när du godkänner, och varje bokföring signeras med din nyckel
(`ssh-keygen -Y sign`, helst en YubiKey med en `ed25519-sk`-nyckel). Ett avvisat förslag
förbrukar inget nummer. Bokförda verifikationer, rader, underlag och historiken kan inte ändras
eller raderas; databasen själv vägrar. Fel rättas med en ny verifikation i serie R.

```bash
cargo build --release -p bok-cli          # ger target/release/bok
ssh-keygen -t ed25519-sk                  # en gång: nyckel på YubiKeyn, ger ~/.ssh/id_ed25519_sk
```

Organisationsnumret kontrolleras när bokföringen skapas och när en motpart anges: tio siffror
(NNNNNN-NNNN) med rätt kontrollsiffra, eller personnummer för en enskild firma. Numret sparas på
formen NNNNNN-NNNN även om det skrevs utan bindestreck. Ett utländskt nummer skrivs med landskoden
först, till exempel `DK12345678`; det kan Bokis inte kontrollera. Företagets uppgifter kan inte
ändras efteråt, så ett felskrivet nummer stoppas innan något sparas.

Databasen ligger i `~/.local/share/bokis/bokis.db` och underlagen i katalogen `underlag/` bredvid.
Ange annan plats med `--db` eller `BOKIS_DB`, och annan nyckel med `--key` eller `BOKIS_KEY`.

```bash
# Ny bokföring: företaget, din nyckel och första räkenskapsåret (A, B, I och R börjar på 1)
bok init --company "Exempel AB" --orgnr 559000-0005 --year 2026
bok account import kontoplan.se           # #KONTO ur en SIE-fil, eller KONTO;NAMN per rad

# Underlag och förslag
bok attachment add kvitto.pdf             # sparas oförändrat med SHA-256 och mottagningstid
bok propose --date 2026-03-15 --text "Papper" --line 5410=80,00 --line 2641=20,00 \
    --line 1930=-100,00 --attachment 1 --counterparty-name "Papper AB" --orgnr 556000-0001
# En privatperson utan nummer identifieras med namn och adress (sparas på en rad)
bok propose --date 2026-03-16 --text "Begagnad bokhylla" --line 5410=500,00 --line 1930=-500,00 \
    --counterparty-name "Anna Exempel" --motpart-adress "Storgatan 1, 123 45 Exempelstad"
bok motpart lagg-till --name "Anna Exempel" --adress "Storgatan 1, 123 45 Exempelstad"
bok proposals                             # förslag som väntar på beslut
bok approve 1                             # bokför som nästa nummer i serien; rör vid nyckeln
bok reject 2 --reason "dubblett"

# Fel första dag på det första räkenskapsåret (se nedan)
bok ar ratta-start 2026-03-16 --orsak "Registreringsbeviset anger första räkenskapsåret"

# Rättelse: ny verifikation i serie R som tar ut originalet (och lägger till rätt rader)
bok correct A1 --reason "fel konto" --line 6110=80,00 --line 1930=-80,00 --approve

# Perioder: öppen → under avstämning → stängd → låst. Stängd och låst öppnas aldrig igen.
bok period review 2026-03 && bok period close 2026-03 && bok period lock 2026-03

# Rapporter, kontroll och export
bok journal                               # grundbok i registreringsordning
bok ledger --account 1930                 # huvudbok med ingående balans
bok trial-balance                         # saldobalans
bok saldobalans --till 2026-03-15         # balansen vid slutet av en dag (--fran för en början)
bok show A1                               # verifikationen med signatur och hashar
bok history                               # behandlingshistoriken
bok verify                                # serier, historikens kedja, signaturer, arkivet
bok export sie --out bokis-2026.se        # SIE 4 med #IB, #UB och #RES, och föregående år (-1)
```

### Det första räkenskapsårets början

Ett aktiebolags första räkenskapsår börjar den dag Bolagsverket registrerar bolaget; dagen står på
registreringsbeviset. Aktiekapitalet sätts in tidigare. Är året upplagt från fel dag rättar
`bok ar ratta-start <dag> --orsak "..."` den. Rättningen är en signerad händelse i
behandlingshistoriken och kan göras om; den senaste gäller.

- Årsredovisningen, deklarationen, bokslutet, SIE-filens `#RAR` och datumen under *På gång* följer
  den rättade dagen.
- Verifikationerna, perioderna och signaturerna ändras inte. Det som är daterat före den nya dagen,
  till exempel aktiekapitalet, hör till året och har kvar datumet då affärshändelsen inträffade.
  I SIE-filen ligger en sådan verifikation före `#RAR`, vilket en del program kan anmärka på.
- Bara det första året kan rättas, inte till en dag före den upplagda, och inte när bokslutsposter
  i serie B är bokförda: de är räknade på årets längd och rättas först.

Positivt belopp i `--line` är debet och negativt kredit. Ett förslag kan också läggas som JSON
med `--file` (samma form som agenten kommer att använda). Kommandona har svenska alias:
`godkann`, `avvisa`, `ratta`, `grundbok`, `huvudbok`, `saldobalans`, `verifiera` med flera.
Det finns inga kommandon som raderar, nollställer eller återställer en databas, och `bok init`
skriver aldrig över en befintlig fil.

## Säkerhetsnivå

Bokföringslagen kräver ingen viss sorts signatur. Den kräver att det syns vem som gjorde vad och
när, och att bokföringen inte kan ändras i efterhand utan att det märks. Det klarar Bokis på alla
tre nivåerna. Nivån avgör hur svårt det är för någon annan, till exempel en AI-agent på samma
dator, att godkänna något i ditt namn.

| Nivå | Bokis godtar | Vem kan signera i ditt namn |
|------|--------------|-----------------------------|
| `mjukvara` | alla registrerade nycklar, också en nyckelfil | allt som kör som du och når nyckeln |
| `hardvara` (standard) | bara hårdvarunycklar, som måste röras vid varje signatur | bara den som rör nyckeln |
| `hardvara-pin` | som `hardvara`, och nyckelns PIN vid varje signatur | bara den som rör nyckeln och kan PIN-koden |

```bash
ssh-keygen -t ed25519-sk                       # hardvara: nyckeln på YubiKeyn
ssh-keygen -t ed25519-sk -O verify-required    # hardvara-pin: YubiKeyn kräver också PIN
ssh-keygen -t ed25519                          # mjukvara: en nyckelfil, gärna med lösenfras

bok init --security mjukvara --company "Exempel AB" --orgnr 559000-0005 --year 2026
bok sakerhet visa                              # nivån och alla beslut om den
bok sakerhet satt hardvara-pin                 # signeras; beslutet står i historiken
```

Den som höjer nivån signerar med en nyckel som klarar den nya nivån, och den som sänker den med en
nyckel som klarar den gamla. En agent eller någon som kommit åt en nyckelfil kan alltså inte sänka
nivån. Registrera en reservnyckel med `bok nyckel lagg-till` innan du höjer. Utan en nyckel som
klarar nivån går det inte att signera något alls.

På nivån `mjukvara` gör en lösenfras på nyckelfilen stor skillnad, men den syns inte i signaturen.
Bokis kan därför inte kräva den. Ha nyckeln i ssh-agent bara när du godkänner, till exempel med
`ssh-add -t 10m ~/.ssh/id_ed25519`, och peka ut den med `BOKIS_KEY`.

Bokis prövar det som signaturen visar: nyckeltypen och om nyckeln intygade beröring och PIN. Att
en hårdvarunyckel verkligen sitter i en YubiKey förutsätter att det var du som registrerade den. En
bokföring från före nivåerna har inget beslut och godtar alla registrerade nycklar tills du
beslutar en nivå.

## Inkorg, kopior, bank, moms, bokslut och agent

```bash
cargo build --release -p bok-cli -p bok-mcp -p bok-review

# Inkorg: nya filer arkiveras oförändrade, registreras och flyttas sedan till <mapp>/inlasta
bok inkorg ~/Kvitton

# Kopior till en extern plats (BFNAR 2013:2 p. 8.2), med SHA-256-manifest
bok kopia skapa /media/usb/bokis          # konsistent kopia av databasen och nya underlag
bok kopia lista /media/usb/bokis
bok kopia kontrollera /media/usb/bokis/kopior/<tid>
bok kopia las-in /media/usb/bokis/kopior/<tid> /tmp/provlasning   # bara till en tom katalog
bok kopia ova /media/usb/bokis           # återläsningsövning med den senaste kopian, se nedan

# Bank: kontoutdraget arkiveras som underlag och raderna läses in (en gång, även om filen läses igen)
bok bank importera utdrag.xml             # camt.053; CSV med --csv-account <konto>; --account 1930
bok bank importera transactions-….csv --csv-account <kontonummer>   # Lunar Business, se nedan
# Stripe: saldot hos Stripe är ett eget "bankkonto" (1686) med saldohistoriken som kontoutdrag.
# Raden får nettot som belopp, brutto och avgift står i texten. Utbetalningen bokas 1930/1686 en
# gång och stäms av mot båda raderna: Stripe-raden på 1686 och insättningen på 1930. En
# verifikation stäms av mot högst en rad per bokföringskonto. Regeln stripe säger hur agenten
# konterar.
bok bank importera balance_history.csv --csv-account Stripe --account 1686
# Skattekontot: Skatteverkets kontoutdrag som CSV (e-tjänsten Skattekonto) läses mot 1630.
bok bank importera skattekonto.csv
bok bank rader                            # rader som inte är avstämda (--all för alla)
bok bank forslag                          # verifikationer med samma belopp, och agentens förslag
bok bank matcha 1 A12                     # stäm av rad 1 mot A12 (beloppet på 1930 måste stämma)
bok bank matcha 2 --explanation "..."     # eller med en skriftlig förklaring
# Pekar ett förslag på bankrader (agentens bankrad_ids) stämmer bok godkann av dem mot den nya
# verifikationen direkt, med samma kontroller som bok bank matcha. Stämmer beloppet inte står
# bokföringen fast och raden väntar på bok bank matcha.
# En period med bankrader som inte är avstämda kan varken stängas eller låsas. Den stängs inte
# heller förrän ett kontoutdrag har lästs in efter periodens slut och bankens saldo vid periodens
# slut stämmer med bokföringen. En skillnad som har en förklaring läggs in med bok avstam.

# Moms: momskoden på kontot är rutan i momsdeklarationen, och den är data i kontoplanen.
bok konto importera kontoplan.se --vat-codes docs/momskoder-bas.txt   # KONTROLLERA filen först
bok moms 2026-03                          # eller 2026-01:2026-03, eller 2026
bok moms 2026-03 --deklarerad             # efter inlämningen: rutorna sparas i historiken
bok konto momskoder ändringar.txt --from 2026-07-01                   # ändringar gäller framåt

# Avstämning mot ett externt saldo, till exempel skattekontot mot Skatteverket; loggas i historiken
bok avstam 1630 --date 2026-03-31 --balance 12345,00 --note "Skattekontot mars"

# Systemdokumentation, genererad ur bokföringen: spärrarna som de står i schemat, agentens och
# granskarens operationer, nycklar, perioder, momskoder och en full verifiering. Loggas i historiken.
bok systemdokumentation systemdokumentation-2026-11.md

# Arkivplan (BFNAR 2013:2 p. 8.3 och 9.2 d): vad som arkiveras, var, hur ofta och hur det
# kontrolleras. Planen är din egen JSON-fil (mall: docs/arkivplan-exempel.json) och läggs in som en ny
# version i historiken; systemdokumentationen och insynen visar den med bevarandetid per år och den
# senaste kopian till varje plats som har en "sokvag".
bok arkivplan satt arkivplan.json
bok arkivplan visa

# Bokslut: förslag som du granskar och bokför med nyckeln som alla andra (se Bokslut nedan)
bok bokslut avskrivningar --year 2026     # serie B: årets avskrivningar ur inventarieregistret
bok bokslut overavskrivningar --year 2026 # serie B: 30- eller 20-regeln, frivilligt
bok bokslut periodiseringsfond --year 2026   # serie B: högst 25 % av överskottet, före skatten
bok bokslut skatt --year 2026             # serie B: bolagsskatten ur deklarationens överskott
bok bokslut resultat --year 2026          # serie B: årets resultat från 8999 till 2099 (--equity-account 2019 för EF)
bok ar lagg-till 2027
bok bokslut ib --year 2026                # serie I i 2027: balanskontonas utgående saldon
bok arkivpaket /media/usb/arkiv --year 2026   # SIE, rapporter, underlag, historik, systemdok, programmet
                                          # kontrolleras utan Bokis: sha256sum -c manifest.sha256

# Regler som agenten följer (hamta_regler). Varje version signeras och gäller från ett datum.
bok regel lagg-till molntjanster --text "Molntjänster: 5420, ingående moms 25 % på 2641." --from 2026-01-01
bok regel lista                           # som de gäller i dag (--date, --all)

# Agentens frågor och flaggor blir ärenden som du besvarar. Bara ditt svar på en flagga
# kan ändra ett underlags status, och aldrig för ett bokfört underlag.
bok arende lista                          # obesvarade (--all för alla)
bok arende svara 3 "Kund X och jag"
bok arende svara 4 "Reklam" --mark ej-rakenskapsinformation   # eller --mark dubblett

# Agenten: MCP-server över stdio. Den kan läsa och föreslå men inte bokföra.
claude mcp add bokis -- ~/bokforing/target/release/bok-mcp --db ~/.local/share/bokis/bokis.db

# Granskningsvyn på 127.0.0.1: förslaget bredvid underlaget, godkänn signerar med nyckeln.
# Sidorna Bank och Ärenden: stäm av bankrader mot föreslagna verifikationer och svara på agentens
# frågor och flaggor. Länken som skrivs ut fungerar en gång.
bok-review --db ~/.local/share/bokis/bokis.db
```

## Profilen och det som är på gång

`bok pagang` visar vad bolaget ska göra och sista dagen för det, med skälet och lagrummet. Datumen
räknas fram ur bokföringen och några uppgifter om bolaget, profilen. De gäller aktiebolag.

```bash
bok profil                      # uppgifterna, deras källor och vad som saknas
bok profil satt momsperiod helar --kalla "verksamt.se" --hamtad 2026-11-29
bok profil satt arbetsgivare ja --fran 2027-02-01 --kalla "Beslut från Skatteverket"

bok pagang                      # de närmaste 120 dagarna, och en rad om det som kommer senare
bok pagang --dagar 366
bok pagang klar arsstamma-2026 --datum 2027-05-20   # stämmans dag styr när årsredovisningen ska in
bok pagang oppna arsstamma-2026                     # visa det igen
```

- **Uppgifterna** är `momsperiod` (`helar`, `kvartal`, `manad`, `ingen`), `momsmetod`,
  `arbetsgivare`, `preliminarskatt` och `f-skatt`. En felaktig uppgift rättas genom att den läggs in
  igen med samma `--fran`. Saknas en uppgift säger listan vilka datum som inte visas.
- **Helårsmomsen** har ett tidigare datum om bolaget har handlat med andra EU-länder under året. Det
  läses ur momsrapporten, så ett enda köp i ruta 21 räcker. Ruta 22 ger också det tidigare datumet,
  med en upplysning om att det är oklart.
- **Momsen är klar** när deklarationen är registrerad med `bok moms <period> --deklarerad`. Det andra
  markeras för hand. Preliminärskatten försvinner ur listan när dagen har passerat.
- **Helger:** listan visar dagen i lagen och, när helgregeln (lagen 1930:173, 2 §) gäller, nästa
  vardag. För årsstämman och årsredovisningen visas bara dagen i lagen.
- **Det som redan var försenat** när planeringen togs i bruk visas inte, utom moms. Bokis kan inte veta
  om det är gjort.

### Egna bevakningar, och agentens förslag

```bash
bok bevakning                                        # alla, närmast först
bok bevakning lagg-till 2027-02-01 "Följ upp beslutet" --paminn 14 --anteckning "Ring om det dröjer"
bok bevakning klar 5
bok bevakning avvisa 5                               # inte aktuell längre
bok bevakning oppna 5                                # visa den igen

bok bevakning bekrafta 6                             # ett datum som agenten har föreslagit
bok profil bekrafta 3                                # en uppgift som agenten har föreslagit
bok profil avvisa 3
```

Agenten kan läsa profilen och listan, och föreslå uppgifter och bevakningar ur ett beslut eller avtal
som du visar. Den kan inte bekräfta, ändra eller markera något klart. En föreslagen bevakning syns i
`bok pagang`, märkt "obekräftad". En föreslagen uppgift påverkar inga datum förrän du har bekräftat
den. Avvisar du ett förslag kan agenten inte lägga samma sak igen, utom en uppgift med en ny källa.
Högst 50 förslag av varje sort kan vänta samtidigt.

En bevakning syns i `bok pagang` när dagen ligger inom listan eller när påminnelsen har börjat, och
den ligger kvar tills den är klar. `--paminn` är antalet dagar före, normalt 7. Vill du ha
påminnelserna i telefonen lägger du till dem som en kalender, se
[Bokis på distans](distans.md).

Uppgifterna och bevakningarna ligger i `planering.db` bredvid bokföringen. De är inte räkenskapsinformation: inget
signeras, inget hamnar i behandlingshistoriken och de är inte med i insynen eller arkivpaketet.
`bok kopia skapa` tar med filen. Listan är en hjälp och ersätter inte Skatteverkets besked till
bolaget.

## Kontoutdrag från Lunar

Lunar Business har ingen camt.053. Exportera i stället CSV under kontots Detaljer, "Exportera
kontoutdrag", med filformatet CSV och utan bilagor. Bokis känner igen filen på rubrikraden, läser
raderna i tidsordning (Lunar lägger den senaste först) och kontrollerar saldot med radernas saldon.
Samma rad känns igen på Lunars transaktions-id, så exporter som överlappar ger inga dubbletter,
och etiketten i `--csv-account` spelar ingen roll för det. Rader som lästes in före 2026-12-08 känns
igen bara med samma etikett som då. I camt.053 känns en rad igen på bankens referens
(`AcctSvcrRef`) tillsammans med datum och belopp, eftersom en del banker numrerar om per utdrag.

Exporten känns igen med svenska eller engelska rubriker och med komma, semikolon eller tab mellan
fälten. Har en rad ett belopp i kolumnen "Utländska belopp" läggs det till texten, till exempel
"Hosting (-456,30 EUR)".

## Skattekontot

Skatteverkets e-tjänst Skattekonto exporterar transaktionerna som CSV: semikolon, citattecken, hela
kronor och raderna "Ingående saldo" och "Utgående saldo" utan datum. `bok bank importera` känner
igen filen och läser den mot 1630 (ändra med `--account`). Saldot efter varje rad räknas ur det
ingående, och det utgående måste stämma. Raderna stäms sedan av med `bok bank matcha` som
bankrader, och en månad stängs först när skattekontots saldo stämmer med 1630.

## Moms

Momsrapporten summerar bokförda rader per momskod med blankettens tecken och räknar fram ruta
49. Rutorna står i hela kronor med öret struket, som de lämnas i deklarationen, och ruta 49 räknas
ur dem; det är det beloppet Skatteverket drar. Den bokförda momsen netto, i kronor och öre, kan
skilja sig med några kronor. Skillnaden är öresavrundning, och `bok moms` skriver ut den så att du
bokför den när du avräknar momsen (normalt på 3740). Verifikationer med en rad på ett konto med momskod 49 (2650) är momsavräkningar och räknas
inte med. [`momskoder-bas.txt`](momskoder-bas.txt) är granskad mot BAS 2026 och Skatteverkets
beskrivning av fälten, se [lagkontrollen](lagkontroll.md). Stäm ändå av den mot din egen
kontoplan.

**Vinstmarginalbeskattning (ruta 07).** Ge både försäljningskontot och inköpskontot för varorna
momskod 07. Försäljningen bokas utan momsen på marginalen, och momsen på ett konto med kod 10–12.
Köpt för 6 000 kr och sålt för 10 000 kr: marginalen 4 000 kr innehåller 800 kr moms, så
försäljningen bokas med 9 200 kr och momsen med 800 kr, och ruta 07 blir 9 200 − 6 000 = 3 200 kr.
Blir marginalen för perioden negativ redovisas ruta 07 som 0 kr, och `bok moms` säger till.

**Trepartshandel (rutorna 37 och 38).** Som mellanman bokar du inköpet på ett konto med momskod 37
och försäljningen på ett konto med momskod 38, utan moms. `bok moms` påminner om att beloppet i
ruta 38 också ska med i den periodiska sammanställningen, som du lämnar själv. Detsamma gäller
varor och tjänster till andra EU-länder i rutorna 35 och 39.

**Kontroller.** `bok moms` säger till när ett försäljnings- eller momskonto (3000–3699,
2610–2649) har bokförda rader men ingen momskod, eftersom de då inte kommer med i rapporten. Den
gör också Skatteverkets parkontroller: ett underlag utan moms (till exempel ruta 05 med 10–12
tomma), moms utan underlag, och moms som är mer än 25 % av underlaget.

**Avräkning.** En verifikation räknas som momsavräkning när den har en rad på ett konto med
momskod 49 (2650), eller när alla dess momsrader går i avräkningens riktning och motposten står på
1600–1699 (till exempel 1650 eller skattekontot 1630) med eventuell öresavrundning på 3700–3799.

**Deklarerade perioder.** `--deklarerad` sparar rutorna för perioden i historiken. Ändras en
deklarerad period efteråt, genom en rättelse eller en sen verifikation, varnar `bok godkann`,
`bok moms` och `bok verifiera` med rutorna som ändrats. Då lämnar du en rättad deklaration hos
Skatteverket.

## Bokslut: inventarier, periodiseringar, periodiseringsfond och skatt

Bokslutsposterna blir förslag i serie B, daterade räkenskapsårets sista dag, som du granskar och
bokför med `bok godkann` som alla andra. Bokis räknar beloppen; ingenting bokförs utan din
signatur, och samma förslag läggs inte två gånger. Ordningen nedan är den naturliga: avskrivningar
och periodiseringar först, sedan överavskrivningarna, periodiseringsfonden, skatten och sist årets
resultat.

```bash
# Inventarieregistret. Anskaffningen bokförs som vanligt (till exempel 1220), sedan registreras den.
bok inventarie lagg-till --name "Bärbar dator" --date 2026-05-12 --amount 36000 --life 36 --voucher A2
bok inventarie lista --year 2026          # bokfört värde enligt plan och avstämning mot huvudboken
bok inventarie plan 1                     # avskrivning och bokfört värde år för år
bok inventarie avyttra 1 --date 2027-03-15 --kind forsaljning --price 20000 --vat 5000
bok inventarie avyttra 2 --date 2026-05-12 --kind felregistrering --note "Dras av direkt"

# Årets avskrivningar enligt plan (debet 7832, kredit 1229 per inventarium)
bok bokslut avskrivningar --year 2026

# Överavskrivningar på maskiner och inventarier (debet 8853, kredit 2153). Utan --belopp föreslås
# det största som 30- eller 20-regeln tillåter; --belopp är årets förändring, negativ för återföring.
bok bokslut overavskrivningar --year 2026   # --belopp 5000 för mindre

# Periodisering: förutbetald-kostnad, upplupen-kostnad, forutbetald-intakt eller upplupen-intakt.
# --aterfor lägger också återföringen på nästa års första dag.
bok bokslut periodisera --year 2026 --kind forutbetald-kostnad --account 6310 --amount 12000 \
    --from 2026-11-01 --to 2027-10-31 --text "Företagsförsäkring" --aterfor

# Avsättning till periodiseringsfond (debet 8811, kredit kontot som heter "Periodiseringsfond 2026").
# Utan --belopp föreslås taket; --fondkonto om kontoplanen saknar kontot.
bok bokslut periodiseringsfond --year 2026   # --belopp 20000 för mindre än taket

# Bolagsskatten ur deklarationens överskott (debet 8910, kredit 2512)
bok bokslut skatt --year 2026             # --falt 4.14a=150000 för underskott från tidigare år

bok bokslut resultat --year 2026          # sist: årets resultat till eget kapital

# Det nya året, efter årsstämman: vinstdispositionen ur 2099 (utdelning till 2898, resten till 2091)
bok bokslut vinstdisposition --datum 2027-05-20 --utdelning 20000
```

**Ordningen.** Varje steg räknar på det som är bokfört, så skatten, periodiseringsfonden och årets
resultat föreslås inte medan andra förslag i året väntar på beslut. Ingående balans i nästa år
föreslås först när alla perioder i det gamla året är stängda. Vinstdispositionen kräver att den
ingående balansen finns på 2099; vid en förlust föreslås ingen utdelning.

**Påminnelser i deklarationen.** `bok deklaration ink2` och insynens deklarationssida påminner om särskild
löneskatt när kontona 7410–7469 har pensionskostnader (INK2 1.4), om förra årets underskott
(4.14a) och om schablonintäkten när det fanns periodiseringsfonder vid årets ingång (4.6a). Ange
värdena med `--falt` så tystnar påminnelserna.

**Överavskrivningar.** Skattemässigt får maskiner och inventarier skrivas av snabbare än planen, om
bokslutet visar samma avskrivning (räkenskapsenlig avskrivning, IL 18 kap. 13–17 §§). Skillnaden
bokförs som en bokslutsdisposition på 8853 mot 2153 och hamnar i INK2R 3.23 och 2.30. Det
skattemässiga värdet vid årets slut får inte bli lägre än det lägsta av två värden:

- **30-regeln:** värdet vid årets ingång plus årets anskaffningar som finns kvar, minus ersättningen
  för sålda inventarier, och av det högst 30 % avdrag.
- **20-regeln:** anskaffningsvärdet för inventarierna som finns kvar, minus 20 % per år sedan
  anskaffningen.

Är räkenskapsåret kortare eller längre än tolv månader jämkas avdraget (13 § sista stycket). Bokis
räknar bara hela månader och jämkar också 20-regeln, så avdraget blir aldrig större än lagen medger.
Ett år från 27 april till 31 december räknas som åtta månader. Underlaget är inventarieregistret,
bara inventarier på 1200–1299, och årets avskrivningar enligt plan ska vara bokförda först. När
överavskrivningarna är större än det tillåtna föreslås en återföring. Överavskrivningar är
frivilliga: med en kort plan, som tre år på en dator, tillåter reglerna ofta ingenting.

**Inventarier.** Avskrivningen är linjär enligt plan: lika mycket varje månad från den månad
inventariet tas i bruk (`--from 2026-06` om det inte är anskaffningsmånaden), som K2 tillåter.
K2 godtar fem år, 60 månader, som nyttjandeperiod för inventarier, men då utan restvärde
(`--residual`; K2 punkt 10.25 och 10.27). Ett inventarium vars
anskaffningsvärde utan moms understiger ett halvt prisbasbelopp (29 600 kr för 2026), eller vars
livslängd är högst tre år, får kostnadsföras direkt (det är prisbasbeloppet för året då
beskattningsåret går ut som gäller); `bok inventarie lagg-till` säger till.
Prisbasbeloppen finns i `crates/bok-inventarier/data/prisbasbelopp.txt` och läggs till varje år.
Registret kan bara växa: ett inventarium som registrerats fel stryks med en avgång av typen
`felregistrering` och registreras på nytt. Vid försäljning och utrangering skrivs inventariet av till
och med månaden före avgången, och förslaget bokför vinsten eller förlusten (3973 eller 7973).
Är årets avskrivning redan bokförd när avgången registreras, till exempel för helår, räknas den av,
och det som bokförts efter avgångsmånaden återförs. Momsen på en försäljning anges från fakturan med `--vat`; Bokis räknar aldrig fram den.

**Periodisering.** Andelen räknas per dag. En utgift eller inkomst under 7 000 kr per faktura eller
avtal behöver inte periodiseras enligt K2 (5 000 kr för räkenskapsår som började före 2026);
`--anda` periodiserar ändå.

**Periodiseringsfond.** Ett aktiebolag får avsätta högst 25 % av överskottet, räknat utan
avdraget för själva avsättningen (IL 30 kap. 5 §); taket avrundas nedåt till hela kronor och ett
större belopp vägras. Är något redan avsatt för året föreslås bara skillnaden. Föreslå fonden före
skatten: deklarationen läser avsättningen ur kontona (8811 i INK2R 3.22, fonden i 2.29), så skatten
räknas på överskottet efter avsättningen. Fanns det fonder vid årets ingång anges schablonintäkten
med `--falt 4.6a=…` till både fonden och skatten; förslaget påminner om det. Fonden ska återföras
senast det sjätte beskattningsåret efter avsättningen (IL 30 kap. 7 §), och det gör du själv med
en verifikation (8819 mot fondkontot).

**Ingående balans som är fel.** Rätta I-verifikationen med `bok correct` som vilken verifikation
som helst. Rättelsen hamnar i serie R men räknas fortfarande till årets ingående balans: i
saldobalansen, huvudboken, `#IB` i SIE-filen och kontrollen mot förra årets utgående balans. Den
får bara röra balanskonton.

**Skatt.** Överskottet avrundas nedåt till helt tiotal kronor och skatten är 20,6 % av det. Är
skatten redan bokförd föreslås bara skillnaden.

## Tidsstämplar (RFC 3161)

Behandlingshistoriken är en hashkedja. En tidsstämpel från en tidsstämpeltjänst (TSA) på kedjans
senaste hash visar att hela historiken fram till dess fanns vid tidpunkten och inte har skrivits om
efteråt, utan att man behöver lita på datorns klocka. Bara hashen (SHA-256) och ett slumptal lämnar
datorn; varje svar sparas oförändrat som en egen händelse `tidsstampel.skapad`.

Tjänsterna är en lista, och listan är tom från början: då är tidsstämplingen avstängd och
`bok tidsstampel skapa` gör ingenting. Samma hash skickas till varje tjänst i listan, och varje svar
sparas för sig. En tjänst som inte svarar ger en varning, inte ett fel, så länge minst en tjänst har
gett en tidsstämpel. Varje svar verifieras mot rotcertifikatet för den tjänst som signerade det.

```bash
# /etc/environment (eller --tsa och --ca, flera gånger):
#   BOKIS_TSA="http://<tjänst 1> http://<tjänst 2>"
#   BOKIS_TSA_CA="/etc/bokis/tsa1-rot.pem /etc/bokis/tsa2-rot.pem"
bok tidsstampel skapa                  # alla tjänster i listan; --schemalagd när ett jobb kör den
bok tidsstampel lista
bok tidsstampel kontrollera            # hash och signatur för varje sparat svar
bok verifiera                          # gör samma kontroll som en del av hela verifieringen
```

Vilka tjänster bokföringen litar på är ett beslut för företaget. Slagen av tjänster:

- **Kvalificerade tidsstämpeltjänster enligt eIDAS-förordningen (EU) nr 910/2014**, som finns i
  EU-ländernas förtroendelistor. De har starkast rättslig verkan och kostar oftast pengar.
- **Certifikatutfärdares tidsstämpeltjänster**, som många utfärdare erbjuder fritt för
  kodsignering, till exempel DigiCert (`http://timestamp.digicert.com`) och Sectigo
  (`http://timestamp.sectigo.com`). De följer RFC 3161 men är inte kvalificerade.
- **Fria tjänster** som drivs av enskilda eller föreningar.

Två tjänster från olika utfärdare gör att en tidsstämpel finns kvar även om den ena tjänsten är nere
eller senare inte går att lita på. Bara `http://` stöds, eftersom svaret är signerat av tjänsten och
kontrolleras. Hämta varje tjänsts rotcertifikat (och eventuella mellancertifikat i samma PEM-fil)
från utfärdaren. Kräver `openssl` (OpenSSL 3).

En tidsstämpel per dygn räcker gott. [`systemd/bok-tidsstampel.service`](systemd/bok-tidsstampel.service)
och [`systemd/bok-tidsstampel.timer`](systemd/bok-tidsstampel.timer) är exempel som stämplar varje
natt 02.45, efter nattens kopia; med `--schemalagd` loggas händelserna som systemet
`bok-tidsstampel` och inte som en person.

## Återläsningsövning

En kopia är bara värd något om den går att läsa in. `bok kopia ova <mål>` övar det:

1. Den senaste kopian under målet (`<mål>/kopior/<tid>`) läses in i en tillfällig katalog med samma
   kod som `bok kopia las-in`, och bokföringen verifieras där: kedjan, spärrarna och underlagen.
2. Tidsstämplarna i kopian prövas mot kedjan och, med `--ca` eller `BOKIS_TSA_CA`, mot
   rotcertifikaten.
3. Kedjans topp i kopian ska finnas med samma hash i den levande bokföringen, och kopian får vara
   högst ett dygn äldre än den (`--hogst-timmar 24`): skapad senast för ett dygn sedan, och utan att
   sakna en händelse som är äldre än så.
4. Den tillfälliga katalogen tas bort (`--tmp <katalog>` väljer var den skapas).
5. Resultatet sparas som händelsen `kopia.ovning`, godkänt eller inte, med problemen. Med
   `--schemalagd` loggas den som systemet `bok-kopia-ova`. En underkänd övning ger en felkod.

Översikten i insynen och systemdokumentationen visar när övningen senast gick igenom.
[`systemd/bok-ova.service`](systemd/bok-ova.service) och [`systemd/bok-ova.timer`](systemd/bok-ova.timer)
är exempel som övar varje söndag 03.30, efter nattens kopia och tidsstämpel.

## Årsredovisning enligt K2

Årsredovisningen för ett mindre aktiebolag tas fram ur bokföringen: resultaträkningen enligt K2
punkt 4.4, balansräkningen i förkortad form (punkt 4.8) med eget kapital per post, flerårsöversikt,
förändringar i eget kapital, resultatdisposition och noter. Det som inte står i bokföringen skriver
styrelsen själv i en JSON-fil (mall: [`arsredovisning-exempel.json`](arsredovisning-exempel.json)):
säte, verksamheten, väsentliga händelser, medelantal anställda, föreslagen utdelning, eventuella
ställda säkerheter och eventualförpliktelser, vem som skriver under och, efter stämman,
fastställelseintyget.

```bash
bok arsredovisning text texter.json --year 2026       # läggs in i historiken; en ny fil blir en ny version
bok arsredovisning kontroll --year 2026               # balansräkningen balanserar, resultatet och eget kapital går ihop
bok arsredovisning skriv arsredovisning-2026.html --year 2026   # fristående HTML; skriv ut till PDF i webbläsaren
bok arsredovisning ixbrl inlamning-2026 --year 2026   # XHTML med inline-XBRL för Bolagsverket, och intyget
```

`ixbrl` skriver samma årsredovisning som XHTML med inline-XBRL enligt taxonomin "Årsredovisning för
aktiebolag enligt K2-regelverket" (version 2024-09-12, resultaträkning och förkortad
balansräkning), och, när texterna har `faststallelse` med stämmans datum och den som intygar,
fastställelseintyget som eget dokument enligt Bolagsverkets taxonomi (2020-12-01). Siffrorna och
texterna är desamma som i HTML-versionen; samma renderare skriver båda. Filerna kontrolleras först
mot taxonomins elementlista (`crates/bok-arsredovisning/data/k2-element.txt`): välformad XML,
kända och icke-abstrakta begrepp, rätt kontexter och enheter, och att balansräkningen balanserar och
resultatet stämmer. Fasta texter och värdelistor prövas mot taxonomins egna värden
(`crates/bok-arsredovisning/data/k2-varden.txt`, uttagna ur taxonomipaketet med
`scripts/taxonomi-varden.py`), och markeringen ska hålla sig till XHTML 1.1, som inline-XBRL
kräver. Bolagsverket validerar mer vid inlämningen, och inlämningen gör företaget själv; Bokis
skickar inget.

Före inlämningen kan filerna prövas i Arelle (Apache 2.0) mot hela taxonomin. Lägg Arelle i en egen
miljö och taxonomipaketet från taxonomier.se bredvid, utan att packa upp det:

```bash
uv venv arelle && VIRTUAL_ENV=arelle uv pip install arelle-release
arelle/bin/arelleCmdLine --file arsredovisning-2026.xhtml \
  --packages taxonomi-paket-2026-08-31.zip --validate --calc=c11r --formula=run
```

Första körningen hämtar XBRL:s egna scheman och tar några minuter. Går filen igenom skriver Arelle
bara rader som börjar med `[info]`; varje fel har sin kod inom hakparentes, till exempel
`[arelle:xhtmlClassError]`. Gör samma sak med fastställelseintyget.

Det som taggas utöver räkningarna:

- **Värdelistorna**, dolda i filen: svenska, svenska kronor, normalform (hela kronor), säte i
  Sverige, och vem som avger årsredovisningen: styrelsen, styrelsen och verkställande direktören
  (när någon som skriver under har rollen Verkställande direktör) eller likvidatorn. Meningen på
  försättsbladet följer samma val.
- **Fastställelseintyget** med taxonomins fasta texter ordagrant, också intygandet att de
  elektroniska handlingarna överensstämmer med originalen.
- **Förändringar i eget kapital per slag**: nyemission, fondemission, erhållna och återbetalda
  aktieägartillskott, utdelning, balansering i ny räkning och förändring av reservfond, ur årets
  verifikationer mot 2080–2099 och deras motkonton. Taxonomin för K2 har inget begrepp för
  "övriga förändringar"; det som inte går att föra till ett slag visas under den rubriken, taggas
  inte och ger en varning.
- **Anläggningsnoten per post** med taxonomins BAS-referenser: till exempel Inventarier, verktyg och
  installationer (122x, 125x–126x), Maskiner och andra tekniska anläggningar (121x, 123x–124x),
  Byggnader och mark, Förbättringsutgifter på annans fastighet och immateriella poster. Konton i
  samma post summeras i en tabell. Poster som K2 inte har not för, och konton utan post, visas men
  taggas inte och ger en varning.
- **Kassa och bank** utan redovisningsmedel; har bolaget redovisningsmedel (199x) står de på en
  egen rad, eftersom taxonomin har var sitt begrepp för dem.

**Dagen för underskrifterna.** Skriver alla under samma dag anges den som `"datum"` under
`"undertecknande"`; skriver de under olika dagar får varje företrädare ett eget `"datum"`. Utan dag
skriver `skriv` en tom rad att fylla i för hand, men `ixbrl` skriver ingen fil: Bolagsverket kräver
en dag för varje företrädare, och årsredovisningen är undertecknad den sista dagen.

Undertecknarnas namn delas i tilltalsnamn och efternamn vid sista mellanslaget; ange
`"tilltalsnamn"` och `"efternamn"` i texterna om det inte stämmer. Rollen i fastställelseintyget
måste vara en av taxonomins: Styrelseledamot, Styrelsesuppleant, Verkställande direktör,
Likvidator eller Likvidatorssuppleant.

Gör bokslutsposterna först (avskrivningar, periodiseringar, skatt); årets resultat behöver inte
vara bokfört mot eget kapital, det visas ändå som Årets resultat. Klarar årsredovisningen inte
kontrollerna märks sidan som utkast. Kontrollerna prövar också datumen: underskrifterna efter
räkenskapsårets slut, stämman efter underskrifterna och fastställelseintyget på eller efter
stämman.

Upplysningarna (`Obs:`) stoppar inte årsredovisningen, men säger vad som återstår innan den skrivs
under: året har inte slutat, perioder är inte stängda, förslag väntar på beslut eller ingen skatt
är bokförd fast det finns ett överskott. När eget kapital är mindre än hälften av aktiekapitalet
påminner de om kontrollbalansräkningen (ABL 25 kap. 13 §). Konton i 1300–1399, till exempel en
hyresdeposition, får en not om finansiella anläggningstillgångar med årets förändringar. Insynen har en flik Årsredovisning per räkenskapsår.
Underskrifterna görs på den utskrivna eller elektroniskt undertecknade årsredovisningen, utanför
Bokis.

## Inkomstdeklaration 2 som SRU-filer

`bok deklaration ink2` räknar fram INK2, INK2R och INK2S ur saldobalansen och skriver filerna för
Skatteverkets filöverföring till en ny katalog:

```bash
bok deklaration ink2 --year 2026 ~/deklaration-2026 --postnr 12345 --postort Småstad \
    --kontakt "Kim Exempel" --falt 8041=X --falt 8045=X
# ger INFO.SRU, BLANKETTER.SRU och ink2-sammanstallning.md
```

- **Blanketten** följer räkenskapsårets sista dag: ett år som slutar 2026-12-31 blir `INK2-2026P4`,
  `INK2R-2026P4` och `INK2S-2026P4`. Fältförteckningen är avskriven ur Skatteverkets tabeller
  (`crates/bok-deklaration/data/ink2-2026p4.txt`); en ny period kräver en ny fil.
- **INK2R** (balans- och resultaträkning) följer [`ink2r-bas.txt`](ink2r-bas.txt), BAS
  kopplingstabell, eller kontots egen SRU-kod i kontoplanen (`#SRU` i en SIE-fil). Ett konto med
  saldo som inte hör till något fält stoppar deklarationen. Årets resultat som inte är bokfört mot
  eget kapital läggs till fritt eget kapital (2.28).
- **INK2S** börjar med årets resultat och skatten, och lägger tillbaka kostnader som inte får dras
  av och drar av skattefria intäkter enligt [`ink2s-bas.txt`](ink2s-bas.txt). Det som inte syns i
  bokföringen anges med `--falt FÄLT=BELOPP` i hela kronor, till exempel `--falt 4.14a=150000`
  (outnyttjat underskott) eller `--falt 4.6a=…` (schablonintäkt på periodiseringsfond). Kryssrutorna
  om revision och redovisningskonsult anges med `--falt 8045=X` och `--falt 8041=X`.
- **Kontroller**: balansräkningen balanserar, resultaträkningen summerar till årets resultat,
  resultatet och överskottet förs vidare till rätt fält, varje belopp ryms i fältets datatyp och
  fält som utesluter varandra är inte ifyllda samtidigt. Filerna skrivs bara när allt går igenom,
  läses tillbaka och prövas mot fältförteckningen.
- Filerna skrivs aldrig över och loggas i behandlingshistoriken med SHA-256. Utkastet syns också
  under fliken Deklaration i insynen, och inventarieregistret under fliken Inventarier.

Granska sammanställningen mot årsredovisningen innan du lämnar in. Bokis gör inte
årsredovisningen, och fält som kräver bedömning (koncernbidrag, underskott, fastigheter) fylls
bara i med `--falt`. En avsättning till periodiseringsfond bokförs med `bok bokslut periodiseringsfond`
och hamnar i deklarationen från kontona.
