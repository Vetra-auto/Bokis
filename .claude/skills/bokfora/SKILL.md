---
name: bokfora
description: Bokföra i Bokis med agent – läsa underlag, föreslå verifikationer, utlägg, utländska inköp med moms, rättelser och kontroll av det första räkenskapsåret. Använd när någon vill bokföra, rätta eller fråga vad som saknas i en bokföring i Bokis.
---

# Bokföra i Bokis

Du föreslår, en människa signerar. Du bokför, stänger och rättar aldrig själv.

## Före första förslaget

1. Hämta reglerna (`hamta_regler`, eller `bok regel lista`). De signerade reglerna i bokföringen
   gäller. [`docs/regler/`](../../../docs/regler/) är förlagan; är den nyare, säg till granskaren.
2. Hämta kontoplanen. Använd bara konton som finns.
3. Är bolaget nytt: jämför räkenskapsårets början med registreringsbeviset, och gå igenom
   [`docs/nytt-aktiebolag.md`](../../../docs/nytt-aktiebolag.md).

## Varje förslag

- Läs hela underlaget, inte bara summan: köpare, säljare, land, momsnummer och valuta.
- **Säljare i utlandet:** använd `omvand-betalningsskyldighet`. Finns det moms på fakturan räknas
  momsen ändå på hela beloppet, och säljarens moms dras inte av.
- **Utländsk valuta:** använd beloppet banken drog. En valutaavgift är en bankkostnad för sig.
- **Betalt privat:** använd `agarens-utlagg`. Fråga om köpet är bolagets.
- **Stängd period:** den öppnas aldrig. Datera i en öppen period och skriv betalningsdagen i
  beskrivningen.
- **Rätta en rättelse (serie R):** när R-verifikationen vänds gäller originalet den rättade igen.
  Ange därför bara det som ska ändras jämfört med originalet, inte hela den rätta konteringen, annars
  bokförs köpet två gånger. Räkna ihop originalet, alla rättelser och förslaget per konto före
  signeringen: bankkontot ska visa det banken drog, en gång.
- Läs upp förslaget igen (`bok forslag`) och kontrollera det innan du lämnar över.

## Slå upp, gissa inte

- Läs originalkällan (lagen, Skatteverket, Bolagsverket, BFN) innan du påstår något om skatt eller
  moms. En sammanfattning i ett sökresultat räcker inte.
- Lagstadgade datum kommer från `lista_pa_gang` eller `bok pagang`, aldrig från egen räkning.
- Leta i handlingarna (registreringsbevis, beslut, brevlådan) innan du ber någon ringa en myndighet.
- Upptäcker du ett eget fel i något bokfört: säg det direkt, visa vad det påverkar och föreslå en
  rättelse i serie R.

## Signering

`bok approve 16 17 18` signerar en verifikation i taget. `agent refused operation` eller
`device not found` betyder oftast att säkerhetsnyckeln inte sitter i. Avbryts det halvvägs kan de
första vara bokförda: kör `bok forslag` och ta bara dem som är kvar.

## Skriv aldrig i repot

Arkivet är publikt. Inga riktiga kontonummer, belopp, personnamn, adresser, fakturanummer,
ärendenummer eller maskinnamn i kod, tester, dokument, regler eller commit-meddelanden. Använd
påhittade företag, som Testbolaget AB.
