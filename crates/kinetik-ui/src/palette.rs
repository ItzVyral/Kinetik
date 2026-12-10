//! Palette de commandes (Ctrl+P) : recherche floue sur les libellés.

/// Score de correspondance floue de `query` dans `label` (`None` : pas de correspondance).
///
/// Toutes les lettres de la requête doivent apparaître dans l'ordre (sans tenir compte de la
/// casse ni des accents). Bonus aux lettres consécutives et aux débuts de mots, malus à l'écart.
pub fn fuzzy_score(query: &str, label: &str) -> Option<i32> {
    let q: Vec<char> = fold(query).chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let l: Vec<char> = fold(label).chars().collect();
    let mut score = 0;
    let mut qi = 0;
    let mut prev: Option<usize> = None;
    for (i, &c) in l.iter().enumerate() {
        if qi < q.len() && c == q[qi] {
            score += 1;
            if prev.is_some_and(|p| p + 1 == i) {
                score += 5;
            }
            if i == 0 || !l[i - 1].is_alphanumeric() {
                score += 8;
            }
            if let Some(p) = prev {
                score -= (i - p - 1).min(5) as i32;
            }
            prev = Some(i);
            qi += 1;
        }
    }
    (qi == q.len()).then_some(score)
}

/// Minuscules sans accents.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Indices de `labels` correspondant à `query`, du meilleur au moins bon (ordre d'origine à
/// score égal).
pub fn search<'a>(query: &str, labels: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut hits: Vec<(usize, i32)> = labels
        .into_iter()
        .enumerate()
        .filter_map(|(i, l)| fuzzy_score(query, l).map(|s| (i, s)))
        .collect();
    hits.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    hits.into_iter().map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_matching() {
        assert!(fuzzy_score("ee", "Easy Ease").is_some());
        assert!(fuzzy_score("zz", "Easy Ease").is_none());
        assert!(fuzzy_score("calque", "Nouveau calque texte").is_some());
        // Accents ignorés.
        assert!(fuzzy_score("echelle", "Afficher l'Échelle").is_some());
        let labels = [
            "Exporter la vidéo",
            "Easy Ease",
            "Ease In",
            "Nouveau calque de forme",
        ];
        assert_eq!(search("ease", labels)[0], 1);
        assert_eq!(search("exp", labels)[0], 0);
        assert_eq!(search("", labels), vec![0, 1, 2, 3]);
    }
}
