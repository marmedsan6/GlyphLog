//! Normalización de títulos para saber si un elemento del catálogo ya está en la biblioteca.
//!
//! La web debe aplicar la misma regla en TypeScript (CA-43) para marcar «En tu lista».

use unicode_normalization::UnicodeNormalization;

/// NFKC, minúsculas Unicode, cada racha de espacios en blanco a un espacio y sin espacios en
/// los extremos. No quita acentos ni signos: «Pokémon» y «Pokemon» son títulos distintos.
pub(crate) fn normalize_title(title: &str) -> String {
    let lowercase = title.nfkc().collect::<String>().to_lowercase();
    lowercase.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Títulos normalizados de un elemento de AniList (inglés y romaji), sin los vacíos, para
/// que un título ausente no coincida con nada.
pub(crate) fn catalog_titles(english: Option<&str>, romaji: Option<&str>) -> Vec<String> {
    [english, romaji]
        .into_iter()
        .flatten()
        .map(normalize_title)
        .filter(|title| !title.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_the_spec_table() {
        let cases = [
            (
                "  Frieren:  Beyond Journey's End ",
                "frieren: beyond journey's end",
            ),
            ("ＳＰＹ×ＦＡＭＩＬＹ", "spy×family"),
            ("KUSURIYA NO\tHITORIGOTO", "kusuriya no hitorigoto"),
            ("Pokémon", "pokémon"),
            ("", ""),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize_title(input), expected, "{input:?}");
        }
    }

    #[test]
    fn keeps_accents_and_punctuation_and_folds_compatibility_forms() {
        // «é» compuesta y descompuesta quedan iguales; NFKC no quita el acento.
        assert_eq!(normalize_title("Poke\u{301}mon"), "pokémon");
        // Espacio de ancho completo y saltos de línea cuentan como espacios.
        assert_eq!(normalize_title("Dr.\u{3000}STONE\n\n2"), "dr. stone 2");
        assert_eq!(normalize_title(" \t\n "), "");
    }

    #[test]
    fn catalog_titles_skip_missing_and_empty_ones() {
        assert_eq!(
            catalog_titles(Some(" Monster "), Some("MONSTER")),
            ["monster", "monster"]
        );
        assert_eq!(catalog_titles(None, Some("Kusuriya")), ["kusuriya"]);
        assert!(catalog_titles(Some("  "), None).is_empty());
    }
}
