//! Whom the installed maps ask to be named.

use core_maps::RegionStore;

/// The lines of the maps that are switched on, each once, as plain text.
pub(super) fn credit(store: &RegionStore) -> Option<String> {
    let mut lines: Vec<String> = Vec::new();
    for region in store.installed().iter().filter(|region| region.enabled) {
        for line in region.manifest.attribution.iter().map(|line| plain(line)) {
            if !line.is_empty() && !lines.contains(&line) {
                lines.push(line);
            }
        }
    }
    (!lines.is_empty()).then(|| lines.join(" · "))
}

/// Without markup, which other maps have for their links.
fn plain(line: &str) -> String {
    let mut text = String::new();
    let mut rest = line;
    while let Some((before, tag)) = rest.split_once('<') {
        text.push_str(before);
        match tag.split_once('>') {
            Some((_, after)) => rest = after,
            // No tag at all.
            None => {
                text.push('<');
                rest = tag;
            }
        }
    }
    text.push_str(rest);
    signs(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// With characters in place of what stands for them, as "&amp;" or "&#38;". What is none
/// stays.
fn signs(line: &str) -> String {
    let mut text = String::new();
    let mut rest = line;
    while let Some((before, after)) = rest.split_once('&') {
        text.push_str(before);
        let sign = after.split_once(';');
        let sign = sign.and_then(|(name, after)| Some((sign_of(name)?, after)));
        (text, rest) = match sign {
            Some((sign, after)) => (text + sign.encode_utf8(&mut [0; 4]), after),
            None => (text + "&", after),
        };
    }
    text + rest
}

fn sign_of(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let hex = number.strip_prefix(['x', 'X']);
        let number = match hex {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        return char::from_u32(number.ok()?).filter(|sign| !sign.is_control());
    }
    let signs = [
        ("amp", '&'),
        ("lt", '<'),
        ("gt", '>'),
        ("quot", '"'),
        ("apos", '\''),
        ("nbsp", ' '),
        ("copy", '©'),
        ("reg", '®'),
        ("trade", '™'),
        ("middot", '·'),
        ("bull", '•'),
        ("ndash", '–'),
        ("mdash", '—'),
        ("auml", 'ä'),
        ("ouml", 'ö'),
        ("uuml", 'ü'),
        ("Auml", 'Ä'),
        ("Ouml", 'Ö'),
        ("Uuml", 'Ü'),
        ("szlig", 'ß'),
    ];
    let mut signs = signs.into_iter();
    signs
        .find(|(known, _)| *known == name)
        .map(|(_, sign)| sign)
}
