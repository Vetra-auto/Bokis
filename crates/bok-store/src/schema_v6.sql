-- Bokis AI-first, schemaversion 6: en verifikation rättas en gång.
--
-- En rättelse i serie R vänder alla originalets rader. En andra rättelse av
-- samma original skulle vända dem en gång till, så att originalet räknas med
-- omvänt tecken. Är rättelsen själv fel rättas den, och kedjan växer från
-- den senaste länken. Spärren sitter här så att den gäller hur raden än
-- skrivs, inte bara i `bok-store`.

CREATE TRIGGER rattelser_en_gang BEFORE INSERT ON rattelser
BEGIN
    SELECT RAISE(ABORT, 'rattelser: originalet är redan rättat; rätta rättelsen i stället')
    WHERE EXISTS (SELECT 1 FROM rattelser WHERE original_id = NEW.original_id);
END;
