//! Document ouvert : projet, fichier, composition active, historique, sélection, sauvegarde
//! automatique.

use crate::history::History;
use crate::props::PropId;
use kinetik_core::{Color, Composition, FrameRate, Project};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Keyframe sélectionnée : calque (indice), propriété, indice de la keyframe.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct KeyRef {
    pub layer: usize,
    pub prop: PropId,
    pub key: usize,
}

/// Sélection courante.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub layers: BTreeSet<usize>,
    pub keys: BTreeSet<KeyRef>,
    /// Propriété mise en avant (graph editor, panneau Propriétés).
    pub prop: Option<(usize, PropId)>,
}

impl Selection {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Sélectionne un seul calque.
    pub fn only_layer(&mut self, i: usize) {
        self.layers.clear();
        self.layers.insert(i);
        self.keys.clear();
    }

    /// Premier calque sélectionné.
    pub fn first_layer(&self) -> Option<usize> {
        self.layers.iter().next().copied()
    }
}

/// Document de l'application.
#[derive(Debug)]
pub struct Document {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub comp_id: String,
    pub history: History,
    pub selection: Selection,
    /// Incrémenté à chaque modification : clé du cache d'images.
    pub revision: u64,
    saved_revision: u64,
    /// Médias relocalisés à l'ouverture (identifiants).
    pub relinked: Vec<String>,
}

/// Composition par défaut : 1080p, 30 img/s, 10 s, fond clair du guide de style.
pub fn default_comp() -> Composition {
    let mut c = Composition::new("Comp 1", (1920, 1080), FrameRate::FPS_30, 10.0);
    c.bg = Color::from_srgb8(0xEF, 0xEE, 0xF1, 255);
    c
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Project::new().with_comp("main", default_comp()), None)
    }
}

