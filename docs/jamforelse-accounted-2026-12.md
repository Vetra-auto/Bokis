# Jämförelse med Accounted, december 2026

Bokis bokföringsdelar granskades 2026-12-08 mot [Accounted](https://github.com/erp-mafia/accounted)
(commit `c3e70a32`, 2026-12-07). Accounted är AGPL-3.0 och Bokis MIT, så ingen kod kopierades.
Deras regler och testfall användes som facit. Där Accounted själva verkar ha fel står det nedan.

Åtta områden gick igenom: moms, bokslut, INK2 och SRU, årsredovisningen, SIE och rapporterna,
verifikationer och perioder, banken, och vyerna i insynen. Felen under "Fel" är kontrollerade i
koden. Allt annat stämde med Accounted eller är medvetna skillnader.

## Fel

Alla tio är rättade 2026-12-08: fel 1–5 på grenen `accounted-fel` (28dc910, 09d266a, 8a4a8c5,
834055b) och fel 6–10 på grenen `accounted-fel-2` (eef92b0 med schemaversion 7, 3c0dd7f, a01a295,
487a10d, 8ecbe69).
Under arbetet med 5 hittades ett elfte fel: Bokis egen kontroll av iXBRL-filen räknade samma element
i två tupler som två olika värden, så en årsredovisning med fler än en företrädare klarade inte
kontrollen. Det är också rättat.

| # | Område | Fel | Var | Spelar roll för Vetra |
|---|---|---|---|---|
| 1 | Verifikationer | Samma verifikation kan rättas två gånger. Den andra rättelsen vänder originalet en gång till. | `ops/proposals.rs` `propose_correction`, `ops/posting.rs` | Alltid |
| 2 | Verifikationer | En rättelse av en stängd månad bokförs i dagens period, även om originalets år fortfarande är öppet. En rättelse i januari 2027 av en stängd månad i 2026 hamnar i 2027. | `ops/posting.rs` (`Placement::CurrentPeriod`) | Januari 2027 |
| 3 | Rapporter, SIE | Ingående balans räknas bara ur serie I. En rättelse av I-verifikationen (serie R) blir en rörelse under året, så `#IB`, saldobalansen och kontinuitetskontrollen visar fel ingående balans. | `bok-store/src/reports.rs` | Om ingående balans 2027 måste rättas |
| 4 | Moms | Rutorna och ruta 49 räknas i öre. Deklarationen tar hela kronor: varje ruta avrundas nedåt, och ruta 49 räknas ur de avrundade rutorna. Bokis ruta 49 kan skilja några kronor från det Skatteverket drar. | `bok-store/src/vat.rs` | Varje momsdeklaration |
| 5 | Årsredovisning | Bara ett datum för alla underskrifter, inget datum per undertecknare, och filen skrivs även utan datum. Accounted stoppar med Bolagsverkets kontroll 1214. | `bok-arsredovisning/src/html.rs`, `text.rs` | Inlämningen 2027 |
| 6 | Bank | En verifikation kan bara stämmas av mot en bankrad (`UNIQUE` i schemat). En Stripe-utbetalning finns både på Stripe-kontot och på Lunar och kan inte stämmas av på båda. | `schema_v2.sql` `bankmatchningar`, `ops/bank.rs` | Om Stripe-filer importeras |
| 7 | INK2 | En SRU-kod i kontoplanen (till exempel från en SIE-import) går före kopplingen och hoppar över valet av plus- eller minusfält. Kan ge fel fält eller en fil som vägras. | `bok-deklaration/src/ink2r.rs` | Om kontoplanen har egna SRU-koder |
| 8 | Inventarier | En avyttring efter att årets avskrivning är godkänd bokför årets avskrivning en gång till och lämnar kvar ett saldo på 1229. | `bok-inventarier/src/disposal.rs` | Vid försäljning eller utrangering |
| 9 | Bank | Ett radid i camt.053 bygger bara på `AcctSvcrRef`. En bank som numrerar om per utdrag får rader överhoppade som dubbletter. Lunar-raders id innehåller `--csv-account`, så samma fil med en annan etikett importeras två gånger. | `bok-bank/src/lib.rs` | Lunar-delen bara vid ändrad etikett |
| 10 | SIE | CP437-kodningen känner bara åtta tecken; till exempel É och æ blir `?`. | `bok-sie/src/lib.rs` | Sällan |

## Luckor

Alla luckor är byggda i december 2026 (grenarna `accounted-luckor` och `overavskrivningar`, se
`docs/anvandning.md`). Listan står kvar med vad som gjordes.

**Moms**
- ~~Ett intäkts- eller momskonto utan momskod faller tyst ur rapporten. Skatteverkets parkontroller saknas.~~
  `bok moms` varnar för konton i 3000–3699 och 2610–2649 utan momskod och gör parkontrollerna.
- ~~En momsavräkning mot 1650 eller direkt mot 1630 känns inte igen som avräkning.~~ Känns igen.
- ~~Påminnelse om periodisk sammanställning finns bara för ruta 38.~~ Också 35 och 39.
- ~~Ingen inlämnad period registreras.~~ `bok moms --deklarerad`; en ändrad deklarerad period
  varnas i `bok godkann`, `bok moms`, `bok verifiera` och insynen.

**Bokslut och deklaration**
- ~~Inget förslag flyttar 2099 till 2091.~~ `bok bokslut vinstdisposition`.
- ~~Bokslutsstegen har ingen ordning eller färdigkontroll.~~ Skatt, fond och resultat väntar på
  obeslutade förslag; ingående balans kräver att det gamla året är stängt.
- ~~Ingen påminnelse om INK2 1.4, 4.14a eller 4.6a.~~ Påminnelser i deklarationen.
- ~~Inga överavskrivningar (30-/20-regeln), vilket är frivilligt.~~ `bok bokslut overavskrivningar`.

**Årsredovisning**
- ~~Ingen varning för kontrollbalansräkning.~~ Upplysning när eget kapital är under halva aktiekapitalet.
- ~~Inga datumkontroller.~~ Underskrifter efter årets slut, stämman efter underskrifterna, intyget
  efter stämman; att året har slutat står bland upplysningarna.
- ~~Ingen kontroll att året är stängt och skatten bokförd.~~ Upplysningar, eftersom ett utkast
  skrivs under bokslutsarbetet.
- ~~Ingen not för finansiella anläggningstillgångar.~~ Not för 1300–1399.

**Bank**
- ~~En period kan stängas fast bankutdraget aldrig importerats; saldot jämförs inte med 1930.~~
  Stängningen kräver ett utdrag efter periodens slut och samma saldo, eller en avstämning med förklaring.
- ~~Lunars engelska rubriker och "Utländska belopp".~~ Känns igen.
- ~~Ingen avstämning av skattekontot.~~ Skatteverkets kontoutdrag läses mot 1630.

**SIE och rapporter**
- ~~Inget föregående år i SIE.~~ `#RAR -1`, `#IB -1`, `#UB -1` och `#RES -1`.
- ~~Ingen balans per valfritt datum.~~ `bok saldobalans --fran … --till …`.

## Vyerna

Insynen hade grundbok, huvudbok, saldobalans, resultat- och balansräkning, moms, INK2,
inventarier, behandlingshistorik och systemdokumentation. Det som saknades jämfört med Accounted
var djup. Alla fem är byggda i december 2026 (`docs/insyn.md`):

1. Bokslutsbilagor: en sida per balanskonto vid bokslutsdagen med saldo, vad det stämts av mot,
   differens och vem som signerade.
2. En sida per konto med vald period, och varje belopp i rapporterna länkat dit, med källraderna i
   `<details>`.
3. Resultat- och balansrapport per konto, för perioden och per månad, med föregående år bredvid.
4. Behandlingshistoriken uppdelad i kategorier, en sida per år, och utskriftsformat.
5. Verifikationslistor: utan underlag, rättelser, per serie och per månad.

## Där Bokis är strängare än Accounted

- Ingen radering av sista verifikationen och inga rättelser på plats.
- Signatur med hårdvarunyckel på varje verifikation och periodstängning.
- Ingående balans föreslås bara ur ett stängt år som balanserar.
- Konton i eget kapital som inte kan kopplas stoppar årsredovisningen i stället för att gissas.
- 3980 (bidrag) räknas inte som omsättning i momsen. Accounted lägger det i ruta 42, vilket ser fel ut.
