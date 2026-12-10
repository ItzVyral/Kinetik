//! Annuler / rétablir illimité par instantanés du projet.
//!
//! Un projet pèse quelques dizaines de Ko : copier l'état avant chaque modification est simple
//! et sans risque d'incohérence. Un geste continu (glisser une poignée, un champ numérique)
//! ne produit qu'une étape : l'état est pris au début du geste.

use kinetik_core::Project;

/// Étape d'historique : état avant la modification et libellé (historique visuel).
#[derive(Debug, Clone)]
struct Step {
    before: Project,
    label: String,
}

/// Historique d'un document.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// Geste en cours : état de départ, libellé.
    gesture: Option<Step>,
}

impl History {
    /// Enregistre l'état `before` d'une modification ponctuelle.
    pub fn record(&mut self, before: Project, label: impl Into<String>) {
        if self.gesture.is_some() {
            return;
        }
        self.push(Step {
            before,
            label: label.into(),
        });
    }

    fn push(&mut self, step: Step) {
        self.undo.push(step);
        self.redo.clear();
    }

    /// Début d'un geste continu (sans effet si un geste est déjà en cours).
    pub fn begin_gesture(&mut self, before: &Project, label: impl Into<String>) {
        if self.gesture.is_none() {
            self.gesture = Some(Step {
                before: before.clone(),
                label: label.into(),
            });
        }
    }

    /// Fin du geste : une seule étape, si le projet a changé.
    pub fn end_gesture(&mut self, now: &Project) {
        if let Some(step) = self.gesture.take()
            && step.before != *now
        {
            self.push(step);
        }
    }

    pub fn in_gesture(&self) -> bool {
        self.gesture.is_some()
    }

    /// Annule : renvoie l'état à restaurer ; `current` part dans « rétablir ».
    pub fn undo(&mut self, current: &Project) -> Option<Project> {
        self.end_gesture(current);
        let step = self.undo.pop()?;
        self.redo.push(Step {
            before: current.clone(),
            label: step.label.clone(),
        });
        Some(step.before)
    }

    pub fn redo(&mut self, current: &Project) -> Option<Project> {
        let step = self.redo.pop()?;
        self.undo.push(Step {
            before: current.clone(),
            label: step.label.clone(),
        });
        Some(step.before)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Libellés des étapes, de la plus ancienne à la plus récente (historique visuel).
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.undo.iter().map(|s| s.label.as_str())
    }

    /// Libellé de ce que « annuler » défera.
    pub fn undo_label(&self) -> Option<&str> {
        self.undo.last().map(|s| s.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.redo.last().map(|s| s.label.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetik_core::{Composition, FrameRate};

    fn project(name: &str) -> Project {
        Project::new().with_comp(
            "main",
            Composition::new(name, (10, 10), FrameRate::FPS_30, 1.0),
        )
    }

    #[test]
    fn undo_redo_and_gestures() {
        let mut h = History::default();
        let (a, b, c) = (project("a"), project("b"), project("c"));
        h.record(a.clone(), "renommer");
        // Geste : b → c en plusieurs pas, une seule étape.
        h.begin_gesture(&b, "glisser");
        h.record(b.clone(), "ignoré pendant le geste");
        h.begin_gesture(&project("x"), "ignoré");
        h.end_gesture(&c);
        assert_eq!(h.labels().collect::<Vec<_>>(), vec!["renommer", "glisser"]);
        assert_eq!(h.undo(&c), Some(b.clone()));
        assert_eq!(h.undo(&b), Some(a.clone()));
        assert_eq!(h.undo(&a), None);
        assert_eq!(h.redo_label(), Some("renommer"));
        assert_eq!(h.redo(&a), Some(b.clone()));
        // Une nouvelle modification efface « rétablir ».
        h.record(b.clone(), "autre");
        assert!(!h.can_redo());
        // Geste sans changement : pas d'étape.
        h.begin_gesture(&c, "rien");
        h.end_gesture(&c);
        assert_eq!(h.undo_label(), Some("autre"));
    }
}
