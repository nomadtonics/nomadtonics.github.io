//! Nocturne sticker packs + built-in GIFs (v22).
//! Stickers are hand-drawn SVG (white die-cut outline, transparent
//! outside) embedded in the encrypted payload, so they render on
//! any client with no server fetch. GIFs are small generated
//! animations (11–40 KB) embedded the same way.

pub struct Sticker {
    pub name: &'static str,
    pub kind: &'static str,
    pub bg: &'static str,
    pub accent: &'static str,
    pub label: &'static str,
    pub expr: &'static str,
    pub tags: &'static str,
}

pub const PACKS: &[(&str, &[Sticker])] = &[
    ("🌙 Nocturne", &[
        Sticker { name: "Sleepy Moon", kind: "moon", bg: "#141a42", accent: "#f5d97e", label: "SLEEPY", expr: "sleepy", tags: "sad sleep night tired goodnight" },
        Sticker { name: "Night Owl", kind: "owl", bg: "#1b2a52", accent: "#8b5cf6", label: "NIGHT OWL", expr: "wow", tags: "hi hello night wow" },
        Sticker { name: "Starstruck", kind: "star", bg: "#241445", accent: "#fbbf24", label: "WOW!", expr: "love", tags: "wow love amazing star" },
        Sticker { name: "Dream Big", kind: "moon", bg: "#0c2b3e", accent: "#f5d97e", label: "DREAM BIG", expr: "happy", tags: "thanks wow dream happy" },
        Sticker { name: "Midnight Snack", kind: "owl", bg: "#2a1408", accent: "#f59e0b", label: "SNACK?", expr: "wink", tags: "haha hungry snack night" },
        Sticker { name: "Moonwalk", kind: "moon", bg: "#101736", accent: "#e7e5e4", label: "MOONWALK", expr: "cool", tags: "haha cool dance wow" },
    ]),
    ("🤖 Robo", &[
        Sticker { name: "Beep Boop", kind: "robot", bg: "#10301f", accent: "#4ade80", label: "BEEP BOOP", expr: "happy", tags: "hi hello robot haha" },
        Sticker { name: "Power Up", kind: "robot", bg: "#0f2e2a", accent: "#2dd4bf", label: "POWER UP!", expr: "wow", tags: "wow thanks power happy" },
        Sticker { name: "Low Battery", kind: "robot", bg: "#2e2a10", accent: "#a3a380", label: "LOW BATTERY", expr: "sleepy", tags: "sad tired sleep low" },
        Sticker { name: "Robot Hug", kind: "robot", bg: "#33142b", accent: "#f472b6", label: "HUG?", expr: "love", tags: "love hug thanks" },
        Sticker { name: "Debug Mode", kind: "robot", bg: "#17233f", accent: "#60a5fa", label: "DEBUGGING…", expr: "grumpy", tags: "sad work grumpy haha" },
        Sticker { name: "Victory Bot", kind: "robot", bg: "#2e1a05", accent: "#facc15", label: "VICTORY!", expr: "cool", tags: "wow happy party thanks win" },
    ]),
    ("☕ Chai & Co", &[
        Sticker { name: "Chai Time", kind: "chai", bg: "#3a1e0e", accent: "#f59e0b", label: "CHAI TIME", expr: "happy", tags: "hi hello chai thanks happy" },
        Sticker { name: "Arre Wah", kind: "chai", bg: "#40260a", accent: "#fb923c", label: "ARRE WAH!", expr: "wow", tags: "wow haha amazing wah" },
        Sticker { name: "Full Power", kind: "chai", bg: "#3d0f0f", accent: "#ef4444", label: "FULL POWER", expr: "cool", tags: "wow power happy" },
        Sticker { name: "Jugaad", kind: "chai", bg: "#123524", accent: "#34d399", label: "JUGAAD ✓", expr: "wink", tags: "haha thanks smart jugaad" },
        Sticker { name: "Tension Nahi", kind: "chai", bg: "#14303d", accent: "#38bdf8", label: "TENSION NAHI", expr: "sleepy", tags: "sad relax thanks chill" },
        Sticker { name: "Party Scene", kind: "chai", bg: "#33124d", accent: "#c084fc", label: "PARTY SCENE", expr: "love", tags: "haha love party happy" },
    ]),
    ("🐱 Cats", &[
        Sticker { name: "Cat Nap", kind: "cat", bg: "#2a2040", accent: "#c4b5fd", label: "CAT NAP", expr: "sleepy", tags: "sad sleep tired cat" },
        Sticker { name: "Judging You", kind: "cat", bg: "#33241a", accent: "#fb923c", label: "JUDGING YOU", expr: "grumpy", tags: "haha grumpy cat" },
        Sticker { name: "Purrfect", kind: "cat", bg: "#3d1430", accent: "#f472b6", label: "PURRFECT", expr: "love", tags: "love happy cat thanks" },
        Sticker { name: "Zoomies", kind: "cat", bg: "#0f3040", accent: "#22d3ee", label: "ZOOMIES!", expr: "wow", tags: "haha wow cat happy" },
        Sticker { name: "Fish Please", kind: "cat", bg: "#123524", accent: "#4ade80", label: "FISH PLEASE", expr: "wink", tags: "hi please hungry cat" },
        Sticker { name: "Cool Cat", kind: "cat", bg: "#26262b", accent: "#facc15", label: "COOL CAT", expr: "cool", tags: "cool haha cat wow" },
    ]),
];

