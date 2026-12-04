//! Code links: `zerogrid://invite?v=1[&server=…]&code=…` and `zerogrid://login?v=1&server=…&code=…`.

use crate::text::normalize_code;

#[derive(Clone, PartialEq)]
pub enum CodeLink {
    Invite {
        server: Option<String>,
        code: String,
    },
    Login {
        server: String,
        code: String,
    },
}

// The codes are secrets: keep them out of any `Debug` output.
impl std::fmt::Debug for CodeLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invite { server, .. } => f
                .debug_struct("Invite")
                .field("server", server)
                .field("code", &"<redacted>")
                .finish(),
            Self::Login { server, .. } => f
                .debug_struct("Login")
                .field("server", server)
                .field("code", &"<redacted>")
                .finish(),
        }
    }
}

pub fn parse_code_link(text: &str) -> Option<CodeLink> {
    let rest = text.trim().strip_prefix("zerogrid://")?;
    let (kind, query) = rest.split_once('?')?;
    let mut version = None;
    let mut server = None;
    let mut code = None;
    for pair in query.split('&') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "v" => version = Some(value),
            "server" => server = Some(percent_decode(value)?),
            "code" => code = Some(normalize_code(value)?),
            _ => {}
        }
    }
    if version != Some("1") {
        return None;
    }
    let code = code?;
    match kind {
        "invite" => Some(CodeLink::Invite { server, code }),
        "login" => Some(CodeLink::Login {
            server: server?,
            code,
        }),
        _ => None,
    }
}

pub fn invite_link(server: Option<&str>, code: &str) -> String {
    match server {
        Some(server) => format!(
            "zerogrid://invite?v=1&server={}&code={code}",
            percent_encode(server)
        ),
        None => format!("zerogrid://invite?v=1&code={code}"),
    }
}

pub fn login_link(server: &str, code: &str) -> String {
    format!(
        "zerogrid://login?v=1&server={}&code={code}",
        percent_encode(server)
    )
}

/// Everything but the unreserved characters is written as `%XX`.
fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_round_trip() {
        let link = login_link("http://10.8.0.1:8770/", "ABCDEFGH2345");
        assert_eq!(
            parse_code_link(&link),
            Some(CodeLink::Login {
                server: "http://10.8.0.1:8770/".into(),
                code: "ABCDEFGH2345".into()
            })
        );
        let link = invite_link(Some("http://10.8.0.1:8770/"), "ABCDEFGH2345");
        assert_eq!(
            parse_code_link(&link),
            Some(CodeLink::Invite {
                server: Some("http://10.8.0.1:8770/".into()),
                code: "ABCDEFGH2345".into()
            })
        );
        let link = invite_link(None, "ABCDEFGH2345");
        assert_eq!(
            parse_code_link(&link),
            Some(CodeLink::Invite {
                server: None,
                code: "ABCDEFGH2345".into()
            })
        );
    }

    #[test]
    fn foreign_or_incomplete_links_are_rejected() {
        assert_eq!(
            parse_code_link("zerogrid://pair?v=1&code=ABCDEFGH2345"),
            None
        );
        assert_eq!(
            parse_code_link("http://10.8.0.1:8770/?v=1&code=ABCDEFGH2345"),
            None
        );
        assert_eq!(
            parse_code_link("zerogrid://invite?v=2&code=ABCDEFGH2345"),
            None
        );
        assert_eq!(parse_code_link("zerogrid://invite?v=1"), None);
        assert_eq!(parse_code_link("zerogrid://invite?v=1&code=SHORT"), None);
        assert_eq!(
            parse_code_link("zerogrid://login?v=1&code=ABCDEFGH2345"),
            None
        );
    }

    #[test]
    fn debug_hides_the_code() {
        let link = invite_link(None, "ABCDEFGH2345");
        let parsed = parse_code_link(&link);
        assert!(!format!("{parsed:?}").contains("ABCDEFGH2345"));
    }
}
