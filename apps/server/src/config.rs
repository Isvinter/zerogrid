//! The server configuration file.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use core_sync::text::normalize_address;
use serde::Deserialize;

/// Shortest accepted upload key, in characters.
const MIN_KEY_LEN: usize = 32;

/// What can be wrong with the configuration. No variant ever holds the key.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot read {path}: {reason}")]
    Read { path: String, reason: String },
    #[error("invalid configuration: {0}")]
    Invalid(String),
    #[error("missing entry {0:?}")]
    Missing(&'static str),
    #[error("upload_key must have at least {MIN_KEY_LEN} characters")]
    KeyTooShort,
}

/// The settings of `server.toml`.
#[derive(Clone, PartialEq)]
pub struct Config {
    pub listen: SocketAddr,
    pub library: PathBuf,
    pub upload_key: String,
    /// Hours an old version stays available after a newer one arrived.
    pub keep_old_hours: u64,
    /// Uploads are refused if less free space (MB) would remain.
    pub min_free_mb: u64,
    /// Folder of the account database. Without it the server has no accounts.
    pub data: Option<PathBuf>,
    /// The address the server is reached at, as `http://host:port/`.
    pub public_url: Option<String>,
    /// Waking phones through Apple. Without it there is no wake-up.
    pub apple: Option<Apple>,
    /// Voice calls. Without it there are none.
    pub calls: Option<Calls>,
}

/// The section `[calls]`: the relay that carries the sound. The secret is
/// read when the service starts, never here.
#[derive(Clone, Debug, PartialEq)]
pub struct Calls {
    /// The address of the relay as the apps use it, `turn:host:port`.
    pub turn_url: String,
    pub turn_secret_file: PathBuf,
}

/// The section `[apple]`: the key for Apple's push service and the app it
/// wakes. The key itself is read when the service starts, never here.
#[derive(Clone, Debug, PartialEq)]
pub struct Apple {
    pub key_file: PathBuf,
    pub key_id: String,
    pub team_id: String,
    /// The bundle identifier of the app that is woken.
    pub topic: String,
    pub hosts: ApnsHosts,
}

/// Where Apple's push service is reached. Not read from the file: only tests
/// put other addresses here.
#[derive(Clone, Debug, PartialEq)]
pub struct ApnsHosts {
    pub production: String,
    pub sandbox: String,
}

impl Default for ApnsHosts {
    fn default() -> Self {
        ApnsHosts {
            production: "https://api.push.apple.com".into(),
            sandbox: "https://api.sandbox.push.apple.com".into(),
        }
    }
}

// Written by hand so that `{:?}` never prints the upload key.
impl std::fmt::Debug for Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("listen", &self.listen)
            .field("library", &self.library)
            .field("upload_key", &"<redacted>")
            .field("keep_old_hours", &self.keep_old_hours)
            .field("min_free_mb", &self.min_free_mb)
            .field("data", &self.data)
            .field("public_url", &self.public_url)
            .field("apple", &self.apple)
            .field("calls", &self.calls)
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    listen: Option<SocketAddr>,
    library: Option<PathBuf>,
    upload_key: Option<String>,
    keep_old_hours: Option<u64>,
    min_free_mb: Option<u64>,
    data: Option<PathBuf>,
    public_url: Option<String>,
    apple: Option<RawApple>,
    calls: Option<RawCalls>,
}

/// The text of the entry `name`, which must be there and not empty.
fn given(value: Option<String>, name: &'static str) -> Result<String, ConfigError> {
    let value = value.ok_or(ConfigError::Missing(name))?;
    if value.trim().is_empty() {
        return Err(ConfigError::Invalid(format!("{name} is empty")));
    }
    Ok(value)
}

