//! `bok kopia ova`: återläsningsövningen som rutin.
//!
//! Tar den senaste kopian under ett mål, läser in den i en tillfällig katalog
//! med samma kod som `bok kopia las-in` och verifierar den där: kedjan,
//! spärrarna, underlagen och tidsstämplarna. Sedan jämförs kedjans topp i
//! kopian med den levande bokföringen: händelsen ska finnas där med samma
//! hash, och kopian får inte sakna händelser som är äldre än `--hogst-timmar`
//! (24 timmar om inget annat anges). Den tillfälliga katalogen tas bort, och
//! resultatet sparas som händelsen `kopia.ovning` i den levande
//! behandlingshistoriken, godkänt eller inte. Ett underkänt resultat ger en
//! felkod, så att en systemd-timer markerar körningen som misslyckad.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Duration, Utc};

use bok_store::{Actor, DrillOutcome};

use crate::{Ctx, render, timestamp_cmd};

/// Problemen med kopians ålder: när den skapades enligt manifestet, och de
/// händelser i den levande kedjan (nummer och tid) som kom efter kopians topp.
/// Kopian får vara högst `max_hours` timmar äldre än den levande bokföringen.
pub fn freshness_problems(
    created: &str,
    later_events: &[(i64, String)],
    now: DateTime<Utc>,
    max_hours: u32,
) -> Vec<String> {
    let limit = Duration::hours(i64::from(max_hours));
    let mut problems = Vec::new();
    match DateTime::parse_from_rfc3339(created) {
        Ok(t) if now - t.with_timezone(&Utc) > limit => problems.push(format!(
            "kopian skapades {created}, mer än {max_hours} timmar sedan"
        )),
        Ok(_) => {}
        Err(e) => problems.push(format!("kopians tid {created:?} går inte att läsa: {e}")),
    }
    // Den äldsta händelsen som kopian saknar.
    let missing = later_events
        .iter()
        .filter_map(|(seq, time)| {
            DateTime::parse_from_rfc3339(time)
                .ok()
                .map(|t| (*seq, t.with_timezone(&Utc)))
        })
        .min_by_key(|(_, t)| *t);
    if let Some((seq, t)) = missing
        && now - t > limit
    {
        problems.push(format!(
            "kopian saknar händelse {seq} från {}, mer än {max_hours} timmar gammal",
            t.format("%Y-%m-%d %H:%M")
        ));
    }
    problems
}

/// Läser in och prövar kopian; fyller i `outcome` allteftersom.
fn run(
    ctx: &Ctx,
    target: &Path,
    tmp: Option<PathBuf>,
    max_hours: u32,
    cas: &[PathBuf],
    outcome: &mut DrillOutcome,
) -> Result<()> {
    let list = bok_backup::list_backups(target)?;
    let Some(backup) = list.last() else {
        bail!("inga kopior under {}", target.display());
    };
    outcome.backup = backup.display().to_string();
    println!("Övar återläsning av {}.", backup.display());
    let manifest = bok_backup::manifest(backup)?;
    outcome.created = manifest.meta.created.clone();

    let builder = {
        let mut b = tempfile::Builder::new();
        b.prefix("bok-ova-");
        b
    };
    let work = match &tmp {
        Some(dir) => builder.tempdir_in(dir),
        None => builder.tempdir(),
    }
    .context("den tillfälliga katalogen kan inte skapas")?;
    let work_path = work.path().to_path_buf();
    {
        let (restored, store, report) = crate::parts::read_back(backup, &work_path.join("bok"))?;
        render::report(&report);
        outcome.documents = restored.documents;
        for c in &report.checks {
            outcome
                .problems
                .extend(c.problems.iter().map(|p| format!("{}: {p}", c.name)));
        }

        let (n, problems) = timestamp_cmd::check_all(&store, cas)?;
        outcome.timestamps = n;
        outcome
            .problems
            .extend(problems.into_iter().map(|p| format!("tidsstämplar: {p}")));
        println!(
            "{n} tidsstämplar i kopian prövade{}.",
            if cas.is_empty() {
                " mot kedjan (inga rotcertifikat angivna)"
            } else {
                " mot kedjan och rotcertifikaten"
            }
        );

        let (seq, hash) = store.chain_head()?;
        outcome.head_seq = Some(seq);
        outcome.head_hash = Some(hash.clone());
        if manifest
            .meta
            .chain_head
            .as_deref()
            .is_some_and(|h| h != hash)
        {
            outcome.problems.push(format!(
                "kedjans topp i kopian ({}) är inte den i manifestet",
                &hash[..12]
            ));
        }

        let live = ctx.open()?;
        match live.event_hash(seq)? {
            Some(h) if h == hash => println!(
                "Kopians topp, händelse {seq} ({}…), finns med samma hash i den levande kedjan.",
                &hash[..12]
            ),
            Some(_) => outcome.problems.push(format!(
                "händelse {seq} har en annan hash i den levande kedjan än i kopian"
            )),
            None => outcome.problems.push(format!(
                "händelse {seq} i kopian finns inte i den levande kedjan"
            )),
        }
        let later: Vec<(i64, String)> = live
            .events(None)?
            .into_iter()
            .filter(|e| e.seq > seq)
            .map(|e| (e.seq, e.time))
            .collect();
        outcome.problems.extend(freshness_problems(
            &outcome.created,
            &later,
            live.now(),
            max_hours,
        ));
        // Den inlästa bokföringen stängs innan katalogen tas bort.
        drop(store);
    }
    work.close()
        .with_context(|| format!("{} kan inte tas bort", work_path.display()))?;
    if work_path.exists() {
        outcome
            .problems
            .push(format!("{} finns kvar efter övningen", work_path.display()));
    } else {
        println!("Den tillfälliga katalogen är borttagen.");
    }
    Ok(())
}

