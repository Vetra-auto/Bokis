//! Kontroll av en iXBRL-fil utan nät.
//!
//! Bolagsverket validerar filen vid inlämningen. Det som går att pröva här,
//! utan taxonomins scheman och utan någon tjänst:
//!
//! - att filen är välformad XML och hänvisar till rätt taxonomi,
//! - att markeringen håller sig till XHTML 1.1, som inline-XBRL bygger på: inga
//!   HTML5-element som `section` och inga tomma `class` (Arelle underkänner båda),
//! - att varje tagg finns i elementlistan (`data/k2-element.txt`), inte är
//!   abstrakt och är numerisk när den taggas som belopp,
//! - att kontexten finns och har rätt periodtyp, och att belopp har en enhet
//!   (kronor för belopp i pengar),
//! - att fasta texter och värdelistor har ett av taxonomins tillåtna värden
//!   (`data/k2-varden.txt`), och att en domänmedlems prefix är deklarerat,
//! - att samma begrepp i samma kontext har samma värde överallt,
//! - och, för årsredovisningen, att balansräkningen balanserar, att årets
//!   resultat är detsamma i resultat- och balansräkningen och att
//!   resultaträkningens poster summerar till årets resultat.

use std::collections::{HashMap, HashSet};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::concepts;
use crate::layout::INCOME_STATEMENT;
use crate::taxonomy::{ENUMERATION_TYPE, PeriodType, Taxonomy};

/// Resultatet av kontrollen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IxbrlReport {
    /// Antal taggade fakta.
    pub facts: usize,
    /// Faktavärden för belopp och tal, per begrepp och kontext.
    pub values: HashMap<(String, String), f64>,
    /// Det som är fel.
    pub problems: Vec<String>,
}

impl IxbrlReport {
    /// Sant om inget är fel.
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }

    /// Faktavärdet för ett begrepp i en kontext.
    pub fn value(&self, name: &str, ctx: &str) -> Option<f64> {
        self.values
            .get(&(name.to_string(), ctx.to_string()))
            .copied()
    }
}

#[derive(Debug, Default)]
struct Fact {
    tag: String,
    name: String,
    context: String,
    unit: Option<String>,
    sign: bool,
    scale: i32,
    format: String,
    text: String,
    /// Platsen i en tuple. Varje tuple är ett eget sammanhang, så samma
    /// element i två tupler (två företrädare) är inte två olika värden.
    in_tuple: bool,
}

fn attr(e: &BytesStart<'_>, key: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == key.as_bytes())
        .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
}

/// Tolkar ett tal enligt `ixt:numspacecomma` eller `ixt:numcomma`.
fn parse_number(text: &str, format: &str) -> Option<f64> {
    let t = text.trim();
    let cleaned: String = match format {
        "ixt:numspacecomma" => t.chars().filter(|c| *c != ' ' && *c != '\u{a0}').collect(),
        "ixt:numcomma" => t.to_string(),
        "" => t.to_string(),
        _ => return None,
    };
    if !cleaned.chars().all(|c| c.is_ascii_digit() || c == ',') || cleaned.is_empty() {
        return None;
    }
    cleaned.replace(',', ".").parse().ok()
}

/// Kontrollerar en iXBRL-fil mot elementlistan. `schema` är den
/// ingångspunkt filen ska hänvisa till.
/// Element som finns i HTML5 men inte i XHTML 1.1. Inline-XBRL 1.1 validerar
/// mot XHTML 1.1, så de underkänns av en fullständig validerare som Arelle.
const HTML5_ONLY: &[&str] = &[
    "section",
    "article",
    "aside",
    "header",
    "footer",
    "nav",
    "main",
    "figure",
    "figcaption",
    "mark",
    "time",
    "details",
    "summary",
    "template",
    "output",
    "data",
];

