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
    NewAdjustment,
    ShowEffects,
    SegmentLayer,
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
    ImportFile,
    ImportAudio,
    ImportSvg,
    Assistant,
    PulseBass,
    PulseBeat,
    DetectTempo,
    FitViewer,
    Rename,
    SelectAll,
    DeselectAll,
    CenterLayer,
    CenterAnchor,
    FitToComp,
    ResetTransform,
    ToggleVisible,
    ToggleSolo,
    ToggleLock,
    ToggleMotionBlur,
    Toggle3D,
    HoldKeys,
    LinearKeys,
    SequenceBeats,
    SnapToBeat,
    WordsOnBeats,
    ResAuto,
    ResFull,
    ResHalf,
    ResThird,
    ResQuarter,
    TransparencyGrid,
    ClearWorkArea,
    WorkspaceDefault,
    WorkspaceAnimation,
    WorkspaceLearn,
    WorkspaceMinimal,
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
        Action::ImportFile,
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
        Action::NewAdjustment,
        Action::SegmentLayer,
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
        Action::ShowEffects,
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
        Action::Rename,
        Action::SelectAll,
        Action::DeselectAll,
        Action::CenterLayer,
        Action::CenterAnchor,
        Action::FitToComp,
        Action::ResetTransform,
        Action::ToggleVisible,
        Action::ToggleSolo,
        Action::ToggleLock,
        Action::ToggleMotionBlur,
        Action::Toggle3D,
        Action::HoldKeys,
        Action::LinearKeys,
        Action::SequenceBeats,
        Action::SnapToBeat,
        Action::WordsOnBeats,
        Action::ResAuto,
        Action::ResFull,
        Action::ResHalf,
        Action::ResThird,
        Action::ResQuarter,
        Action::TransparencyGrid,
        Action::ClearWorkArea,
        Action::WorkspaceDefault,
        Action::WorkspaceAnimation,
        Action::WorkspaceLearn,
        Action::WorkspaceMinimal,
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
            Action::NewAdjustment => "Nouveau calque d'effets",
            Action::ShowEffects => "Afficher les effets",
            Action::SegmentLayer => "Détourer le personnage (IA)…",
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
            Action::ImportFile => "Importer un fichier… (vidéo, image, musique, SVG)",
            Action::ImportAudio => "Importer une musique…",
            Action::ImportSvg => "Importer un SVG en calque de forme…",
            Action::Assistant => "Assistant paroles → animation…",
            Action::PulseBass => "Pulser sur les basses (expression d'échelle)",
            Action::PulseBeat => "Pulser sur le temps (expression d'échelle)",
            Action::DetectTempo => "Détecter le tempo de la musique",
            Action::FitViewer => "Ajuster le viewer à la fenêtre",
            Action::Rename => "Renommer le calque",
            Action::SelectAll => "Tout sélectionner",
            Action::DeselectAll => "Tout désélectionner",
            Action::CenterLayer => "Centrer le calque dans la composition",
            Action::CenterAnchor => "Centrer le point d'ancrage dans le contenu du calque",
            Action::FitToComp => "Ajuster à la composition",
            Action::ResetTransform => "Réinitialiser la transformation",
            Action::ToggleVisible => "Afficher / masquer le calque",
            Action::ToggleSolo => "Solo",
            Action::ToggleLock => "Verrouiller / déverrouiller le calque",
            Action::ToggleMotionBlur => "Flou de mouvement du calque",
            Action::Toggle3D => "Calque 3D",
            Action::HoldKeys => "Basculer en keyframe maintenue (Hold)",
            Action::LinearKeys => "Interpolation linéaire",
            Action::SequenceBeats => "Séquencer les calques sur le tempo",
            Action::SnapToBeat => "Caler le début du calque sur le temps le plus proche",
            Action::WordsOnBeats => "Mots sur le tempo…",
            Action::ResAuto => "Résolution : auto",
            Action::ResFull => "Résolution : intégrale",
            Action::ResHalf => "Résolution : demie",
            Action::ResThird => "Résolution : tiers",
            Action::ResQuarter => "Résolution : quart",
            Action::TransparencyGrid => "Grille de transparence",
            Action::ClearWorkArea => "Lire toute la composition (effacer la zone de travail)",
            Action::WorkspaceDefault => "Espace de travail : Par défaut",
            Action::WorkspaceAnimation => "Espace de travail : Animation",
            Action::WorkspaceLearn => "Espace de travail : Apprendre",
            Action::WorkspaceMinimal => "Espace de travail : Minimal",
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
            Action::NewAdjustment => ks(CTRL.plus(ALT), Key::Y),
            Action::ShowEffects => ks(NONE, Key::E),
            Action::SegmentLayer => None,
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
            Action::ImportFile => ks(CTRL, Key::I),
            Action::ImportAudio => None,
            Action::ImportSvg => None,
            Action::Assistant => ks(CTRL.plus(SHIFT), Key::L),
            Action::PulseBass => None,
            Action::PulseBeat => None,
            Action::DetectTempo => None,
            Action::FitViewer => ks(SHIFT, Key::Slash),
            Action::Rename => ks(NONE, Key::Enter),
            Action::SelectAll => ks(CTRL, Key::A),
            Action::DeselectAll => ks(CTRL.plus(SHIFT), Key::A),
            Action::CenterLayer => ks(CTRL, Key::Home),
            Action::CenterAnchor => ks(CTRL.plus(ALT), Key::Home),
            Action::FitToComp => ks(CTRL.plus(ALT), Key::F),
            Action::ToggleLock => ks(CTRL, Key::L),
            Action::HoldKeys => ks(CTRL.plus(ALT), Key::H),
            Action::ResFull => ks(CTRL, Key::J),
            Action::ResHalf => ks(CTRL.plus(SHIFT), Key::J),
            Action::ResQuarter => ks(CTRL.plus(ALT).plus(SHIFT), Key::J),
            Action::ResetTransform
            | Action::ToggleVisible
            | Action::ToggleSolo
            | Action::ToggleMotionBlur
            | Action::Toggle3D
            | Action::LinearKeys
            | Action::SequenceBeats
            | Action::SnapToBeat
            | Action::WordsOnBeats
            | Action::ResAuto
            | Action::ResThird
            | Action::TransparencyGrid
            | Action::ClearWorkArea
            | Action::WorkspaceMinimal => None,
            Action::WorkspaceDefault => ks(SHIFT, Key::F10),
            Action::WorkspaceAnimation => ks(SHIFT, Key::F11),
            Action::WorkspaceLearn => ks(SHIFT, Key::F12),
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
