//! Frappes et pistes séparées de la musique de la comp (`docs/engine/frappes-et-pistes.md`) :
//! `kinetik-cli hits` en sous-processus de priorité basse (la séparation d'un morceau occupe
//! près d'un gigaoctet), puis pistes de frappes dans la comp et pistes séparées dans les médias.

use super::State;
use kinetik_core::HitTrack;
use std::path::PathBuf;
use std::process::{Child, Stdio};

/// Analyse en cours.
#[derive(Debug)]
pub struct Job {
    child: Child,
    comp: String,
    out: PathBuf,
    stems: PathBuf,
}

/// Lance l'analyse de la musique de la comp active.
pub fn start(s: &mut State) {
    if s.hits_job.is_some() {
        return;
    }
    let Some(comp) = s.doc.comp() else { return };
    let Some(audio) = comp.audio.clone() else {
        s.set_status("Frappes : attachez d'abord une musique à la composition");
        return;
    };
    let Some(path) = s.media_path(&audio.asset) else {
        return;
    };
    let stem = path
        .file_stem()
        .map_or_else(|| "musique".into(), |s| s.to_string_lossy().into_owned());
    let dir = super::segment::mask_dir(s)
        .parent()
        .map_or_else(|| PathBuf::from("."), |d| d.join("pistes"))
        .join(&stem);
    let out = dir.join("frappes.ron");
    let spawned = super::segment::low_priority(&super::segment::cli())
        .arg("hits")
        .arg(&path)
        .arg("-o")
        .arg(&out)
        .args(["--offset", &format!("{:.6}", audio.start_in_file)])
        .arg("--stems")
        .arg(&dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        Ok(child) => {
            s.hits_job = Some(Job {
                child,
                comp: s.doc.comp_id.clone(),
                out,
                stems: dir,
            });
            s.set_status("Analyse des frappes et séparation des pistes (arrière-plan)…");
        }
        Err(e) => s.set_status(format!("Analyse impossible : {e}")),
    }
}

/// Fin de l'analyse : frappes dans la comp, pistes dans les médias.
pub fn poll(s: &mut State) {
    let Some(job) = s.hits_job.as_mut() else {
        return;
    };
    let status = match job.child.try_wait() {
        Ok(Some(st)) => st,
        Ok(None) => return,
        Err(e) => {
            s.set_status(format!("Frappes : {e}"));
            s.hits_job = None;
            return;
        }
    };
    let Some(job) = s.hits_job.take() else { return };
    let tracks: Option<Vec<HitTrack>> = status
        .success()
        .then(|| std::fs::read_to_string(&job.out).ok())
        .flatten()
        .and_then(|t| ron::from_str(&t).ok());
    let Some(tracks) = tracks else {
        s.set_status("Analyse des frappes échouée");
        return;
    };
    let summary: Vec<String> = tracks
        .iter()
        .map(|t| format!("{} {}", t.times.len(), t.kind.label().to_lowercase()))
        .collect();
    let dir = s
        .doc
        .path
        .as_ref()
        .and_then(|p| p.parent())
        .map(std::path::Path::to_owned);
    let comp_id = job.comp.clone();
    s.doc.edit_project("Détecter les frappes", |p| {
        if let Some(c) = p.comps.get_mut(&comp_id) {
            c.hits = tracks;
        }
        for name in ["batterie", "basse", "voix", "autre"] {
            let wav = job.stems.join(format!("{name}.wav"));
            if wav.is_file() {
                crate::edit::add_audio(p, &wav, dir.as_deref());
            }
        }
    });
    s.set_status(format!(
        "Frappes : {} — onKick(), onSnare()… dans les expressions ; pistes séparées dans les médias",
        summary.join(", ")
    ));
}

/// Arrête l'analyse.
pub fn cancel(s: &mut State) {
    if let Some(mut job) = s.hits_job.take() {
        let _ = job.child.kill();
        let _ = job.child.wait();
        s.set_status("Analyse des frappes annulée");
    }
}
