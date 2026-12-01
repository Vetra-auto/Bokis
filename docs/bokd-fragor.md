# `bokd` som ensam ägare av databasen: öppna frågor

Steg 6 i planen är en tjänst, `bokd`, som är den enda processen som öppnar `bokis.db`. Allt
annat (kommandoraden `bok`, agentservern `bok-mcp`, `bok-fjarr`, insynen, granskningsvyn och
kopiorna) ska då gå genom den. I dag öppnar alla dessa filen själva. Spärrarna i schemat och
hashkedjan skyddar det bokförda, men den som kan skriva i filen kan också ta bort spärrarna.
`bokd` är inte byggd, eftersom frågorna nedan behöver ett beslut först. Tidsstämplarna (RFC 3161)
är byggda för sig och fungerar utan `bokd`.

## 1. Vem får öppna filen

- Ska databasen och underlagsarkivet ägas av ett eget systemkonto (till exempel `bokd`) med
  behörigheten 0600, så att inget annat konto kan skriva förbi spärrarna?
- Hur får nattkopian, USB-kopian på pve och arkivpaketen läsa? Genom `bokd` (som gör
  `VACUUM INTO` själv) eller med en egen läsrättighet?
- Ska det finnas en nödväg om `bokd` inte startar: direkt åtkomst för en människa med nyckeln, och
  hur loggas den?

## 2. Hur pratar klienterna med `bokd`

- En Unix-socket där `bokd` vet vem som ringer (avsändarens konto via `SO_PEERCRED`), eller HTTP
  på 127.0.0.1 med nycklar?
- Ska `bok-fjarr` och `bok-insyn` fortsätta som egna processer som pratar med `bokd`, eller bli
  delar av den?
- Hur versioneras gränssnittet, så att en ny `bok` och en gammal `bokd` (eller tvärtom) säger ifrån
  i stället för att göra fel?

## 3. Roller och signaturer

- Hur knyts ett anrop till en roll: granskare (bokför med nyckeln), agent (bara förslag), insyn
  (bara läsa), system (kopior och tidsstämplar)? Per konto i operativsystemet, per nyckel, eller
  per anslutning i `bok-fjarr`?
- Signaturen görs i dag där människan och YubiKeyn finns (`ssh-keygen -Y sign`, med vidarebefordrad
  agent över SSH). Ska det förbli så, med `bokd` som bara verifierar? `bokd` ska aldrig ha en nyckel
  som kan bokföra.

## 4. Läsning, loggning och prestanda

- Ska läsningar också gå genom `bokd`, eller räcker en skrivskyddad anslutning för insynen och
  granskningsvyn?
- Ska läsningar loggas i behandlingshistoriken (i dag loggas bara inloggningar i insynen och
  exporter), eller i en egen åtkomstlogg?

## 5. Drift

- Klockan: ska `bokd` vara den enda som sätter tid på händelser, och ska den vägra skriva när
  klockan inte är synkroniserad?
- Ska `bokd` själv tidsstämpla kedjan (till exempel varje natt efter kopian), och mot vilken
  tidsstämpeltjänst (se Tidsstämplar i `docs/anvandning.md`)?
- Migreringar: ska `bokd` köra dem vid start, eller ska de köras för sig med kopia först, som nu?
- En `bokd` per bokföring, eller en som kan ha flera företag?
- Var körs den: i containern på pve som nu, eller på en egen dator (Raspberry Pi), och ska den
  startas av systemd med socketaktivering?

## 6. Vad som händer med det befintliga

- Skrivbordsappen (`bokforing-tauri` och de gamla crates:en) används inte i AI-first-flödet. Ska
  den tas bort, eller anpassas till `bokd`?
- Ska `bok` utan `bokd` fortsätta fungera för en lokal bokföring på en enskild dator (till exempel
  för provböcker och e2e-skripten)?
