//! Actions de l'application : libellés, raccourcis AE (`08-interface-et-raccourcis.md` §2), et
//! liste commune aux menus, au clavier et à la palette de commandes (Ctrl+P).

use eframe::egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    NewProject,
    Open,
    Save,
    SaveAs,
    Export,
    RenderQueue,
    CompSettings,
    Undo,
    Redo,
    Copy,
    Paste,
    Delete,
    PlayPause,
    GoStart,
    GoEnd,
    PrevFrame,
    NextFrame,
    PrevKey,
    NextKey,
    LayerIn,
    LayerOut,
    WorkStart,
    WorkEnd,
    TrimIn,
    TrimOut,
    MoveInHere,
    MoveOutHere,
    Split,
    Duplicate,
    ShowPosition,
    ShowScale,
    ShowRotation,
    ShowOpacity,
    ShowAnchor,
    ShowAnimated,
    ShowWaveform,
    EasyEase,
    EaseIn,
    EaseOut,
    ToggleGraph,
    NewSolid,
    NewText,
    NewShape,
    NewZigzag,
    NewNull,
    ToolSelect,
    ToolRotate,
    ToolAnchor,
    ToolHand,
    ToolPen,
    ToolText,
    ToolShape,
    AddMarker,
    Palette,
    SafeZones,
    Snapping,
    ImportAudio,
    ImportSvg,
    Assistant,
    PulseBass,
    PulseBeat,
    DetectTempo,
    FitViewer,
}

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::COMMAND;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;

fn ks(m: Modifiers, k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(m, k))
}