fn eyes(expr: &str, x1: i32, x2: i32, y: i32, dark: &str) -> String {
    match expr {
        "sleepy" => format!("<path d='M{x1} {y} q7 6 14 0 M{x2} {y} q7 6 14 0' stroke='{dark}' stroke-width='5' fill='none' stroke-linecap='round'/>"),
        "wink" => format!("<circle cx='{}' cy='{y}' r='6' fill='{dark}'/><path d='M{x2} {y} q7 5 14 0' stroke='{dark}' stroke-width='5' fill='none' stroke-linecap='round'/>", x1 + 7),
        "love" => format!("<path d='M{} {} c-8-10-22-2-14 9 l14 12 14-12 c8-11-6-19-14-9z' fill='#f43f5e'/><path d='M{} {} c-8-10-22-2-14 9 l14 12 14-12 c8-11-6-19-14-9z' fill='#f43f5e'/>", x1 + 7, y - 4, x2 + 7, y - 4),
        "cool" => format!("<rect x='{}' y='{}' width='30' height='16' rx='8' fill='#18181b'/><rect x='{}' y='{}' width='30' height='16' rx='8' fill='#18181b'/><path d='M{} {} h{}' stroke='#18181b' stroke-width='5'/>", x1 - 8, y - 8, x2 - 8, y - 8, x1 + 22, y, x2 - x1 - 30),
        "grumpy" => format!("<path d='M{x1} {} l14 6 M{} {} l-14 6' stroke='{dark}' stroke-width='5' stroke-linecap='round'/><circle cx='{}' cy='{}' r='5' fill='{dark}'/><circle cx='{}' cy='{}' r='5' fill='{dark}'/>", y - 12, x2 + 14, y - 12, x1 + 7, y + 4, x2 + 7, y + 4),
        "wow" => format!("<circle cx='{}' cy='{y}' r='9' fill='white'/><circle cx='{}' cy='{y}' r='9' fill='white'/><circle cx='{}' cy='{y}' r='4.5' fill='{dark}'/><circle cx='{}' cy='{y}' r='4.5' fill='{dark}'/>", x1 + 7, x2 + 7, x1 + 7, x2 + 7),
        _ => format!("<circle cx='{}' cy='{y}' r='6.5' fill='{dark}'/><circle cx='{}' cy='{y}' r='6.5' fill='{dark}'/>", x1 + 7, x2 + 7),
    }
}

fn mouth(expr: &str, y: i32, dark: &str) -> String {
    match expr {
        "sleepy" => format!("<ellipse cx='120' cy='{y}' rx='8' ry='10' fill='{dark}'/><text x='168' y='62' font-size='30' font-weight='800' fill='white' font-family='sans-serif'>z</text><text x='186' y='44' font-size='22' font-weight='800' fill='white' opacity='.7' font-family='sans-serif'>z</text>"),
        "wow" => format!("<ellipse cx='120' cy='{y}' rx='11' ry='14' fill='{dark}'/>"),
        "grumpy" => format!("<path d='M104 {} q16 -10 32 0' stroke='{dark}' stroke-width='5' fill='none' stroke-linecap='round'/>", y + 8),
        "cool" => format!("<path d='M104 {y} q18 8 34 -2' stroke='{dark}' stroke-width='5' fill='none' stroke-linecap='round'/>"),
        _ => format!("<path d='M102 {} q18 16 36 0' stroke='{dark}' stroke-width='5' fill='none' stroke-linecap='round'/>", y - 6),
    }
}

