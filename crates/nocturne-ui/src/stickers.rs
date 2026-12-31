//! Create-sticker text styles (v23). The sticker/GIF tray itself
//! is Giphy-only since v24 — the local packs and built-in GIFs
//! were removed at Popeye's direction. User-created stickers are
//! SVG embedded in the encrypted payload, like every sticker.

/// Text-sticker styles for Create sticker (v23): (name, font stack,
/// weight, letter-spacing). Rendered as SVG text so it travels in
/// the encrypted payload like every other sticker.
pub const TEXT_STYLES: &[(&str, &str, &str, &str)] = &[
    ("Bold", "system-ui,sans-serif", "900", "0"),
    (
        "Round",
        "'Comic Sans MS','Chalkboard SE',system-ui,sans-serif",
        "800",
        "0",
    ),
    (
        "Script",
        "'Snell Roundhand','Brush Script MT',cursive",
        "700",
        "0",
    ),
    ("Mono", "ui-monospace,Menlo,monospace", "800", "1"),
    ("Serif", "Georgia,'Times New Roman',serif", "800", "0"),
    ("Shout", "Impact,'Arial Black',sans-serif", "900", "2"),
];

pub const TEXT_COLOURS: &[&str] = &[
    "#ffffff", "#f5d97e", "#f472b6", "#4ade80", "#38bdf8", "#fb923c", "#c084fc", "#f87171",
];
pub const TEXT_BGS: &[&str] = &[
    "#141a42", "#3d1430", "#123524", "#3a1e0e", "#26262b", "#0c2b3e", "#33124d", "#3d0f0f",
];

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Word-wrap into at most 4 lines of ~12 chars for the sticker face.
fn wrap_text(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let word: String = word.chars().take(16).collect();
        if cur.is_empty() {
            cur = word;
        } else if cur.chars().count() + 1 + word.chars().count() <= 12 {
            cur.push(' ');
            cur.push_str(&word);
        } else {
            lines.push(std::mem::take(&mut cur));
            cur = word;
            if lines.len() == 4 {
                break;
            }
        }
    }
    if lines.len() < 4 && !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push("✨".into());
    }
    lines
}

/// `sticker:` payload for a user-created text sticker.
pub fn text_sticker_payload(text: &str, style: usize, colour: usize, bg: usize) -> String {
    let (_, font, weight, spacing) = TEXT_STYLES[style.min(TEXT_STYLES.len() - 1)];
    let colour = TEXT_COLOURS[colour.min(TEXT_COLOURS.len() - 1)];
    let bg = TEXT_BGS[bg.min(TEXT_BGS.len() - 1)];
    let lines = wrap_text(text.trim());
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
    let size = if longest <= 5 {
        54
    } else if longest <= 8 {
        44
    } else if longest <= 11 {
        36
    } else {
        30
    };
    let lh = size + 10;
    let start_y = 120 - (lines.len() as i32 * lh) / 2 + size * 3 / 4;
    let tspans: String = lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            format!(
                "<tspan x='120' y='{}'>{}</tspan>",
                start_y + i as i32 * lh,
                xml_escape(l)
            )
        })
        .collect();
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 240 240'>\
         <circle cx='120' cy='120' r='117' fill='white'/>\
         <circle cx='120' cy='120' r='108' fill='{bg}'/>\
         <circle cx='46' cy='52' r='4' fill='white' opacity='.9'/>\
         <circle cx='196' cy='70' r='3' fill='white' opacity='.8'/>\
         <circle cx='178' cy='36' r='4' fill='white' opacity='.9'/>\
         <text text-anchor='middle' font-size='{size}' font-weight='{weight}' \
         letter-spacing='{spacing}' fill='{colour}' font-family=\"{font}\" \
         stroke='rgba(0,0,0,0.35)' stroke-width='1.5' paint-order='stroke'>{tspans}</text></svg>"
    );
    format!(
        "sticker:data:image/svg+xml;utf8,{}",
        svg.replace('#', "%23").replace(' ', "%20")
    )
}