impl Action {
    /// Toutes les actions (palette de commandes), dans l'ordre des menus.
    pub const ALL: &[Action] = &[
        Action::NewProject,
        Action::Open,
        Action::Save,
        Action::SaveAs,
        Action::Export,
        Action::RenderQueue,
        Action::CompSettings,
        Action::ImportAudio,
        Action::ImportSvg,
        Action::Assistant,
        Action::DetectTempo,
        Action::PulseBass,
        Action::PulseBeat,
        Action::Undo,
        Action::Redo,
        Action::Copy,
        Action::Paste,
        Action::Delete,
        Action::Duplicate,
        Action::Split,
        Action::NewText,
        Action::NewShape,
        Action::NewZigzag,
        Action::NewSolid,
        Action::NewNull,
        Action::PlayPause,
        Action::GoStart,
        Action::GoEnd,
        Action::PrevFrame,
        Action::NextFrame,
        Action::PrevKey,
        Action::NextKey,
        Action::LayerIn,
        Action::LayerOut,
        Action::WorkStart,
        Action::WorkEnd,
        Action::TrimIn,
        Action::TrimOut,
        Action::MoveInHere,
        Action::MoveOutHere,
        Action::ShowPosition,
        Action::ShowScale,
        Action::ShowRotation,
        Action::ShowOpacity,
        Action::ShowAnchor,
        Action::ShowAnimated,
        Action::ShowWaveform,
        Action::EasyEase,
        Action::EaseIn,
        Action::EaseOut,
        Action::ToggleGraph,
        Action::ToolSelect,
        Action::ToolRotate,
        Action::ToolAnchor,
        Action::ToolHand,
        Action::ToolPen,
        Action::ToolText,
        Action::ToolShape,
        Action::AddMarker,
        Action::Palette,
        Action::SafeZones,
        Action::Snapping,
        Action::FitViewer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Action::NewProject => "Nouveau projet",
            Action::Open => "Ouvrir…",
            Action::Save => "Enregistrer",
            Action::SaveAs => "Enregistrer sous…",
            Action::Export => "Ajouter à la file de rendu",
            Action::RenderQueue => "File d'attente de rendu",
            Action::CompSettings => "Réglages de la composition",
            Action::Undo => "Annuler",
            Action::Redo => "Rétablir",
            Action::Copy => "Copier les keyframes",
            Action::Paste => "Coller les keyframes",
            Action::Delete => "Supprimer",
            Action::PlayPause => "Lecture / pause",
            Action::GoStart => "Aller au début",
            Action::GoEnd => "Aller à la fin",
            Action::PrevFrame => "Image précédente",
            Action::NextFrame => "Image suivante",
            Action::PrevKey => "Keyframe précédente",
            Action::NextKey => "Keyframe suivante",
            Action::LayerIn => "Aller au début du calque",
            Action::LayerOut => "Aller à la fin du calque",
            Action::WorkStart => "Début de la zone de travail",
            Action::WorkEnd => "Fin de la zone de travail",
            Action::TrimIn => "Couper le début du calque ici",
            Action::TrimOut => "Couper la fin du calque ici",
            Action::MoveInHere => "Faire commencer le calque ici",
            Action::MoveOutHere => "Faire finir le calque ici",
            Action::Split => "Diviser le calque",
            Action::Duplicate => "Dupliquer",
            Action::ShowPosition => "Afficher la position",
            Action::ShowScale => "Afficher l'échelle",
            Action::ShowRotation => "Afficher la rotation",
            Action::ShowOpacity => "Afficher l'opacité",
            Action::ShowAnchor => "Afficher le point d'ancrage",
            Action::ShowAnimated => "Afficher les propriétés animées",
            Action::ShowWaveform => "Afficher la forme d'onde",
            Action::EasyEase => "Easy Ease",
            Action::EaseIn => "Easy Ease entrant",
            Action::EaseOut => "Easy Ease sortant",
            Action::ToggleGraph => "Graph editor",
            Action::NewSolid => "Nouveau solide",
            Action::NewText => "Nouveau calque texte",
            Action::NewShape => "Nouveau calque de forme",
            Action::NewZigzag => "Nouveau zigzag (Trim Paths)",
            Action::NewNull => "Nouveau nul",
            Action::ToolSelect => "Outil sélection",
            Action::ToolRotate => "Outil rotation",
            Action::ToolAnchor => "Outil point d'ancrage",
            Action::ToolHand => "Outil main",
            Action::ToolPen => "Outil plume",
            Action::ToolText => "Outil texte",
            Action::ToolShape => "Outil forme (rectangle / ellipse)",
            Action::AddMarker => "Ajouter un marqueur",
            Action::Palette => "Palette de commandes",
            Action::SafeZones => "Zones de sécurité",
            Action::Snapping => "Magnétisme",
            Action::ImportAudio => "Importer une musique…",
            Action::ImportSvg => "Importer un SVG en calque de forme…",
            Action::Assistant => "Assistant paroles → animation…",
            Action::PulseBass => "Pulser sur les basses (expression d'échelle)",
            Action::PulseBeat => "Pulser sur le temps (expression d'échelle)",
            Action::DetectTempo => "Détecter le tempo de la musique",
            Action::FitViewer => "Ajuster le viewer à la fenêtre",
        }
    }

    /// Raccourci (AE). Les doubles frappes (UU, LL) sont gérées à part.
    pub fn shortcut(self) -> Option<KeyboardShortcut> {
        match self {
            Action::NewProject => ks(CTRL.plus(ALT), Key::N),
            Action::Open => ks(CTRL, Key::O),
            Action::Save => ks(CTRL, Key::S),
            Action::SaveAs => ks(CTRL.plus(SHIFT), Key::S),
            Action::Export => ks(CTRL, Key::M),
            Action::RenderQueue => ks(CTRL.plus(ALT), Key::Num0),
            Action::CompSettings => ks(CTRL, Key::K),
            Action::Undo => ks(CTRL, Key::Z),
            Action::Redo => ks(CTRL.plus(SHIFT), Key::Z),
            Action::Copy => ks(CTRL, Key::C),
            Action::Paste => ks(CTRL, Key::V),
            Action::Delete => ks(NONE, Key::Delete),
            Action::PlayPause => ks(NONE, Key::Space),
            Action::GoStart => ks(NONE, Key::Home),
            Action::GoEnd => ks(NONE, Key::End),
            Action::PrevFrame => ks(NONE, Key::PageUp),
            Action::NextFrame => ks(NONE, Key::PageDown),
            Action::PrevKey => ks(NONE, Key::J),
            Action::NextKey => ks(NONE, Key::K),
            Action::LayerIn => ks(NONE, Key::I),
            Action::LayerOut => ks(NONE, Key::O),
            Action::WorkStart => ks(NONE, Key::B),
            Action::WorkEnd => ks(NONE, Key::N),
            Action::TrimIn => ks(ALT, Key::OpenBracket),
            Action::TrimOut => ks(ALT, Key::CloseBracket),
            Action::MoveInHere => ks(NONE, Key::OpenBracket),
            Action::MoveOutHere => ks(NONE, Key::CloseBracket),
            Action::Split => ks(CTRL.plus(SHIFT), Key::D),
            Action::Duplicate => ks(CTRL, Key::D),
            Action::ShowPosition => ks(NONE, Key::P),
            Action::ShowScale => ks(NONE, Key::S),
            Action::ShowRotation => ks(NONE, Key::R),
            Action::ShowOpacity => ks(NONE, Key::T),
            Action::ShowAnchor => ks(NONE, Key::A),
            Action::ShowAnimated => ks(NONE, Key::U),
            Action::ShowWaveform => None,
            Action::EasyEase => ks(NONE, Key::F9),
            Action::EaseIn => ks(SHIFT, Key::F9),
            Action::EaseOut => ks(CTRL.plus(SHIFT), Key::F9),
            Action::ToggleGraph => ks(SHIFT, Key::F3),
            Action::NewSolid => ks(CTRL, Key::Y),
            Action::NewText => ks(CTRL.plus(ALT).plus(SHIFT), Key::T),
            Action::NewShape => None,
            Action::NewZigzag => None,
            Action::NewNull => ks(CTRL.plus(ALT).plus(SHIFT), Key::Y),
            Action::ToolSelect => ks(NONE, Key::V),
            Action::ToolRotate => ks(NONE, Key::W),
            Action::ToolAnchor => ks(NONE, Key::Y),
            Action::ToolHand => ks(NONE, Key::H),
            Action::ToolPen => ks(NONE, Key::G),
            Action::ToolText => ks(CTRL, Key::T),
            Action::ToolShape => ks(NONE, Key::Q),
            Action::AddMarker => None,
            Action::Palette => ks(CTRL, Key::P),
            Action::SafeZones => ks(NONE, Key::Quote),
            Action::Snapping => ks(CTRL.plus(SHIFT), Key::Semicolon),
            Action::ImportAudio => ks(CTRL, Key::I),
            Action::ImportSvg => None,
            Action::Assistant => ks(CTRL.plus(SHIFT), Key::L),
            Action::PulseBass => None,
            Action::PulseBeat => None,
            Action::DetectTempo => None,
            Action::FitViewer => ks(SHIFT, Key::Slash),
        }
    }

    /// Texte du raccourci pour les menus et la palette.
    pub fn shortcut_text(self) -> String {
        match self {
            Action::ShowWaveform => "LL".into(),
            Action::ShowAnimated => "U / UU".into(),
            Action::AddMarker => "*".into(),
            _ => self
                .shortcut()
                .map(|s| s.format(&eframe::egui::ModifierNames::NAMES, false))
                .unwrap_or_default(),
        }
    }

    /// Action active même sans calque sélectionné ni texte en cours d'édition.
    pub fn is_global(self) -> bool {
        matches!(
            self,
            Action::Undo
                | Action::Redo
                | Action::Save
                | Action::SaveAs
                | Action::Open
                | Action::Export
                | Action::RenderQueue
                | Action::Palette
                | Action::NewProject
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn shortcuts_are_unique_and_labels_searchable() {
        let mut seen = HashSet::new();
        for a in Action::ALL.iter().copied().collect::<HashSet<_>>() {
            if let Some(s) = a.shortcut() {
                assert!(
                    seen.insert((
                        s.modifiers.ctrl || s.modifiers.command,
                        s.modifiers.shift,
                        s.modifiers.alt,
                        s.logical_key
                    )),
                    "{a:?}"
                );
            }
        }
        let labels: Vec<_> = Action::ALL.iter().map(|a| a.label()).collect();
        let hits = crate::palette::search("easy", labels.iter().copied());
        assert_eq!(Action::ALL[hits[0]], Action::EasyEase);
    }
}