pub fn check(xhtml: &str, schema: &str, taxonomy: &Taxonomy) -> IxbrlReport {
    let mut report = IxbrlReport::default();
    let mut problems = Vec::new();
    let mut contexts: HashMap<String, PeriodType> = HashMap::new();
    let mut units: HashSet<String> = HashSet::new();
    let mut facts: Vec<Fact> = Vec::new();
    let mut open: Vec<Fact> = Vec::new();
    let mut tuples = Vec::new();
    let mut schema_refs = Vec::new();
    let mut current_context: Option<String> = None;
    let mut prefixes: HashSet<String> = HashSet::new();

    let mut reader = Reader::from_str(xhtml);
    loop {
        let event = match reader.read_event() {
            Ok(e) => e,
            Err(e) => {
                problems.push(format!("filen är inte välformad XML: {e}"));
                break;
            }
        };
        match event {
            Event::Eof => break,
            Event::Start(ref e) | Event::Empty(ref e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let empty = matches!(event, Event::Empty(_));
                if HTML5_ONLY.contains(&name.as_str()) {
                    problems.push(format!(
                        "<{name}> finns inte i XHTML 1.1, som inline-XBRL kräver"
                    ));
                }
                for a in e.attributes().flatten() {
                    if let Some(p) = a.key.as_ref().strip_prefix(b"xmlns:") {
                        prefixes.insert(String::from_utf8_lossy(p).into_owned());
                    }
                    if a.key.as_ref() == b"class" && a.value.is_empty() {
                        problems.push(format!(
                            "<{name}> har ett tomt class, som XHTML 1.1 inte tillåter"
                        ));
                    }
                }
                match name.as_str() {
                    "link:schemaRef" => schema_refs.push(attr(e, "xlink:href").unwrap_or_default()),
                    "xbrli:context" => current_context = attr(e, "id"),
                    "xbrli:instant" => {
                        if let Some(id) = &current_context {
                            contexts.insert(id.clone(), PeriodType::Instant);
                        }
                    }
                    "xbrli:startDate" => {
                        if let Some(id) = &current_context {
                            contexts.insert(id.clone(), PeriodType::Duration);
                        }
                    }
                    "xbrli:unit" => {
                        if let Some(id) = attr(e, "id") {
                            units.insert(id);
                        }
                    }
                    "ix:tuple" => tuples.push(attr(e, "name").unwrap_or_default()),
                    "ix:nonFraction" | "ix:nonNumeric" => {
                        let fact = Fact {
                            tag: name.clone(),
                            name: attr(e, "name").unwrap_or_default(),
                            context: attr(e, "contextRef").unwrap_or_default(),
                            unit: attr(e, "unitRef"),
                            sign: attr(e, "sign").as_deref() == Some("-"),
                            scale: attr(e, "scale").and_then(|s| s.parse().ok()).unwrap_or(0),
                            format: attr(e, "format").unwrap_or_default(),
                            text: String::new(),
                            in_tuple: attr(e, "order").is_some(),
                        };
                        if empty {
                            facts.push(fact);
                        } else {
                            open.push(fact);
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                if let Ok(s) = t.unescape() {
                    for f in &mut open {
                        f.text.push_str(&s);
                    }
                }
            }
            Event::End(e) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                if (name == "ix:nonFraction" || name == "ix:nonNumeric")
                    && let Some(f) = open.pop()
                {
                    facts.push(f);
                }
                if name == "xbrli:context" {
                    current_context = None;
                }
            }
            _ => {}
        }
    }

    if schema_refs != [schema] {
        problems.push(format!(
            "filen hänvisar till {schema_refs:?}, inte till {schema}"
        ));
    }
    for name in &tuples {
        match taxonomy.get(name) {
            Some(e) if e.is_tuple => {}
            _ => problems.push(format!("{name} är ingen tuple i taxonomin")),
        }
    }
    let mut values: HashMap<(String, String), f64> = HashMap::new();
    let mut texts: HashMap<(String, String), String> = HashMap::new();
    for f in &facts {
        let Some(el) = taxonomy.get(&f.name) else {
            problems.push(format!("{} finns inte i elementlistan", f.name));
            continue;
        };
        if el.is_abstract || el.is_tuple {
            problems.push(format!(
                "{} är abstrakt eller en tuple och kan inte taggas",
                f.name
            ));
        }
        let numeric = f.tag == "ix:nonFraction";
        if numeric != el.is_numeric() {
            problems.push(format!(
                "{} taggas som {}, men datatypen är {}",
                f.name, f.tag, el.data_type
            ));
        }
        match contexts.get(&f.context) {
            None => problems.push(format!("{}: kontexten {:?} finns inte", f.name, f.context)),
            Some(p) if Some(*p) != el.period => problems.push(format!(
                "{}: kontexten {} har fel periodtyp för begreppet",
                f.name, f.context
            )),
            Some(_) => {}
        }
        let key = (f.name.clone(), f.context.clone());
        if numeric {
            match &f.unit {
                Some(u) if units.contains(u) => {
                    if el.data_type == "xbrli:monetaryItemType" && u != "SEK" {
                        problems.push(format!("{}: ett belopp ska ha enheten SEK", f.name));
                    }
                }
                _ => problems.push(format!("{}: enheten {:?} finns inte", f.name, f.unit)),
            }
            let Some(n) = parse_number(&f.text, &f.format) else {
                problems.push(format!(
                    "{}: {:?} går inte att läsa som tal",
                    f.name, f.text
                ));
                continue;
            };
            let value = n * 10f64.powi(f.scale) * if f.sign { -1.0 } else { 1.0 };
            if let Some(old) = values.insert(key.clone(), value)
                && (old - value).abs() > 1e-9
            {
                problems.push(format!(
                    "{} i {}: två olika värden, {old} och {value}",
                    f.name, f.context
                ));
            }
        } else {
            let text = f.text.split_whitespace().collect::<Vec<_>>().join(" ");
            let restricted =
                el.data_type == ENUMERATION_TYPE || el.data_type.starts_with("se-comp-base:");
            match taxonomy.allowed_values(&f.name) {
                Some(_) if !taxonomy.allows(&f.name, &text) => problems.push(format!(
                    "{}: {text:?} är inte ett av taxonomins tillåtna värden",
                    f.name
                )),
                None if restricted => problems.push(format!(
                    "{}: taxonomins tillåtna värden saknas i data/k2-varden.txt",
                    f.name
                )),
                _ => {}
            }
            if el.data_type == ENUMERATION_TYPE
                && !text
                    .split_once(':')
                    .is_some_and(|(p, _)| prefixes.contains(p))
            {
                problems.push(format!(
                    "{}: prefixet i {text:?} är inte deklarerat i filen",
                    f.name
                ));
            }
            if !f.in_tuple
                && let Some(old) = texts.insert(key, text.clone())
                && old != text
            {
                problems.push(format!("{} i {}: två olika texter", f.name, f.context));
            }
        }
    }
    report.facts = facts.len() + tuples.len();
    report.values = values;
    report.problems = problems;
    report
}

/// Kontrollerar årsredovisningens summor i en kontrollerad fil: att
/// balansräkningen balanserar, att årets resultat är detsamma i båda
/// räkningarna och att resultaträkningens poster summerar till det.
pub fn check_sums(report: &mut IxbrlReport, taxonomy: &Taxonomy) {
    let v = |n: &str, c: &str| report.value(n, c);
    let mut problems = Vec::new();
    let near = |a: f64, b: f64| (a - b).abs() < 0.5;
    match (
        v("se-gen-base:Tillgangar", "balans0"),
        v("se-gen-base:EgetKapitalSkulder", "balans0"),
    ) {
        (Some(a), Some(b)) if near(a, b) => {}
        (a, b) => problems.push(format!("balansräkningen balanserar inte: {a:?} mot {b:?}")),
    }
    let result = v("se-gen-base:AretsResultat", "period0");
    match (result, v("se-gen-base:AretsResultatEgetKapital", "balans0")) {
        (Some(a), Some(b)) if near(a, b) => {}
        (a, b) => problems.push(format!(
            "årets resultat skiljer sig mellan räkningarna: {a:?} mot {b:?}"
        )),
    }
    let sum: f64 = INCOME_STATEMENT
        .iter()
        .flat_map(|g| g.posts.iter())
        .filter_map(|(title, _)| concepts::income(title))
        .filter_map(|c| {
            let value = v(c.name, "period0")?;
            let credit = taxonomy.get(c.name).is_some_and(|e| e.balance == "credit");
            Some(if credit { value } else { -value })
        })
        .sum();
    if !result.is_some_and(|r| near(r, sum)) {
        problems.push(format!(
            "resultaträkningens poster summerar till {sum}, årets resultat är {result:?}"
        ));
    }
    report.problems.extend(problems);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn numbers_by_format() {
        assert_eq!(parse_number("25 000", "ixt:numspacecomma"), Some(25_000.0));
        assert_eq!(parse_number("1,5", "ixt:numcomma"), Some(1.5));
        assert_eq!(parse_number("12 3a", "ixt:numspacecomma"), None);
        assert_eq!(parse_number("1", "ixt:okand"), None);
    }

    #[test]
    fn html5_elements_and_empty_classes_are_found() {
        let t = Taxonomy::bundled();
        let r = check(
            "<html><body><section><table><tr class=\"\"><td>1</td></tr></table></section></body></html>",
            "s",
            &t,
        );
        let all = r.problems.join("\n");
        assert!(all.contains("<section> finns inte i XHTML 1.1"), "{all}");
        assert!(all.contains("<tr> har ett tomt class"), "{all}");
        let ok = check(
            "<html><body><div class=\"del\"><table><tr><td>1</td></tr></table></div></body></html>",
            "s",
            &t,
        );
        assert!(
            !ok.problems.iter().any(|p| p.contains("XHTML 1.1")),
            "{:?}",
            ok.problems
        );
    }

    #[test]
    fn broken_files_and_unknown_tags_are_found() {
        let t = Taxonomy::bundled();
        let bad = check("<html><body><p>", "x", &t);
        assert!(
            bad.problems
                .iter()
                .any(|p| p.contains("välformad") || p.contains("hänvisar"))
        );
        let unknown = "<html xmlns:ix=\"x\" xmlns:link=\"l\" xmlns:xlink=\"k\" xmlns:xbrli=\"b\">\
            <link:schemaRef xlink:href=\"s\"/>\
            <xbrli:context id=\"p\"><xbrli:startDate>2026-01-01</xbrli:startDate></xbrli:context>\
            <ix:nonNumeric name=\"se-gen-base:Finns\" contextRef=\"p\">x</ix:nonNumeric>\
            <ix:nonNumeric name=\"se-gen-base:ResultatrakningKostnadsslagsindeladAbstract\" contextRef=\"p\">x</ix:nonNumeric>\
            <ix:nonFraction name=\"se-gen-base:Tillgangar\" contextRef=\"p\" unitRef=\"SEK\">1</ix:nonFraction>\
            </html>";
        let r = check(unknown, "s", &t);
        let all = r.problems.join("\n");
        assert!(all.contains("se-gen-base:Finns finns inte"), "{all}");
        assert!(all.contains("abstrakt"), "{all}");
        assert!(all.contains("fel periodtyp"), "{all}");
        assert!(all.contains("enheten"), "{all}");
    }

    #[test]
    fn values_outside_the_taxonomys_lists_are_found() {
        let t = Taxonomy::bundled();
        let doc = |sprak: &str, intyg: &str| {
            format!(
                "<html xmlns:ix=\"x\" xmlns:link=\"l\" xmlns:xlink=\"k\" xmlns:xbrli=\"b\" \
                 xmlns:se-mem-base=\"m\"><link:schemaRef xlink:href=\"s\"/>\
                 <xbrli:context id=\"p\"><xbrli:startDate>2026-01-01</xbrli:startDate></xbrli:context>\
                 <xbrli:context id=\"i\"><xbrli:instant>2026-12-31</xbrli:instant></xbrli:context>\
                 <ix:nonNumeric name=\"se-cd-base:SprakHandlingUpprattadList\" contextRef=\"p\">{sprak}</ix:nonNumeric>\
                 <ix:nonNumeric name=\"se-comp-base:IntygandeOriginalInnehall\" contextRef=\"i\">{intyg}</ix:nonNumeric>\
                 </html>"
            )
        };
        let right = doc(
            "se-mem-base:SprakSvenskaMember",
            &crate::html::ORIGINAL_CONTENT.replace(' ', "\n "),
        );
        let r = check(&right, "s", &t);
        assert!(r.is_ok(), "{:#?}", r.problems);
        let wrong = doc(
            "se-mem-base:SprakEngelskaMember",
            "Jag intygar att innehållet överensstämmer med originalen.",
        );
        let all = check(&wrong, "s", &t).problems.join("\n");
        assert!(
            all.contains("SprakHandlingUpprattadList: \"se-mem-base:SprakEngelskaMember\" är inte"),
            "{all}"
        );
        assert!(
            all.contains("IntygandeOriginalInnehall: \"Jag intygar att innehållet överensstämmer"),
            "{all}"
        );
        let undeclared = doc("se-x:SprakSvenskaMember", crate::html::ORIGINAL_CONTENT);
        let all = check(&undeclared, "s", &t).problems.join("\n");
        assert!(all.contains("prefixet"), "{all}");
    }
}