/// The same for a path; in TOML it is text in the first place.
fn given_path(value: Option<PathBuf>, name: &'static str) -> Result<PathBuf, ConfigError> {
    given(value.map(|p| p.to_string_lossy().into_owned()), name).map(PathBuf::from)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawApple {
    key_file: Option<PathBuf>,
    key_id: Option<String>,
    team_id: Option<String>,
    topic: Option<String>,
}

impl RawApple {
    fn check(self) -> Result<Apple, ConfigError> {
        Ok(Apple {
            key_file: given_path(self.key_file, "apple.key_file")?,
            key_id: given(self.key_id, "apple.key_id")?,
            team_id: given(self.team_id, "apple.team_id")?,
            topic: given(self.topic, "apple.topic")?,
            hosts: ApnsHosts::default(),
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCalls {
    turn_url: Option<String>,
    turn_secret_file: Option<PathBuf>,
}

impl RawCalls {
    fn check(self) -> Result<Calls, ConfigError> {
        let turn_url = given(self.turn_url, "calls.turn_url")?;
        if !turn_url.starts_with("turn:") {
            return Err(ConfigError::Invalid(
                "calls.turn_url must begin with \"turn:\"".into(),
            ));
        }
        Ok(Calls {
            turn_url,
            turn_secret_file: given_path(self.turn_secret_file, "calls.turn_secret_file")?,
        })
    }
}

impl Config {
    pub fn parse(toml: &str) -> Result<Config, ConfigError> {
        // The parser error quotes the offending line, which may be the key.
        // Keep only its message, never the source excerpt.
        let raw: RawConfig =
            toml::from_str(toml).map_err(|e| ConfigError::Invalid(e.message().to_string()))?;
        let upload_key = raw.upload_key.ok_or(ConfigError::Missing("upload_key"))?;
        if upload_key.chars().count() < MIN_KEY_LEN {
            return Err(ConfigError::KeyTooShort);
        }
        let public_url = raw
            .public_url
            .map(|url| {
                normalize_address(&url)
                    .ok_or_else(|| ConfigError::Invalid("public_url is not an address".into()))
            })
            .transpose()?;
        let apple = raw.apple.map(RawApple::check).transpose()?;
        let calls = raw.calls.map(RawCalls::check).transpose()?;
        Ok(Config {
            listen: raw
                .listen
                .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 8770))),
            library: raw.library.ok_or(ConfigError::Missing("library"))?,
            upload_key,
            keep_old_hours: raw.keep_old_hours.unwrap_or(24),
            min_free_mb: raw.min_free_mb.unwrap_or(1024),
            data: raw.data,
            public_url,
            apple,
            calls,
        })
    }

    pub fn load(path: &Path) -> Result<Config, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(|e| ConfigError::Read {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        Config::parse(&text)
    }
}

/// No system randomness was available.
#[derive(Debug, thiserror::Error)]
#[error("no system randomness available")]
pub struct KeyError;

/// A fresh upload key: 32 random bytes as 64 hexadecimal characters.
pub fn new_key() -> Result<String, KeyError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| KeyError)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef";

    fn with_key(extra: &str) -> String {
        format!("library = \"/tmp/lib\"\nupload_key = \"{KEY}\"\n{extra}")
    }

    #[test]
    fn defaults_apply() {
        let c = Config::parse(&with_key("")).unwrap();
        assert_eq!(c.listen.to_string(), "127.0.0.1:8770");
        assert_eq!((c.keep_old_hours, c.min_free_mb), (24, 1024));
        assert_eq!(c.library, PathBuf::from("/tmp/lib"));
        assert_eq!(c.upload_key, KEY);
        assert_eq!((c.data, c.public_url), (None, None));
    }

    #[test]
    fn data_and_public_url_are_read() {
        let c = Config::parse(&with_key(
            "data = \"/tmp/data\"\npublic_url = \"10.8.0.1:8770\"",
        ))
        .unwrap();
        assert_eq!(c.data, Some(PathBuf::from("/tmp/data")));
        assert_eq!(c.public_url.as_deref(), Some("http://10.8.0.1:8770/"));
    }

    #[test]
    fn empty_public_url_is_invalid() {
        assert!(matches!(
            Config::parse(&with_key("public_url = \"\"")),
            Err(ConfigError::Invalid(_))
        ));
    }

    const APPLE: &str = "[apple]\nkey_file = \"/etc/zerogrid/AuthKey_ABC.p8\"\n\
                         key_id = \"ABC123DEFG\"\nteam_id = \"TEAM456789\"\n\
                         topic = \"de.zeibig.zerogrid.trail\"\n";

    #[test]
    fn apple_is_read() {
        let c = Config::parse(&with_key(APPLE)).unwrap();
        assert_eq!(
            c.apple,
            Some(Apple {
                key_file: PathBuf::from("/etc/zerogrid/AuthKey_ABC.p8"),
                key_id: "ABC123DEFG".into(),
                team_id: "TEAM456789".into(),
                topic: "de.zeibig.zerogrid.trail".into(),
                hosts: ApnsHosts {
                    production: "https://api.push.apple.com".into(),
                    sandbox: "https://api.sandbox.push.apple.com".into(),
                },
            })
        );
        assert_eq!(Config::parse(&with_key("")).unwrap().apple, None);
    }

    #[test]
    fn apple_must_be_complete() {
        let fields = ["key_file", "key_id", "team_id", "topic"];
        for (field, name) in fields.into_iter().zip([
            "apple.key_file",
            "apple.key_id",
            "apple.team_id",
            "apple.topic",
        ]) {
            let with = |line: Option<&str>| -> String {
                APPLE
                    .lines()
                    .filter_map(|l| match l.starts_with(&format!("{field} =")) {
                        true => line.map(str::to_string),
                        false => Some(l.to_string()),
                    })
                    .map(|l| format!("{l}\n"))
                    .collect()
            };
            match Config::parse(&with_key(&with(None))) {
                Err(ConfigError::Missing(missing)) => assert_eq!(missing, name),
                other => panic!("{field}: {other:?}"),
            }
            let empty = with(Some(&format!("{field} = \" \"")));
            assert!(
                matches!(
                    Config::parse(&with_key(&empty)),
                    Err(ConfigError::Invalid(_))
                ),
                "{field} empty"
            );
        }
        // The hosts are for tests only, never read from the file.
        let hosts =
            format!("{APPLE}hosts = {{ production = \"http://x\", sandbox = \"http://y\" }}");
        assert!(Config::parse(&with_key(&hosts)).is_err());
    }

    const CALLS: &str = "[calls]\nturn_url = \"turn:192.0.2.1:3478?transport=udp\"\n\
                         turn_secret_file = \"/etc/zerogrid/turn-secret\"\n";

    #[test]
    fn calls_is_read() {
        let c = Config::parse(&with_key(CALLS)).unwrap();
        assert_eq!(
            c.calls,
            Some(Calls {
                turn_url: "turn:192.0.2.1:3478?transport=udp".into(),
                turn_secret_file: PathBuf::from("/etc/zerogrid/turn-secret"),
            })
        );
        assert_eq!(Config::parse(&with_key("")).unwrap().calls, None);
    }

    #[test]
    fn calls_must_be_complete() {
        let both = [
            ("turn_url", "turn:192.0.2.1:3478"),
            ("turn_secret_file", "/x"),
        ];
        for (index, (field, _)) in both.into_iter().enumerate() {
            let with = |value: Option<&str>| {
                let mut toml = String::from("[calls]\n");
                for (i, (name, right)) in both.into_iter().enumerate() {
                    if let Some(value) = if i == index { value } else { Some(right) } {
                        toml.push_str(&format!("{name} = \"{value}\"\n"));
                    }
                }
                Config::parse(&with_key(&toml)).unwrap_err().to_string()
            };
            assert_eq!(with(None), format!("missing entry \"calls.{field}\""));
            assert!(with(Some(" ")).ends_with(&format!("calls.{field} is empty")));
        }
        for address in ["192.0.2.1:3478", "turns:192.0.2.1", "http://192.0.2.1"] {
            let toml = format!("[calls]\nturn_url = \"{address}\"\nturn_secret_file = \"/x\"\n");
            assert!(
                matches!(
                    Config::parse(&with_key(&toml)),
                    Err(ConfigError::Invalid(reason)) if reason.contains("calls.turn_url")
                ),
                "{address}"
            );
        }
        let unknown = format!("{CALLS}secret = \"x\"\n");
        assert!(Config::parse(&with_key(&unknown)).is_err());
    }

    #[test]
    fn debug_hides_nothing_secret_but_names_the_key_file() {
        let config = Config::parse(&with_key(APPLE)).unwrap();
        let shown = format!("{config:?}");
        assert!(shown.contains("/etc/zerogrid/AuthKey_ABC.p8"), "{shown}");
        assert!(!shown.contains(KEY), "{shown}");
    }

    #[test]
    fn entries_override_defaults() {
        let c = Config::parse(&with_key(
            "listen = \"0.0.0.0:9000\"\nkeep_old_hours = 1\nmin_free_mb = 5",
        ))
        .unwrap();
        assert_eq!(c.listen.to_string(), "0.0.0.0:9000");
        assert_eq!((c.keep_old_hours, c.min_free_mb), (1, 5));
    }

    #[test]
    fn short_key_is_rejected() {
        let toml = format!("library = \"/x\"\nupload_key = \"{}\"", &KEY[..31]);
        assert!(matches!(
            Config::parse(&toml),
            Err(ConfigError::KeyTooShort)
        ));
    }

    #[test]
    fn missing_library_is_rejected() {
        let toml = format!("upload_key = \"{KEY}\"");
        assert!(matches!(
            Config::parse(&toml),
            Err(ConfigError::Missing("library"))
        ));
    }

    #[test]
    fn missing_key_is_rejected() {
        assert!(matches!(
            Config::parse("library = \"/x\""),
            Err(ConfigError::Missing("upload_key"))
        ));
    }

    #[test]
    fn unknown_entry_is_rejected() {
        let err = Config::parse(&with_key("lissten = \"1.2.3.4:5\"")).unwrap_err();
        assert!(err.to_string().contains("lissten"), "{err}");
    }

    #[test]
    fn error_never_shows_the_key() {
        let secret = "SECRETSECRETSECRETSECRETSECRETSECRET";
        let cases = [
            // key of the wrong type, unknown entry next to it, bad address
            format!("library = \"/x\"\nupload_key = 12{secret}"),
            format!("library = \"/x\"\nupload_key = \"{secret}\"\nlissten = 1"),
            format!("library = \"/x\"\nupload_key = \"{secret}\"\nlisten = \"nope\""),
            format!("library = \"/x\"\nupload_key = \"{secret}\"\nkeep_old_hours = \"x\""),
            format!("upload_key = \"{secret}\""),
            "library = \"/x\"\nupload_key = \"SECRET\"".to_string(),
        ];
        for toml in cases {
            if let Err(err) = Config::parse(&toml) {
                let shown = format!("{err} {err:?}");
                assert!(!shown.contains("SECRET"), "{shown}");
            }
        }
    }

    #[test]
    fn debug_output_hides_the_key() {
        let config = Config::parse(&with_key("")).unwrap();
        assert!(!format!("{config:?}").contains(KEY));
        assert!(!format!("{config:#?}").contains(KEY));
    }

    #[test]
    fn example_file_does_not_pass_with_its_placeholder_key() {
        let example = include_str!("../server.example.toml");
        assert!(matches!(
            Config::parse(example),
            Err(ConfigError::KeyTooShort)
        ));
    }

    #[test]
    fn example_file_names_calls() {
        let example = include_str!("../server.example.toml").replace("replace-me", KEY);
        assert_eq!(Config::parse(&example).unwrap().calls, None);
        let (before, section) = example.split_once("# [calls]\n").unwrap();
        let section = section.replace("# ", "");
        let calls = Config::parse(&format!("{before}[calls]\n{section}"))
            .unwrap()
            .calls
            .unwrap();
        assert!(calls.turn_url.ends_with(":3478?transport=udp"));
        assert_eq!(
            calls.turn_secret_file,
            PathBuf::from("/etc/zerogrid/turn-secret")
        );
    }

    #[test]
    fn new_key_is_64_hex_and_differs() {
        let (a, b) = (new_key().unwrap(), new_key().unwrap());
        assert_eq!(a.len(), 64);
        assert!(
            a.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        );
        assert_ne!(a, b);
    }

    #[test]
    fn load_reads_a_file_and_names_a_missing_one() {
        let dir = std::env::temp_dir().join(format!("zg-server-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("server.toml");
        std::fs::write(&file, with_key("")).unwrap();
        assert_eq!(Config::load(&file).unwrap().upload_key, KEY);
        let err = Config::load(&dir.join("absent.toml")).unwrap_err();
        assert!(err.to_string().contains("absent.toml"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