/// Kör övningen, sparar resultatet och ger fel om den inte gick igenom.
pub fn drill(
    ctx: &Ctx,
    target: &Path,
    tmp: Option<PathBuf>,
    max_hours: u32,
    ca: Vec<PathBuf>,
    scheduled: bool,
) -> Result<()> {
    let actor = if scheduled {
        Actor::system("bok-kopia-ova")
    } else {
        ctx.actor()
    };
    let cas = timestamp_cmd::ca_list(ca);
    let mut outcome = DrillOutcome::default();
    if let Err(e) = run(ctx, target, tmp, max_hours, &cas, &mut outcome) {
        outcome.problems.push(format!("{e:#}"));
    }
    let mut store = ctx.open()?;
    let seq = store.record_restore_drill(&actor, &outcome)?;
    for p in &outcome.problems {
        println!("FEL  {}", render::safe(p));
    }
    if !outcome.passed() {
        bail!(
            "återläsningsövningen gick inte igenom ({} problem); resultatet är sparat som händelse {seq}",
            outcome.problems.len()
        );
    }
    println!(
        "Återläsningsövningen gick igenom: {} underlag, {} tidsstämplar, kedjans topp {}. \
         Sparad som händelse {seq}.",
        outcome.documents,
        outcome.timestamps,
        outcome.head_seq.unwrap_or_default()
    );
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn a_fresh_copy_passes() {
        let now = at("2026-12-07T03:30:00Z");
        let later = vec![(41, "2026-12-07T02:31:00+00:00".to_string())];
        assert!(freshness_problems("2026-12-07T02:30:00Z", &later, now, 24).is_empty());
        assert!(freshness_problems("2026-12-07T02:30:00Z", &[], now, 24).is_empty());
    }

    #[test]
    fn an_old_copy_or_a_long_gap_fails() {
        let now = at("2026-12-07T03:30:00Z");
        let p = freshness_problems("2026-12-05T02:30:00Z", &[], now, 24);
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("mer än 24 timmar"), "{p:?}");
        // Kopian är ny men saknar en händelse från i förrgår.
        let later = vec![
            (40, "2026-12-05T10:00:00+00:00".to_string()),
            (41, "2026-12-07T01:00:00+00:00".to_string()),
        ];
        let p = freshness_problems("2026-12-07T02:30:00Z", &later, now, 24);
        assert_eq!(p.len(), 1);
        assert!(p[0].contains("händelse 40"), "{p:?}");
        assert_eq!(freshness_problems("i går", &[], now, 24).len(), 1);
    }
}
