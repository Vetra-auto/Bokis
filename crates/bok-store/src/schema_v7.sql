-- Bokis AI-first, schemaversion 7: en verifikation stäms av en gång per
-- bokföringskonto.
--
-- I version 2 fick en verifikation matchas mot högst en bankrad. En
-- utbetalning från Stripe till banken rör två konton, till exempel 1930 och
-- 1686, och syns på två kontoutdrag. Med spärren kunde bara den ena raden
-- stämmas av mot verifikationen. Nu gäller spärren per bokföringskonto: en
-- verifikation matchas mot högst en rad på varje konto, eftersom
-- avstämningen kräver att verifikationen rör kontot med exakt radens belopp.
--
-- SQLite kan inte ta bort en UNIQUE-regel från en kolumn, så tabellen byggs
-- om med samma kolumner och rader. Spärrarna mot ändring och radering läggs
-- tillbaka oförändrade.

DROP TRIGGER bankmatchningar_ny;
DROP TRIGGER bankmatchningar_ingen_andring;
DROP TRIGGER bankmatchningar_ingen_radering;

CREATE TABLE bankmatchningar_v7 (
    id              INTEGER PRIMARY KEY,
    bankrad_id      INTEGER NOT NULL UNIQUE REFERENCES bankrader(id),
    verifikation_id INTEGER REFERENCES verifikationer(id),
    forklaring      TEXT CHECK (forklaring IS NULL OR length(trim(forklaring)) > 0),
    aktor           TEXT NOT NULL,
    tid             TEXT NOT NULL,
    handelse        INTEGER NOT NULL REFERENCES handelser(seq) DEFERRABLE INITIALLY DEFERRED,
    CHECK ((verifikation_id IS NULL) <> (forklaring IS NULL))
) STRICT;

INSERT INTO bankmatchningar_v7 (id, bankrad_id, verifikation_id, forklaring, aktor, tid, handelse)
    SELECT id, bankrad_id, verifikation_id, forklaring, aktor, tid, handelse FROM bankmatchningar;
DROP TABLE bankmatchningar;
ALTER TABLE bankmatchningar_v7 RENAME TO bankmatchningar;

CREATE INDEX bankmatchningar_verifikation ON bankmatchningar (verifikation_id);

-- Varje UNIQUE-kolumn kontrolleras, så att INSERT OR REPLACE inte kan ta bort
-- en befintlig avstämning (DELETE-triggers körs inte vid REPLACE).
CREATE TRIGGER bankmatchningar_ny BEFORE INSERT ON bankmatchningar
BEGIN
    SELECT RAISE(ABORT, 'bankmatchningar: raden finns redan och kan inte ersättas')
    WHERE EXISTS (SELECT 1 FROM bankmatchningar WHERE id = NEW.id)
       OR EXISTS (SELECT 1 FROM bankmatchningar WHERE bankrad_id = NEW.bankrad_id);
    SELECT RAISE(ABORT, 'bankmatchningar: verifikationen är redan avstämd mot en bankrad på samma konto')
    WHERE NEW.verifikation_id IS NOT NULL
      AND EXISTS (SELECT 1 FROM bankmatchningar m JOIN bankrader b ON b.id = m.bankrad_id
                  WHERE m.verifikation_id = NEW.verifikation_id
                    AND b.konto = (SELECT konto FROM bankrader WHERE id = NEW.bankrad_id));
END;
CREATE TRIGGER bankmatchningar_ingen_andring BEFORE UPDATE ON bankmatchningar
BEGIN
    SELECT RAISE(ABORT, 'bankmatchningar: en avstämning kan inte ändras');
END;
CREATE TRIGGER bankmatchningar_ingen_radering BEFORE DELETE ON bankmatchningar
BEGIN
    SELECT RAISE(ABORT, 'bankmatchningar: en avstämning kan inte raderas');
END;
