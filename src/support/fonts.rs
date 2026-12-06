/// ADMIN-B51: an install's own Arabic faces. A file in `FONTS_DIR` named `text-<weight>.woff2` or
/// `display-<weight>.woff2` is one; the names are the whole contract, so nothing else there is served.
#[derive(Debug, PartialEq, Eq)]
pub struct Face {
    pub display: bool,
    pub weight: u16,
    pub file: String,
}

// The faces cover the Arabic block only, so Latin stays in Inter.
const ARABIC: &str = "U+0600-06FF, U+0750-077F, U+0870-08FF, U+FB50-FDFF, U+FE70-FEFF, U+200C-200F";

pub fn face(file: &str) -> Option<Face> {
    let (role, weight) = file.strip_suffix(".woff2")?.split_once('-')?;
    let weight: u16 = weight.parse().ok()?;

    (matches!(role, "text" | "display") && weight.is_multiple_of(100) && (100..=900).contains(&weight)).then(|| Face {
        display: role == "display",
        weight,
        file: file.to_owned(),
    })
}

/// The faces and the two custom properties `tokens.css` reads in front of Noto. Each ends in a
/// comma so it slots into the font stacks, and a display face falls back to the text one.
pub fn css(faces: &[Face]) -> String {
    if faces.is_empty() {
        return String::new();
    }

    let family = |display: bool| if display { "Enan Arabic Display" } else { "Enan Arabic" };
    let rules: Vec<String> = faces
        .iter()
        .map(|face| {
            format!(
                "@font-face{{font-family:'{}';src:url('/fonts/{}') format('woff2');font-weight:{};font-display:swap;unicode-range:{ARABIC};}}",
                family(face.display),
                face.file,
                face.weight,
            )
        })
        .collect();
    let text = if faces.iter().any(|face| !face.display) {
        "'Enan Arabic',"
    } else {
        ""
    };
    let display = if faces.iter().any(|face| face.display) {
        "'Enan Arabic Display',"
    } else {
        ""
    };

    format!(
        "{}\n:root{{--font-arabic-custom:{text};--font-arabic-display-custom:{display}{text};}}\n",
        rules.join("\n")
    )
}
