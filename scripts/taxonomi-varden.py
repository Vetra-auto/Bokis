#!/usr/bin/env python3
"""Tar ut de tillåtna värdena för årsredovisningens iXBRL ur taxonomipaketet.

Användning: python3 -I scripts/taxonomi-varden.py <uppackat taxonomipaket>
            > crates/bok-arsredovisning/data/k2-varden.txt

Paketet hämtas från https://www.taxonomier.se/taxonomier-paket-final.html
(taxonomi-paket-2026-08-31.zip) och packas upp i en egen, tom katalog.
Skriptet läser bara XML-filerna, med Pythons standardbibliotek:

- de fasta texterna i fastställelseintyget: uppräkningarna (xsd:enumeration)
  i de typer som se-comp-base 2020-12-01 begränsar elementen med, till
  exempel IntygandeOriginalInnehallType;
- värdelistorna för K2 för aktiebolag (enum:enumerationItemType): för varje
  roll i se-gaap-ext-2024-09-12-def-list.xml och
  se-k2-ab-ext-2024-09-12-def-list.xml elementet med den rollen som
  enum:linkrole i se-cd-base eller se-gen-base 2021-10-31, och rollens
  domänmedlemmar som QName.
"""

import sys
import xml.etree.ElementTree as ET
from pathlib import Path

XSD = "{http://www.w3.org/2001/XMLSchema}"
LINK = "{http://www.xbrl.org/2003/linkbase}"
XLINK = "{http://www.w3.org/1999/xlink}"
ENUM = "{http://xbrl.org/2014/extensible-enumerations}"

BASE = "xbrl.taxonomier.se/se/common/base"
COMP = f"{BASE}/se-comp-base/2020-12-01/se-comp-base-2020-12-01.xsd"
LISTS = [
    ("se-cd-base", f"{BASE}/se-cd-base/2021-10-31/se-cd-base-2021-10-31.xsd"),
    ("se-gen-base", f"{BASE}/se-gen-base/2021-10-31/se-gen-base-2021-10-31.xsd"),
]
GAAP = "xbrl.taxonomier.se/se/common/domain/gaap"
DEF_LISTS = [
    f"{GAAP}/shared/concept/se-gaap-ext/2024-09-12/se-gaap-ext-2024-09-12-def-list.xml",
    f"{GAAP}/se-k2-all-ext/ab/2024-09-12/se-k2-ab-ext-2024-09-12-def-list.xml",
]


def qname(href_id: str) -> str:
    """`se-mem-base_SprakSvenskaMember` -> `se-mem-base:SprakSvenskaMember`."""
    prefix, _, name = href_id.partition("_")
    return f"{prefix}:{name}"


def fixed_texts(root: Path) -> list[tuple[str, str]]:
    schema = ET.parse(root / COMP).getroot()
    types = {
        t.get("name"): [e.get("value") for e in t.iter(XSD + "enumeration")]
        for t in schema.iter(XSD + "complexType")
    }
    out = []
    for el in schema.iter(XSD + "element"):
        kind = (el.get("type") or "").split(":")[-1]
        for value in types.get(kind, []):
            out.append((f"se-comp-base:{el.get('name')}", value))
    return out


def enumerations(root: Path) -> list[tuple[str, str]]:
    by_role = {}
    for prefix, path in LISTS:
        schema = ET.parse(root / path).getroot()
        for el in schema.iter(XSD + "element"):
            role = el.get(ENUM + "linkrole")
            if role and el.get("type") == "enum:enumerationItemType":
                by_role.setdefault(role, []).append(f"{prefix}:{el.get('name')}")
    members = {}
    for path in DEF_LISTS:
        read_def_list(root / path, members)
    out = []
    for role, listed in members.items():
        for element in by_role.get(role, []):
            out.extend((element, member) for member in listed)
    return out


def read_def_list(path: Path, members: dict) -> None:
    """Rollens domänmedlemmar i ordning; samma roll i två filer ska ha samma."""
    links = ET.parse(path).getroot()
    for dl in links.iter(LINK + "definitionLink"):
        role = dl.get(XLINK + "role")
        locs = {
            loc.get(XLINK + "label"): loc.get(XLINK + "href").split("#")[1]
            for loc in dl.iter(LINK + "loc")
        }
        arcs = sorted(
            (float(a.get("order") or 0), qname(locs[a.get(XLINK + "to")]))
            for a in dl.iter(LINK + "definitionArc")
            if a.get(XLINK + "arcrole", "").endswith("/domain-member")
        )
        listed = [member for _, member in arcs]
        if not listed:
            continue
        if role in members and members[role] != listed:
            raise SystemExit(f"rollen {role} har olika medlemmar i två filer")
        members[role] = listed


def main() -> None:
    root = Path(sys.argv[1])
    print("# Tillåtna värden i årsredovisningens och fastställelseintygets iXBRL:")
    print("# ELEMENT;VÄRDE, ett värde per rad.")
    print("#")
    print("# Uttaget med scripts/taxonomi-varden.py ur taxonomipaketet")
    print("# taxonomi-paket-2026-08-31.zip från taxonomier.se")
    print("# (https://www.taxonomier.se/taxonomier-paket-final.html):")
    print(f"# - fasta texter: uppräkningarna i {COMP.rsplit('/', 1)[1]}")
    print("# - värdelistor (QName för domänmedlemmen): " + " och ".join(
        p.rsplit("/", 1)[1] for p in DEF_LISTS))
    print("#   med elementen ur se-cd-base och se-gen-base 2021-10-31")
    print("#")
    print("# Taxonomierna: Copyright XBRL Sweden och taxonomiägarna (Bokföringsnämnden,")
    print("# Bolagsverket, Skatteverket, SCB, Finansinspektionen); fastställelseintyget")
    print("# Copyright Bolagsverket. Original och villkor: https://www.taxonomier.se/")
    print("# (https://www.taxonomier.se/copyright.html). Listan är ett utdrag för")
    print("# kontroll, inte taxonomin själv.")
    for element, value in fixed_texts(root) + enumerations(root):
        if ";" in element or "\n" in value:
            raise SystemExit(f"oväntat tecken i {element}: {value!r}")
        print(f"{element};{value}")


if __name__ == "__main__":
    main()
