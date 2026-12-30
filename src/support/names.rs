const MAX_NAME: usize = 120;

/// The name an app or a phone gives itself, safe to show a member.
pub fn shown_name(name: &str, unnamed: &str) -> String {
    let shown: String = name
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_NAME)
        .collect();

    match shown.trim() {
        "" => unnamed.to_owned(),
        name => name.to_owned(),
    }
}