fn character(s: &Sticker) -> String {
    let a = s.accent;
    let dark = "#26221a";
    match s.kind {
        "moon" => format!(
            "<circle cx='46' cy='52' r='4' fill='white'/><circle cx='196' cy='70' r='3' fill='white' opacity='.8'/><circle cx='178' cy='36' r='4' fill='white'/>\
             <path d='M150 34 a72 72 0 1 0 34 118 a58 58 0 1 1 -34 -118z' fill='{a}'/>{}{}",
            eyes(s.expr, 64, 96, 104, dark), mouth(s.expr, 140, dark)),
        "owl" => format!(
            "<ellipse cx='120' cy='112' rx='62' ry='66' fill='{a}'/><ellipse cx='120' cy='138' rx='38' ry='38' fill='white' opacity='.85'/>\
             <path d='M66 66 l-8 -26 30 12 M174 66 l8 -26 -30 12' fill='{a}'/>\
             <circle cx='96' cy='100' r='21' fill='white'/><circle cx='144' cy='100' r='21' fill='white'/>{}\
             <path d='M112 122 h16 l-8 12z' fill='#f59e0b'/><path d='M58 116 q-18 22 2 44 M182 116 q18 22 -2 44' stroke='{a}' stroke-width='14' fill='none' stroke-linecap='round'/>",
            eyes(s.expr, 89, 137, 100, dark)),
        "star" => format!(
            "<path d='M120 26 l22 52 56 6 -42 38 12 55 -48 -28 -48 28 12 -55 -42 -38 56 -6z' fill='{a}' stroke='white' stroke-width='5' stroke-linejoin='round'/>{}{}",
            eyes(s.expr, 96, 130, 104, dark), mouth(s.expr, 138, dark)),
        "robot" => format!(
            "<path d='M120 52 V30' stroke='white' stroke-width='7' stroke-linecap='round'/><circle cx='120' cy='24' r='10' fill='#facc15' stroke='white' stroke-width='4'/>\
             <rect x='52' y='52' width='136' height='118' rx='34' fill='{a}'/>\
             <rect x='38' y='96' width='16' height='36' rx='8' fill='{a}'/><rect x='186' y='96' width='16' height='36' rx='8' fill='{a}'/>{}{}\
             <circle cx='78' cy='142' r='9' fill='#fda4af' opacity='.8'/><circle cx='162' cy='142' r='9' fill='#fda4af' opacity='.8'/>",
            eyes(s.expr, 84, 128, 104, "#123524"), mouth(s.expr, 142, "#123524")),
        "chai" => format!(
            "<path d='M92 66 q-10 -18 0 -34 M122 66 q-10 -18 0 -34 M152 66 q-10 -18 0 -34' stroke='white' stroke-width='7' fill='none' stroke-linecap='round' opacity='.85'/>\
             <path d='M52 84 h128 l-12 84 a14 14 0 0 1 -14 12 H78 a14 14 0 0 1 -14 -12z' fill='{a}'/>\
             <path d='M180 98 q36 6 28 34 q-7 26 -38 24' stroke='white' stroke-width='11' fill='none'/>\
             <ellipse cx='116' cy='84' rx='64' ry='12' fill='#92400e'/>{}{}",
            eyes(s.expr, 84, 126, 126, dark), mouth(s.expr, 158, dark)),
        _ => format!( // cat
            "<path d='M64 84 L56 34 L102 58 M176 84 L184 34 L138 58' fill='{a}' stroke='white' stroke-width='5' stroke-linejoin='round'/>\
             <path d='M70 72 L66 48 L90 60 M170 72 L174 48 L150 60' fill='#fda4af'/>\
             <circle cx='120' cy='118' r='66' fill='{a}'/>{}\
             <path d='M112 132 h16 l-8 10z' fill='#ec4899'/>\
             <path d='M120 142 q-4 10 -16 8 M120 142 q4 10 16 8' stroke='{dark}' stroke-width='4' fill='none' stroke-linecap='round'/>\
             <path d='M52 126 H20 M56 142 l-30 8 M188 126 h32 M184 142 l30 8' stroke='white' stroke-width='4' stroke-linecap='round'/>",
            eyes(s.expr, 84, 128, 112, dark)),
    }
}

