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
    let signs = [
        ("&copy;", "©"),
        ("&nbsp;", " "),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ];
    let text = signs
        .iter()
        .fold(text, |text, (sign, is)| text.replace(sign, is));
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