impl Document {
    pub fn new(project: Project, path: Option<PathBuf>) -> Self {
        // La comp principale si elle existe (les précomps « fin », « ligne-1 »… viennent avant
        // dans l'ordre alphabétique).
        let comp_id = if project.comps.contains_key("main") {
            "main".into()
        } else {
            project
                .comps
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "main".into())
        };
        Self {
            project,
            path,
            comp_id,
            history: History::default(),
            selection: Selection::default(),
            revision: 0,
            saved_revision: 0,
            relinked: Vec::new(),
        }
    }

    /// Ouvre un projet ; ses médias introuvables sont cherchés (nom de fichier, empreinte
    /// SHA-256) dans les dossiers usuels, cf. [`Document::relinked`].
    pub fn open(path: &Path) -> Result<Self, kinetik_io::IoError> {
        let mut project = kinetik_io::load_project(path)?;
        let dir = path.parent();
        let relinked =
            kinetik_io::media::relink(&mut project, dir, &kinetik_io::media::default_roots(dir));
        let mut doc = Self::new(project, Some(path.to_owned()));
        doc.relinked = relinked.into_iter().map(|(id, _)| id).collect();
        if !doc.relinked.is_empty() {
            // Chemins mis à jour : à enregistrer.
            doc.revision = 1;
        }
        Ok(doc)
    }

    /// Enregistre sous `path` (ou le chemin courant).
    pub fn save(&mut self, path: Option<&Path>) -> Result<(), String> {
        let path = path
            .map(Path::to_owned)
            .or_else(|| self.path.clone())
            .ok_or("aucun chemin d'enregistrement")?;
        // Empreintes des nouveaux médias (une fois) : relocalisation à la prochaine ouverture.
        kinetik_io::media::fill_hashes(&mut self.project, path.parent());
        kinetik_io::save_project(&path, &self.project).map_err(|e| e.to_string())?;
        self.path = Some(path);
        self.saved_revision = self.revision;
        Ok(())
    }

    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    /// Nom affiché (titre de fenêtre).
    pub fn title(&self) -> String {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| "Sans titre".into(), |n| n.to_string_lossy().into_owned());
        if self.is_dirty() {
            format!("{name} •")
        } else {
            name
        }
    }

    pub fn comp(&self) -> Option<&Composition> {
        self.project.comps.get(&self.comp_id)
    }

    /// Modification ponctuelle de la composition active (une étape d'annulation).
    pub fn edit<R>(&mut self, label: &str, f: impl FnOnce(&mut Composition) -> R) -> Option<R> {
        let before = self.project.clone();
        let comp = self.project.comps.get_mut(&self.comp_id)?;
        let r = f(comp);
        if self.project != before {
            self.history.record(before, label);
            self.revision += 1;
        }
        Some(r)
    }

    /// Modification du projet entier (une étape d'annulation).
    pub fn edit_project<R>(&mut self, label: &str, f: impl FnOnce(&mut Project) -> R) -> R {
        let before = self.project.clone();
        let r = f(&mut self.project);
        if self.project != before {
            self.history.record(before, label);
            self.revision += 1;
        }
        r
    }

    /// Modification pendant un geste continu : une seule étape jusqu'à [`Document::end_gesture`].
    pub fn gesture<R>(&mut self, label: &str, f: impl FnOnce(&mut Composition) -> R) -> Option<R> {
        self.history.begin_gesture(&self.project, label);
        let comp = self.project.comps.get_mut(&self.comp_id)?;
        let r = f(comp);
        self.revision += 1;
        Some(r)
    }

    pub fn end_gesture(&mut self) {
        if self.history.in_gesture() {
            self.history.end_gesture(&self.project);
        }
    }

    fn restored(&mut self, p: Project) {
        self.project = p;
        self.revision += 1;
        if !self.project.comps.contains_key(&self.comp_id)
            && let Some(id) = self.project.comps.keys().next()
        {
            self.comp_id = id.clone();
        }
        let n = self.comp().map_or(0, |c| c.layers.len());
        self.selection.layers.retain(|&i| i < n);
        self.selection.keys.clear();
    }

    pub fn undo(&mut self) -> bool {
        match self.history.undo(&self.project) {
            Some(p) => {
                self.restored(p);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        match self.history.redo(&self.project) {
            Some(p) => {
                self.restored(p);
                true
            }
            None => false,
        }
    }
}

/// Sauvegarde automatique (toutes les 2 minutes, avec versions : `08-interface` §3).
#[derive(Debug)]
pub struct Autosave {
    pub dir: PathBuf,
    pub interval: Duration,
    /// Versions conservées par projet.
    pub keep: usize,
    last: Option<std::time::Instant>,
    last_revision: Option<u64>,
}

impl Autosave {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            interval: Duration::from_secs(120),
            keep: 10,
            last: None,
            last_revision: None,
        }
    }

    /// Dossier par défaut : `$XDG_DATA_HOME/kinetik/autosave` (ou `~/.local/share/…`).
    pub fn default_dir() -> PathBuf {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(std::env::temp_dir);
        base.join("kinetik").join("autosave")
    }

    /// À appeler régulièrement : écrit une version si l'intervalle est écoulé et que le document
    /// a changé depuis la dernière. Renvoie le fichier écrit.
    pub fn tick(&mut self, doc: &Document) -> Result<Option<PathBuf>, String> {
        let now = std::time::Instant::now();
        let Some(last) = self.last else {
            self.last = Some(now);
            return Ok(None);
        };
        if now.duration_since(last) < self.interval || self.last_revision == Some(doc.revision) {
            return Ok(None);
        }
        if !doc.is_dirty() {
            self.last = Some(now);
            return Ok(None);
        }
        self.last = Some(now);
        self.last_revision = Some(doc.revision);
        self.write(doc).map(Some)
    }

    /// Écrit une version maintenant et élague les plus anciennes.
    pub fn write(&self, doc: &Document) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let stem = doc
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map_or_else(|| "sans-titre".into(), |s| s.to_string_lossy().into_owned());
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let path = self.dir.join(format!("{stem}-{stamp}.kinetik"));
        kinetik_io::save_project(&path, &doc.project).map_err(|e| e.to_string())?;
        self.prune(&stem);
        Ok(path)
    }

    fn prune(&self, stem: &str) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let prefix = format!("{stem}-");
        let mut versions: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|n| n.strip_prefix(&prefix))
                    .and_then(|r| r.strip_suffix(".kinetik"))
                    .is_some_and(|r| r.chars().all(|c| c.is_ascii_digit()))
            })
            .collect();
        versions.sort();
        let excess = versions.len().saturating_sub(self.keep);
        for p in &versions[..excess] {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit;

    #[test]
    fn edits_undo_and_dirty_state() {
        let mut d = Document::default();
        assert!(!d.is_dirty());
        d.edit("Nouveau solide", |c| {
            edit::insert_layer(c, edit::solid_layer(Color::BLACK))
        });
        assert!(d.is_dirty() && d.title().ends_with('•'));
        // Une modification sans effet ne crée pas d'étape.
        d.edit("rien", |_| ());
        assert_eq!(d.history.undo_label(), Some("Nouveau solide"));
        // Geste : plusieurs pas, une étape.
        for x in 0..5 {
            d.gesture("Déplacer", |c| c.layers[0].name = format!("n{x}"));
        }
        d.end_gesture();
        assert_eq!(d.history.labels().count(), 2);
        d.selection.only_layer(0);
        assert!(d.undo() && d.undo());
        assert!(d.comp().unwrap().layers.is_empty());
        assert!(d.selection.layers.is_empty());
        assert!(d.redo());
        assert_eq!(d.comp().unwrap().layers.len(), 1);
    }

    #[test]
    fn save_and_autosave_versions() {
        let dir = std::env::temp_dir().join(format!("kinetik-ui-doc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut d = Document::default();
        d.edit("solide", |c| {
            edit::insert_layer(c, edit::solid_layer(Color::BLACK))
        });
        let path = dir.join("projet.kinetik");
        std::fs::create_dir_all(&dir).unwrap();
        d.save(Some(&path)).unwrap();
        assert!(!d.is_dirty());
        assert_eq!(Document::open(&path).unwrap().project, d.project);

        let mut a = Autosave::new(dir.join("auto"));
        a.keep = 2;
        for _ in 0..4 {
            a.write(&d).unwrap();
            std::thread::sleep(Duration::from_millis(3));
        }
        assert_eq!(std::fs::read_dir(dir.join("auto")).unwrap().count(), 2);
        // tick : rien au premier appel, rien tant que l'intervalle n'est pas écoulé.
        a.interval = Duration::ZERO;
        assert_eq!(a.tick(&d).unwrap(), None);
        // Document enregistré : pas de version.
        assert_eq!(a.tick(&d).unwrap(), None);
        d.edit("autre", |c| c.name = "x".into());
        assert!(a.tick(&d).unwrap().is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
