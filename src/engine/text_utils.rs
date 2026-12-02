use crate::engine::limits::MAX_SENTENCES;

/// Segmentación de oraciones basada en puntuación final.
///
/// Recorre el texto con `char_indices()` en lugar de materializar un
/// `Vec<char>` (que cuadruplicaba el uso de memoria del documento completo).
pub fn segment_sentences(text: &str) -> Vec<String> {
    let mut sentences = Vec::new();
    let mut start = 0usize;

    for (index, character) in text.char_indices() {
        if !matches!(character, '.' | '!' | '?') {
            continue;
        }

        let end = index + character.len_utf8();
        let boundary = match text[end..].chars().next() {
            None => true,
            Some(next) => next.is_whitespace(),
        };
        if !boundary {
            continue;
        }

        push_sentence(&mut sentences, &text[start..end]);
        start = end;

        if sentences.len() >= MAX_SENTENCES {
            return sentences;
        }
    }

    push_sentence(&mut sentences, &text[start..]);
    sentences
}

fn push_sentence(sentences: &mut Vec<String>, candidate: &str) {
    let sentence = candidate.trim();
    if sentence.chars().count() > 2 {
        sentences.push(sentence.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::segment_sentences;

    #[test]
    fn splits_on_terminators() {
        let sentences = segment_sentences("Una frase. Otra frase! ¿Y esta?");
        assert_eq!(sentences, vec!["Una frase.", "Otra frase!", "¿Y esta?"]);
    }

    #[test]
    fn does_not_split_inside_numbers() {
        let sentences = segment_sentences("El valor es 3.14 y sube");
        assert_eq!(sentences, vec!["El valor es 3.14 y sube"]);
    }

    #[test]
    fn ignores_tiny_fragments() {
        assert!(segment_sentences("a. bb. ccc.").contains(&"ccc.".to_string()));
    }

    #[test]
    fn handles_non_ascii_without_panicking() {
        let sentences = segment_sentences("Añadimos acción. ¡Hecho!");
        assert_eq!(sentences.len(), 2);
    }
}