/// Full sticker payload: `sticker:data:image/svg+xml;utf8,…`
pub fn sticker_payload(s: &Sticker) -> String {
    let w = (s.label.len() as i32 * 13 + 34).min(210);
    let x = 120 - w / 2;
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 240 240'>\
         <circle cx='120' cy='120' r='117' fill='white'/>\
         <circle cx='120' cy='120' r='108' fill='{}'/>{}\
         <rect x='{x}' y='188' width='{w}' height='34' rx='17' fill='rgba(0,0,0,0.72)'/>\
         <text x='120' y='212' text-anchor='middle' font-size='19' font-weight='800' letter-spacing='1' fill='white' font-family='sans-serif'>{}</text></svg>",
        s.bg, character(s), s.label);
    format!("sticker:data:image/svg+xml;utf8,{}", svg.replace('#', "%23").replace(' ', "%20"))
}

pub fn sticker_preview(s: &Sticker) -> String {
    // Picker thumbnail = same artwork, without the payload prefix.
    sticker_payload(s).trim_start_matches("sticker:").to_string()
}

/// Built-in animated GIFs: (name, payload). Generated 200×200,
/// 16 frames, 11–40 KB each — well inside relay envelope caps.
pub const GIFS: &[(&str, &str)] = &[
    ("Moon Bounce", concat!("gif:data:image/gif;base64,", include_str!("gifs/moon-bounce.b64"))),
    ("Robot Wave", concat!("gif:data:image/gif;base64,", include_str!("gifs/robot-wave.b64"))),
    ("Chai Steam", concat!("gif:data:image/gif;base64,", include_str!("gifs/chai-steam.b64"))),
    ("Cat Blink", concat!("gif:data:image/gif;base64,", include_str!("gifs/cat-blink.b64"))),
    ("Big Love", concat!("gif:data:image/gif;base64,", include_str!("gifs/heart-pulse.b64"))),
    ("Party!", concat!("gif:data:image/gif;base64,", include_str!("gifs/party-confetti.b64"))),
];

pub fn gif_preview(payload: &str) -> &str {
    payload.trim_start_matches("gif:")
}

/// Text-sticker styles for Create sticker (v23): (name, font stack,
/// weight, letter-spacing). Rendered as SVG text so it travels in
/// the encrypted payload like every other sticker.
pub const TEXT_STYLES: &[(&str, &str, &str, &str)] = &[
    ("Bold", "system-ui,sans-serif", "900", "0"),
    ("Round", "'Comic Sans MS','Chalkboard SE',system-ui,sans-serif", "800", "0"),
    ("Script", "'Snell Roundhand','Brush Script MT',cursive", "700", "0"),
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
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
        .replace('"', "&quot;").replace('\'', "&apos;")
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
            if lines.len() == 4 { break; }
        }
    }
    if lines.len() < 4 && !cur.is_empty() { lines.push(cur); }
    if lines.is_empty() { lines.push("✨".into()); }
    lines
}

/// `sticker:` payload for a user-created text sticker.
pub fn text_sticker_payload(text: &str, style: usize, colour: usize, bg: usize) -> String {
    let (_, font, weight, spacing) = TEXT_STYLES[style.min(TEXT_STYLES.len() - 1)];
    let colour = TEXT_COLOURS[colour.min(TEXT_COLOURS.len() - 1)];
    let bg = TEXT_BGS[bg.min(TEXT_BGS.len() - 1)];
    let lines = wrap_text(text.trim());
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
    let size = if longest <= 5 { 54 } else if longest <= 8 { 44 } else if longest <= 11 { 36 } else { 30 };
    let lh = size + 10;
    let start_y = 120 - (lines.len() as i32 * lh) / 2 + size * 3 / 4;
    let tspans: String = lines.iter().enumerate().map(|(i, l)| {
        format!("<tspan x='120' y='{}'>{}</tspan>", start_y + i as i32 * lh, xml_escape(l))
    }).collect();
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 240 240'>\
         <circle cx='120' cy='120' r='117' fill='white'/>\
         <circle cx='120' cy='120' r='108' fill='{bg}'/>\
         <circle cx='46' cy='52' r='4' fill='white' opacity='.9'/>\
         <circle cx='196' cy='70' r='3' fill='white' opacity='.8'/>\
         <circle cx='178' cy='36' r='4' fill='white' opacity='.9'/>\
         <text text-anchor='middle' font-size='{size}' font-weight='{weight}' \
         letter-spacing='{spacing}' fill='{colour}' font-family=\"{font}\" \
         stroke='rgba(0,0,0,0.35)' stroke-width='1.5' paint-order='stroke'>{tspans}</text></svg>");
    format!("sticker:data:image/svg+xml;utf8,{}",
        svg.replace('#', "%23").replace(' ', "%20"))
}
