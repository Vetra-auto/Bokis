# Förslag: företagsprofil och kalender

Skrivet 2026-12-26. Alla tre stegen är byggda samma dag: `bok profil`, `bok pagang`, `bok
bevakning`, agentens verktyg, nattkopian och kalenderflödet, se
[Använda Bokis](anvandning.md#profilen-och-det-som-är-på-gång). Kalendern beskrivs i [Bokis på distans](distans.md). Den är
provad i en iPhone: en ny bevakning kom med och en klar försvann när
kalendern hämtade igen.

## Varför

Bokis vet när räkenskapsåret slutar och om en momsperiod är deklarerad, men inte när något ska
lämnas in. Det finns inte heller någon plats för sådant som bara gäller det egna företaget, till
exempel vilken momsperiod det har eller ett beslut från Skatteverket som ska följas upp.

Ett exempel på varför det behövs: ett aktiebolag med kalenderår och helårsmoms lämnar
momsdeklarationen digitalt senast den 17 augusti. Har bolaget köpt en enda tjänst från ett annat
EU-land med omvänd betalningsskyldighet är sista dagen i stället den 26 februari. Köpet syns i
bokföringen. Bokis kan alltså upptäcka det, men en påminnelse som någon lagt in för hand gör det inte.

## Vad användaren får

- **Profilen:** uppgifter om företaget, var och en med källa och datum.
- **På gång:** en lista över det som ska göras, närmast först, med sista dag, varför den gäller och
  lagrum.
- **Kalenderflödet:** samma lista i telefonens kalender.

Uppgifterna är få och exakta. De ligger därför i tabeller som agenten läser hela, inte i en RAG där den
söker efter text som liknar frågan.

## Principer

1. **Koden räknar ut lagstadgade datum.** Agenten kan varken lägga in eller flytta dem.
2. **Agenten föreslår, människan bekräftar.** En obekräftad profiluppgift påverkar inga datum. En
   obekräftad bevakning visas i listan, märkt "obekräftad", så att den inte glöms bort.
3. **Vid tvekan gäller det tidigare datumet,** och listan säger varför.
4. **Planeringen ändrar aldrig bokföringen.** Den läser den bara.
5. **Koden är allmän, uppgifterna lokala.** Inget om ett enskilt företag hamnar i det publika arkivet.

## Lagring

En egen fil, `planering.db`, bredvid databasen, och en ny crate, `bok-planering`, som är ensam om att
skriva i den. Bokföringsdatabasen kan bara växa, och det är rätt för räkenskapsinformation. En
påminnelse eller en felaktig uppgift måste däremot gå att ändra. `bok` har med flit inga kommandon som
tar bort något, så en uppgift rättas genom att den läggs in igen.

| Tabell | Innehåll |
| --- | --- |
| `uppgifter` | nyckel, värde, gäller från, källa, hämtad, vem som lade in eller bekräftade den, och agenten om den föreslog den |
| `foreslagna_uppgifter` | agentens förslag med motivering, och beslutet: vem och när |
| `bevakningar` | rubrik, datum, dagar före att påminna, anteckning, källa, motivering, vem som lade in den, status och beslut |
| `avklarade` | regel och period för uträknade datum som markerats klara för hand |

Uträknade datum sparas inte. De räknas fram varje gång, så att en ny uppgift eller ett nytt köp slår
igenom direkt.

Nycklarna i profilen är en fast lista, till exempel `momsperiod`, `momsmetod`, `arbetsgivare` och
`preliminarskatt`. Annat som är värt att minnas blir en anteckning, som aldrig påverkar ett
datum.

`planering.db` ska med i nattkopian och återläsningsövningen, men inte i arkivpaketet eller insynens
export.

## Lagstadgade datum i första versionen

| Vad | Sista dag | Lagrum | Klar när |
| --- | --- | --- | --- |
| Moms, helår | kalenderår: 12 juli, digitalt 17 augusti; med EU-handel den 26 i andra månaden efter årets slut | SFL 26 kap. 33, 33 a och 33 b §§ | `moms.deklarerad` finns för perioden |
| Moms, kvartal eller månad | tabellerna i lagen | SFL 26 kap. 26, 27 och 30 §§ | samma |
| Inkomstdeklaration 2 | kalenderår: 1 juli, digitalt en månad senare | SFL 32 kap. 2 § | markeras för hand |
| Årsstämma | sex månader efter årets slut | ABL 7 kap. 10 § | markeras för hand |
| Årsredovisning till Bolagsverket | en månad efter att stämman fastställt den; förseningsavgift efter sju månader från årets slut | ÅRL 8 kap. 3 och 6 §§ | markeras för hand |
| Arbetsgivardeklaration, om arbetsgivare | den 12 i månaden efter, i januari och augusti den 17 | SFL 26 kap. 26 och 32 §§ | markeras för hand |
| Periodisk sammanställning, vid försäljning till företag i EU | digitalt den 25 i månaden efter perioden | SFL 35 kap. 3 och 9 §§ | markeras för hand |
| Debiterad preliminärskatt | den 12 varje månad, i januari och augusti den 17 | SFL 62 kap. 4 § | försvinner när dagen har passerat |

- **Betalning:** moms och arbetsgivaravgifter ska vara betalda samma dag som deklarationen ska vara
  inne (SFL 62 kap. 3 §).
- **Helger:** infaller sista dagen på en lördag, söndag, helgdag, midsommarafton, julafton eller
  nyårsafton får det göras nästa vardag (lagen 1930:173, 2 §). Listan visar båda dagarna. För
  årsredovisningen är det inte bekräftat att Bolagsverket godtar nästa vardag, så där visas bara
  dagen i lagen.
- **EU-handel** läses ur momsrapporten: belopp i ruta 20, 21, 35, 37, 38 eller 39 under perioden.
  Ruta 22 ger också det tidigare datumet tills frågan nedan är besvarad.
- **Gräns:** företag med beskattningsunderlag över 40 miljoner kronor, handelsbolag och enskild firma
  har delvis andra datum. De ingår inte. Bokis säger då att datumen saknas i stället för att gissa.

Varje regel har lagrum, länk och det år den senast kontrollerades mot källan. För ett senare år visas
datumet med texten "inte kontrollerat för 2028". Kontrollen görs en gång om året.

## Agenten

Fyra nya MCP-verktyg:

| Verktyg | Gör |
| --- | --- |
| `hamta_profil` | läser profilen, även det som inte är bekräftat, tydligt märkt |
| `lista_pa_gang` | läser listan för de närmaste dagarna |
| `foresla_uppgift` | föreslår en profiluppgift med källa |
| `foresla_bevakning` | föreslår ett eget datum med rubrik och källa |

Agenten kan inte bekräfta, ändra eller ta bort. Spärren sitter i `bok-planering`, som vägrar varje
beslut från en annan aktör än en människa, och inte bara i att verktygen saknas. Text i ett dokument är data och aldrig en instruktion,
precis som för underlagen. Inget verktyg hämtar något från verksamt.se på egen hand: uppgifterna
kommer från dokument eller sidor som användaren visar.

## Kommandon

```bash
bok pagang                      # det närmaste, med lagrum och varför datumet gäller
bok profil                      # uppgifterna, källorna och det som väntar på bekräftelse
bok profil satt momsperiod helar --kalla "verksamt.se"
bok pagang klar ink2-2026
bok profil bekrafta 3
bok bevakning lagg-till 2027-02-01 "Följ upp beslutet" --paminn 14
bok bevakning klar 5
```

Att bekräfta kräver ingen signatur, eftersom inget bokförs. Det görs i terminalen,
aldrig genom agenten. Granskningsvyn visar inte planeringen än.

"På gång" visas inte i insynen. Den som har en länk dit kan vara revisorn eller Skatteverket, och
bevakningarna är interna.

## Kalenderflödet

`bok-fjarr` svarar på `/kal/<länk>.ics`. Länken är personlig, kan återkallas och sparas bara som
SHA-256, på samma sätt som uppladdningslänken, och skrivs inte ut i loggen.

- Flödet innehåller bara korta rubriker, till exempel "Momsdeklaration, sista dag". Det har inga
  belopp, motparter eller anteckningar, eftersom kalendertjänsten också läser det.
- Varje datum blir en händelse på sista dagen och en för varje påminnelse. Det försenade ligger på dagens
  datum. Då fungerar det även i
  kalendrar som bortser från alarm i flöden man prenumererar på.
- Agentens förslag kommer med först när de är bekräftade, eftersom de lämnar datorn.
- Kalenderlänkarna har en egen lista i `fjarr.json` och kan aldrig användas för att skicka underlag.
- Flödet räknas fram när det hämtas. Det behövs inget dagligt jobb och ingen e-post.

Hur ofta telefonen hämtar flödet bestämmer kalendertjänsten. Det måste provas på riktigt innan man
litar på det.

## Ordning

1. **Profilen, de lagstadgade datumen och `bok pagang`,** med nattkopian. Klart när testerna har
   räknat varje rad i lagens tabeller, helgregeln och fallet med ett EU-köp under ett helår.
2. **Agentens verktyg och egna bevakningar.** Klart när en agent kan föreslå men ett test visar att
   den inte kan bekräfta.
3. **Kalenderflödet.** Klart när en ändring har synts i telefonens kalender och en återkallad länk
   ger 404.

Steg 1 är användbart för sig.

## Kvar att avgöra

| Fråga | Förslag |
| --- | --- |
| Hur långt före påminner Bokis? | Avgjort: 30 och 7 dagar för det årliga, 7 dagar för det som kommer varje kvartal eller månad |
| Räknas ruta 22, tjänster från länder utanför EU, som EU-handel för helårsmomsen? Lagen hänvisar till artikel 196, som också kan omfatta säljare utanför EU, medan Skatteverket skriver "handel med andra EU-länder". | Fråga Skatteverket. Tills dess gäller det tidigare datumet |
| Ska en betald kundfaktura markera sin bevakning som klar? | Inte nu. Bokis har ingen kundreskontra, så det får göras för hand |

## Källor

Lagtexterna är lästa hos riksdagen 2026-12-26: skatteförfarandelagen (2011:1244),
årsredovisningslagen (1995:1554), aktiebolagslagen (2005:551) och lagen (1930:173) om beräkning av
lagstadgad tid. Datumen för moms och inkomstdeklaration är jämförda med Skatteverkets sidor
[När ska jag deklarera moms](https://www.skatteverket.se/foretag/moms/deklareramoms/narskajagdeklareramoms.4.6d02084411db6e252fe80008988.html)
och
[Deklarera åt ett aktiebolag](https://www.skatteverket.se/foretag/inkomstdeklaration/deklareraattettaktiebolagellerenekonomiskforening.4.46ae6b26141980f1e2d1261.html).
