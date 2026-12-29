//! The words of a chunk and of a query (BMI-FR-GCKY).

use bm25::{DefaultTokenizer, Language, Tokenizer};

/// The tokenizer of the library, with each white space of a text as a plain space.
///
/// The library removes the line ends and the tabs of a text that has a character outside
/// ASCII, and then the last word of a line and the first word of the next one are one word.
pub(super) struct Words(DefaultTokenizer);

impl Words {
    pub(super) fn of(language: Language) -> Words {
        Words(DefaultTokenizer::new(language))
    }
}

impl Tokenizer for Words {
    fn tokenize(&self, text: &str) -> Vec<String> {
        self.0.tokenize(&text.replace(char::is_whitespace, " "))
    }
}
