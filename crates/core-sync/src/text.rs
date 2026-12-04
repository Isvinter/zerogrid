//! Normalisation of what people type: passwords, login names, device names, codes, addresses.

use unicode_normalization::UnicodeNormalization;

pub const MIN_PASSWORD_CHARS: usize = 8;
pub const MAX_PASSWORD_BYTES: usize = 1024;
pub const CODE_LEN: usize = 12;
pub const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// NFC; nothing is trimmed. `None` if shorter than 8 characters or longer than 1024 bytes.
pub fn normalize_password(input: &str) -> Option<String> {
    let nfc: String = input.nfc().collect();
    if nfc.chars().count() < MIN_PASSWORD_CHARS || nfc.len() > MAX_PASSWORD_BYTES {
        return None;
    }
    Some(nfc)
}

/// Trimmed and lower-cased; `None` unless 2..=32 of `[a-z0-9._-]`.
pub fn normalize_login(input: &str) -> Option<String> {
    let login = input.trim().to_lowercase();
    let valid_chars = login
        .chars()
        .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '.' | '_' | '-'));
    // All characters are ASCII when `valid_chars` holds, so the byte length is the character count.
    (valid_chars && (2..=32).contains(&login.len())).then_some(login)
}

/// Trimmed; `None` unless 1..=64 characters and free of control characters.
pub fn normalize_name(input: &str) -> Option<String> {
    let name = input.trim();
    let len = name.chars().count();
    ((1..=64).contains(&len) && !name.chars().any(char::is_control)).then(|| name.to_owned())
}

/// Upper-cased, hyphens and whitespace removed; `None` unless 12 characters of the alphabet.
pub fn normalize_code(input: &str) -> Option<String> {
    let code: String = input
        .chars()
        .filter(|c| *c != '-' && !c.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect();
    let valid = code.len() == CODE_LEN && code.bytes().all(|b| CODE_ALPHABET.contains(&b));
    valid.then_some(code)
}

/// `XXXX-XXXX-XXXX`.
pub fn display_code(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    chars
        .chunks(4)
        .map(|chunk| chunk.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("-")
}

/// `http://host:port/`: scheme added if missing, path dropped, one trailing slash.
/// Scheme and host are lower-cased. `None` if there is no host, the scheme is not
/// http or https, or the address carries a user name (`user@host`).
pub fn normalize_address(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let (scheme, rest) = if let Some(rest) = strip_scheme(trimmed, "http://") {
        ("http", rest)
    } else if let Some(rest) = strip_scheme(trimmed, "https://") {
        ("https", rest)
    } else if trimmed.contains("://") {
        return None;
    } else {
        ("http", trimmed)
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if host.is_empty() || host.contains('@') || host.chars().any(char::is_whitespace) {
        return None;
    }
    Some(format!("{scheme}://{}/", host.to_lowercase()))
}

/// `input` without `prefix`, which may be written in any case.
fn strip_scheme<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let head = input.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &input[prefix.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_is_nfc() {
        let decomposed = normalize_password("pa\u{0308}ssword1");
        assert!(decomposed.is_some());
        assert_eq!(decomposed, normalize_password("p\u{00e4}ssword1"));
    }

    #[test]
    fn password_keeps_spaces_and_counts_characters() {
        assert_eq!(normalize_password(" 1234567").as_deref(), Some(" 1234567"));
        assert_eq!(normalize_password("äöüäöüä"), None);
        assert_eq!(
            normalize_password(&"a".repeat(1024)).map(|p| p.len()),
            Some(1024)
        );
        assert_eq!(normalize_password(&"a".repeat(1025)), None);
    }

    #[test]
    fn login_is_trimmed_and_lowered() {
        assert_eq!(normalize_login(" Alex ").as_deref(), Some("alex"));
        assert_eq!(normalize_login("a"), None);
        assert_eq!(normalize_login("al ex"), None);
        assert_eq!(normalize_login("älex"), None);
        assert_eq!(normalize_login(&"a".repeat(32)).map(|l| l.len()), Some(32));
        assert_eq!(normalize_login(&"a".repeat(33)), None);
    }

    #[test]
    fn name_is_trimmed_and_free_of_control_characters() {
        assert_eq!(
            normalize_name("  Kim's phone ").as_deref(),
            Some("Kim's phone")
        );
        assert_eq!(normalize_name("   "), None);
        assert_eq!(normalize_name("a\nb"), None);
        assert_eq!(
            normalize_name(&"ä".repeat(64)).map(|n| n.chars().count()),
            Some(64)
        );
        assert_eq!(normalize_name(&"ä".repeat(65)), None);
    }

    #[test]
    fn code_forgives_case_and_hyphens() {
        assert_eq!(
            normalize_code("abcd-efgh 2345").as_deref(),
            Some("ABCDEFGH2345")
        );
        assert_eq!(normalize_code("ABCD-EFGH-234O"), None);
        assert_eq!(normalize_code("ABCDEFGH234"), None);
        assert_eq!(normalize_code("ABCDEFGH23456"), None);
    }

    #[test]
    fn code_is_displayed_in_groups() {
        assert_eq!(display_code("ABCDEFGH2345"), "ABCD-EFGH-2345");
    }

    #[test]
    fn address_forms_are_equal() {
        let want = Some("http://10.8.0.1:8770/".to_owned());
        for form in [
            "10.8.0.1:8770",
            "http://10.8.0.1:8770",
            " http://10.8.0.1:8770/ ",
            "http://10.8.0.1:8770/catalog.json",
        ] {
            assert_eq!(normalize_address(form), want, "{form}");
        }
        assert_eq!(
            normalize_address("https://example.org").as_deref(),
            Some("https://example.org/")
        );
        assert_eq!(normalize_address(""), None);
        assert_eq!(normalize_address("http://"), None);
    }

    #[test]
    fn address_scheme_and_host_ignore_case() {
        let want = Some("http://host:8770/".to_owned());
        for form in ["HTTP://host:8770", "Http://Host:8770/", "http://HOST:8770"] {
            assert_eq!(normalize_address(form), want, "{form}");
        }
        assert_eq!(
            normalize_address("HTTPS://Example.ORG/Path").as_deref(),
            Some("https://example.org/")
        );
    }

    #[test]
    fn address_with_userinfo_or_other_scheme_is_refused() {
        assert_eq!(normalize_address("http://user@host:8770"), None);
        assert_eq!(normalize_address("user:pw@host:8770/"), None);
        assert_eq!(normalize_address("ftp://host"), None);
    }
}
