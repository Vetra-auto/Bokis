# Beslut: ingen `bokd`

Beslutat 2026-12-01. Bokis bygger inte `bokd`, den tjänst som skulle vara ensam ägare av
databasen. Regeln är att köra så enkelt som möjligt så länge kraven är uppfyllda, och kraven är
uppfyllda utan `bokd`.

## Varför den fanns i planen

Arkitekturen från 2026-11-13 räknade med en agent som körs på samma dator som databasen, till
exempel en lokal modell eller en agent med skal. En sådan agent kan öppna filen och gå förbi allt.
`bokd` skulle äga databasen under ett eget konto, så att agenten bara kunde nå den genom
tjänsten och bara lägga förslag. Den skulle också samla reglerna på ett ställe och hindra
ändringar i stället för att bara upptäcka dem.

## Varför den inte behövs

- Agenten är en molnmodell som når bokföringen genom MCP i `bok-fjarr`. Den har inget skal där
  databasen finns och kan bara läsa och lägga förslag.
- Reglerna finns redan på ett ställe: i `bok-store`, som alla delar använder, och i databasens
  triggers, som stoppar ändringar och borttagningar av det bokförda.
- Bokföringslagen och BFNAR 2013:2 kräver att räkenskapsinformationen är varaktig, att ändringar
  syns i behandlingshistoriken och att det finns kopior. De kräver inte att den bokföringsskyldige
  är tekniskt förhindrad att öppna sin egen fil. Det som skyddar:
  - din signatur med hårdvarunyckeln på varje verifikation, regel och periodstängning,
  - hashkedjan i behandlingshistoriken, tidsstämplad varje natt hos två oberoende tjänster
    (RFC 3161),
  - nattkopian, återläsningsövningen varje vecka och arkivpaketen, som kan kontrolleras utan Bokis.

Den som har skrivrätt till filen, i praktiken du och Claude Code över SSH, kan ändra i den. Det
upptäcks av `bok verifiera`: en ändrad eller borttagen post bryter kedjan mot en hash som en
tidsstämpeltjänst redan har signerat, och en verifikation utan giltig signatur underkänns.

## Vad det betyder

- Databasen ägs av kontot `bokis`, som i dag. `bok`, `bok-fjarr`, `bok-insyn`, `bok-review` och
  kopiorna öppnar den genom `bok-store`.
- Ingen socket, inget eget gränssnitt mellan delarna och ingen versionering av ett sådant.
- Signaturen görs där du och nyckeln finns, som i dag.

Beslutet prövas igen om en agent någon gång ska köras med skal på samma dator som databasen.

Två småfrågor som stod här hängde inte på `bokd`:

- `bok` fortsätter att fungera lokalt, för provböcker och för e2e-skripten.
- Skrivbordsappen, den första versionen i Tauri, togs bort 2026-12-01. Revisorn och ekonomen behöver
  bara läsa, och det gör de i webbläsaren genom insynen, med en egen länk var (`bok insyn lank`). Ett
  eget program att installera och uppdatera hos dem gav inget utöver det. SIE-exporten, som var den
  enda del `bok` använde ur appens crates, ligger nu i `bok-sie`.
