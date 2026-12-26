# Nytt aktiebolag i Bokis

Det här är lätt att få fel det första året. Listan bygger på fel som har gjorts och rättats, med
källorna kontrollerade 2026-12-26. Den ersätter inte rådgivning.

## Innan du skapar bokföringen

1. **Ta fram registreringsbeviset från Bolagsverket.** Det första räkenskapsåret börjar den dag
   bolaget registreras, inte när anmälan lämnades eller aktiekapitalet sattes in. Dagen står på
   beviset ("Företagets första räkenskapsår är …").
   [Bolagsverket](https://bolagsverket.se/foretag/aktiebolag/startaaktiebolag/rakenskapsarforaktiebolag.525.html)
2. Skapa bokföringen med de datumen: `bok init --company "Exempel AB" --orgnr 559000-0005 --year 2026-03-16:2026-12-31`.
3. Blev det fel ändå: `bok ar ratta-start <dag> --orsak "…"`, före bokslutet.
   Se [användningen](anvandning.md#det-första-räkenskapsårets-början).

## Det som hände före och kring starten

- **Aktiekapitalet** sätts in före registreringen, och året har ingen tidigare period. Datera
  verifikationen på registreringsdagen och skriv insättningsdagen i beskrivningen.
- **Bolagsverkets registreringsavgift** är aldrig avdragsgill för bolaget. Bokför den på ett konto
  som inte är avdragsgillt. Regel: `bolagsbildning`.
- **Det du betalade privat för bolaget** är utlägg och blir en skuld till dig. Gå igenom privata
  kort och mejl från tiden före företagskontot *innan* du stänger perioderna. Regel: `agarens-utlagg`.
- **Abonnemang som startades privat** (molntjänster, AI-verktyg, mejl) saknar bolagets
  momsregistreringsnummer, så säljaren tar ut moms som inte får dras av. Lägg in bolagets namn och
  nummer hos säljaren före nästa köp. Regel: `omvand-betalningsskyldighet`.

## Hos myndigheterna

- **Moms en gång om året och inköp från andra EU-länder:** ett aktiebolag med EU-handel ska
  deklarera senast den 26 i andra månaden efter året. Det gäller även inköp av tjänster med omvänd
  betalningsskyldighet, till exempel från en leverantör på Irland (skatteförfarandelagen 26 kap.
  33 a §). Har Skatteverket registrerat en senare dag, anmäl ändringen på verksamt.se.
  [Skatteverket](https://www.skatteverket.se/foretag/moms/deklareramoms/narskajagdeklareramoms.4.6d02084411db6e252fe80008988.html)
- **Läs bolagets digitala brevlåda.** Beslut om preliminärskatt, moms och F-skatt kommer dit.
  Lägg in dem med `bok profil satt`, så räknar `bok pagang` ut rätt datum.
- **Eget kapital:** jämför med halva aktiekapitalet först när både kostnader och kundfakturor är
  bokförda. Med kontantmetoden saknas obetalda fakturor ända till bokslutet, och saldot kan se
  farligt lågt ut. Gränsen för kontrollbalansräkning står i aktiebolagslagen 25 kap. 13 §.

## Underlag

Ett underlag går inte att ta bort. Beskär skärmbilder och kontoutdrag så att bara dagen, mottagaren
och beloppet syns, inte privat kontonummer, saldo eller hemadress.
