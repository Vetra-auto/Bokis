# CLAUDE.md — Bokis

Svensk bokföring där en AI-agent föreslår och en människa godkänner och signerar. Allt i Rust,
SQLite som lagring, inget grafiskt program: `bok` på kommandoraden och webbsidorna i `bok-review`,
`bok-insyn` och `bok-fjarr`.

## Arbetsflöde

- Bygg: `cargo build -p bok-cli -p bok-mcp -p bok-review -p bok-fjarr`
- Testa: `cargo test -p <crate>`, en crate i taget
- Hela flödet: `scripts/e2e-ai-first.sh`, `scripts/e2e-bokslut-ink2.sh` och `scripts/e2e-checklista.sh`,
  var och en med en katalog som inte finns
- Crates, schema och granskningar: `docs/utveckling.md`

## Nyckelprinciper

- **Bara `bok-store` skriver.** Varje skrivning är en transaktion med en händelse i den hashkedjade
  behandlingshistoriken. Undantaget är `planering.db` (profil, bevakningar), som `bok-planering`
  äger: den är inte räkenskapsinformation och rör aldrig bokföringen.
- **Bokfört ändras aldrig.** Rättelser görs med en ny verifikation som pekar på den gamla. Spärrarna
  sitter i schemat (triggers), inte bara i koden.
- **Agenten föreslår, människan godkänner.** Ett godkännande kräver en signatur med nyckeln.
- **Pengar i öre** som `i64`.
- **Schemat ändras genom nya versioner.** `schema_v1.sql` och de andra som redan finns redigeras aldrig.
- **Det publika arkivet** får inte innehålla riktiga kontonummer, personuppgifter eller namn på
  maskiner. BAS-kontoplanen ingår inte.
