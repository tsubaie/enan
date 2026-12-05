use unicode_normalization::UnicodeNormalization;

pub fn normalize(text: &str) -> String {
    // NFKC first: presentation forms and full-width letters become the letters people type...
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|letter| !matches!(letter, '\u{064b}'..='\u{0670}' | '\u{0640}'))
        .map(|letter| match letter {
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}
