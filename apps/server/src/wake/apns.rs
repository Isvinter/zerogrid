//! The way to Apple's push service: a signed token and one request per
//! wake-up.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use rustls::pki_types::PrivatePkcs8KeyDer;
use rustls::pki_types::pem::PemObject;
use serde::Deserialize;

use crate::config::{ApnsHosts, Apple};

/// Apple accepts a token for an hour and refuses one renewed more often than
/// every 20 minutes.
const TOKEN_LIFE_S: i64 = 50 * 60;
/// How long Apple keeps a wake-up for a phone that is off.
const KEEP_AT_APPLE_S: i64 = 7 * 24 * 3600;
/// The longest wait for Apple's answer, connecting included.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(20);
/// The same for a call, which rings for 45 s only.
const CALL_TIMEOUT: Duration = Duration::from_secs(8);
/// While Apple is asked to ring, its connection is checked this often, and
/// given up when nothing comes back for [`CHECK_TIMEOUT`]. So the next try
/// goes over a new one. Not while nothing is asked: a connection that died
/// meanwhile costs the first try only.
const CHECK_EVERY: Duration = Duration::from_secs(2);
const CHECK_TIMEOUT: Duration = Duration::from_secs(3);

/// Signs the tokens Apple asks for. Holds the key, so it has no `Debug`.
pub(crate) struct Signer {
    key: EcdsaKeyPair,
    key_id: String,
    team_id: String,
    rng: SystemRandom,
    /// The last token and when it was made.
    last: Mutex<Option<(i64, String)>>,
}

impl Signer {
    /// Reads the key of `apple.key_file`. The error names the file, never
    /// what is in it.
    pub(crate) fn load(apple: &Apple) -> io::Result<Signer> {
        let path = apple.key_file.display();
        let text = std::fs::read(&apple.key_file).map_err(|e| {
            io::Error::new(e.kind(), format!("cannot read the Apple key {path}: {e}"))
        })?;
        let invalid = || {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{path} is not an Apple key (a P-256 key in PKCS#8 PEM)"),
            )
        };
        let der = PrivatePkcs8KeyDer::from_pem_slice(&text).map_err(|_| invalid())?;
        let rng = SystemRandom::new();
        let key = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            der.secret_pkcs8_der(),
            &rng,
        )
        .map_err(|_| invalid())?;
        Ok(Signer {
            key,
            key_id: apple.key_id.clone(),
            team_id: apple.team_id.clone(),
            rng,
            last: Mutex::new(None),
        })
    }

    /// The token for `authorization: bearer`, made anew after 50 minutes.
    /// Should signing ever fail, the token is empty and Apple refuses it.
    pub(crate) fn token(&self, now_s: i64) -> String {
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((made, token)) = last.as_ref()
            && (*made..*made + TOKEN_LIFE_S).contains(&now_s)
        {
            return token.clone();
        }
        let header = serde_json::json!({ "alg": "ES256", "kid": self.key_id });
        let claims = serde_json::json!({ "iss": self.team_id, "iat": now_s });
        let signed = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(header.to_string()),
            URL_SAFE_NO_PAD.encode(claims.to_string())
        );
        let Ok(signature) = self.key.sign(&self.rng, signed.as_bytes()) else {
            return String::new();
        };
        let token = format!("{signed}.{}", URL_SAFE_NO_PAD.encode(signature.as_ref()));
        *last = Some((now_s, token.clone()));
        token
    }
}

/// A phone to wake.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) token: String,
    /// Installed from Xcode: Apple's test environment.
    pub(crate) sandbox: bool,
}

// Written by hand so that `{:?}` never prints the device token.
impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Target")
            .field("token", &"<redacted>")
            .field("sandbox", &self.sandbox)
            .finish()
    }
}

/// What to wake a phone for.
#[derive(Clone, Copy)]
pub(crate) enum Push<'a> {
    /// „Neue Nachricht“, with `wake` for the app to fetch the preview with.
    Message { wake: &'a str },
    /// A call rings. Apple learns nothing else: the app asks the server.
    Call,
}

/// What became of one wake-up. The texts are safe to log: status and
/// Apple's reason, or what failed on the way, never the device token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Done,
    /// The device token is no longer valid: forget it.
    Gone(String),
    /// Trying again would not help.
    Refused(String),
    /// Apple is busy or out of reach: try again later.
    Later(String),
}

/// What failed on the way to Apple. The error itself is never shown: it
/// names the address, which holds the device token.
fn on_the_way(e: &reqwest::Error) -> Sent {
    match e.is_timeout() {
        true => Sent::Later("timeout".into()),
        false => Sent::Later("no connection".into()),
    }
}

/// Apple's push service, reached over HTTP/2.
pub(crate) struct Apns {
    client: reqwest::Client,
    /// The same with connections of its own, so that a call does not wait
    /// for a connection on which messages hang.
    for_calls: reqwest::Client,
    signer: Signer,
    topic: String,
    hosts: ApnsHosts,
}

/// The body of Apple's error answers.
#[derive(Deserialize)]
struct Answer {
    reason: String,
}

impl Apns {
    pub(crate) fn new(apple: &Apple, signer: Signer) -> io::Result<Apns> {
        Apns::with_timeouts(apple, signer, ANSWER_TIMEOUT, CALL_TIMEOUT)
    }

    fn with_timeouts(
        apple: &Apple,
        signer: Signer,
        for_messages: Duration,
        for_calls: Duration,
    ) -> io::Result<Apns> {
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let mut tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_root_certificates(roots)
            .with_no_client_auth();
        tls.alpn_protocols = vec![b"h2".to_vec()];
        // HTTP/2 also without TLS: the stand-in for Apple in tests speaks it
        // over plain TCP, without negotiating.
        let client = |timeout| {
            reqwest::Client::builder()
                .tls_backend_preconfigured(tls.clone())
                .http2_prior_knowledge()
                .no_proxy()
                .timeout(timeout)
        };
        let for_calls = client(for_calls)
            .http2_keep_alive_interval(CHECK_EVERY)
            .http2_keep_alive_timeout(CHECK_TIMEOUT);
        Ok(Apns {
            client: client(for_messages).build().map_err(io::Error::other)?,
            for_calls: for_calls.build().map_err(io::Error::other)?,
            signer,
            topic: apple.topic.clone(),
            hosts: apple.hosts.clone(),
        })
    }

    /// The app id Apple delivers to.
    pub(crate) fn topic(&self) -> &str {
        &self.topic
    }

    /// Asks Apple to wake `device` for `push`. Never fails: every outcome is
    /// a `Sent`.
    pub(crate) async fn send(&self, device: &Target, push: Push<'_>, now_s: i64) -> Sent {
        let host = match device.sandbox {
            true => &self.hosts.sandbox,
            false => &self.hosts.production,
        };
        let url = format!("{}/3/device/{}", host.trim_end_matches('/'), device.token);
        let (client, kind, topic, expires, body) = match push {
            Push::Message { wake } => (
                &self.client,
                "alert",
                self.topic.clone(),
                now_s + KEEP_AT_APPLE_S,
                serde_json::json!({
                    "aps": {
                        "alert": { "title": "ZeroGrid", "body": "Neue Nachricht" },
                        "sound": "default",
                        "mutable-content": 1
                    },
                    "wake": wake
                }),
            ),
            // Now or never: a phone that is off must not ring later.
            Push::Call => (
                &self.for_calls,
                "voip",
                format!("{}.voip", self.topic),
                0,
                serde_json::json!({ "aps": {} }),
            ),
        };
        // The error of a request names its address, which holds the device
        // token: it is never shown, only told apart.
        let response = client
            .post(url)
            .header(
                "authorization",
                format!("bearer {}", self.signer.token(now_s)),
            )
            .header("apns-topic", topic)
            .header("apns-push-type", kind)
            .header("apns-priority", "10")
            .header("apns-expiration", expires.to_string())
            .body(body.to_string())
            .send()
            .await;
        let response = match response {
            Ok(response) => response,
            Err(e) => return on_the_way(&e),
        };
        let status = response.status().as_u16();
        if status == 200 {
            return Sent::Done;
        }
        // A body that breaks off is a failed connection, not a refusal.
        let body = match response.bytes().await {
            Ok(body) => body,
            Err(e) => return on_the_way(&e),
        };
        let reason = serde_json::from_slice::<Answer>(&body)
            .ok()
            .map(|a| a.reason);
        // Apple's reasons are short words; anything else is not shown.
        let reason =
            reason.filter(|r| r.len() <= 64 && r.chars().all(|c| c.is_ascii_alphanumeric()));
        let told = match &reason {
            Some(reason) => format!("{status} {reason}"),
            None => status.to_string(),
        };
        match (status, reason.as_deref()) {
            (410, _) | (400, Some("BadDeviceToken" | "DeviceTokenNotForTopic")) => Sent::Gone(told),
            (429 | 500..=599, _) => Sent::Later(told),
            _ => Sent::Refused(told),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    use base64::Engine;
    use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
    use ring::rand::SystemRandom;
    use ring::signature::{
        ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, Ed25519KeyPair,
        KeyPair, UnparsedPublicKey,
    };
    use serde_json::{Value, json};

    use super::*;
    use crate::config::ApnsHosts;
    use crate::testing::{FakeAnswer, FakeApple};

    const KEY_ID: &str = "KEYID12345";
    const TEAM_ID: &str = "TEAMID6789";
    const TOPIC: &str = "de.zeibig.zerogrid.trail";
    const DEVICE: &str = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
    const WAKE: &str = "00112233445566778899aabbccddeeff";
    const MESSAGE: Push<'_> = Push::Message { wake: WAKE };
    const NOW: i64 = 1_800_000_000;

    fn pem(der: &[u8]) -> String {
        let text = STANDARD.encode(der);
        let lines: Vec<&str> = text
            .as_bytes()
            .chunks(64)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect();
        format!(
            "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
            lines.join("\n")
        )
    }

    /// A fresh P-256 key in a file of `dir`, its public half, and `[apple]`
    /// pointing at it and at `hosts`.
    fn apple(dir: &Path, hosts: ApnsHosts) -> (Apple, Vec<u8>) {
        let pkcs8 =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
                .unwrap();
        let pair = EcdsaKeyPair::from_pkcs8(
            &ECDSA_P256_SHA256_FIXED_SIGNING,
            pkcs8.as_ref(),
            &SystemRandom::new(),
        )
        .unwrap();
        let key_file = dir.join("AuthKey_TEST.p8");
        std::fs::write(&key_file, pem(pkcs8.as_ref())).unwrap();
        let apple = Apple {
            key_file,
            key_id: KEY_ID.into(),
            team_id: TEAM_ID.into(),
            topic: TOPIC.into(),
            hosts,
        };
        (apple, pair.public_key().as_ref().to_vec())
    }

    fn hosts(production: &FakeApple, sandbox: &FakeApple) -> ApnsHosts {
        ApnsHosts {
            production: production.url.clone(),
            sandbox: sandbox.url.clone(),
        }
    }

    fn apns(apple: &Apple) -> Apns {
        Apns::new(apple, Signer::load(apple).unwrap()).unwrap()
    }

    fn device(sandbox: bool) -> Target {
        Target {
            token: DEVICE.into(),
            sandbox,
        }
    }

    fn part(token: &str, i: usize) -> Vec<u8> {
        URL_SAFE_NO_PAD
            .decode(token.split('.').nth(i).unwrap())
            .unwrap()
    }

    #[tokio::test]
    async fn the_request_is_exactly_this() {
        let fake = FakeApple::start().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (apple, _) = apple(dir.path(), hosts(&fake, &fake));
        let apns = apns(&apple);
        assert_eq!(apns.send(&device(false), MESSAGE, NOW).await, Sent::Done);

        let requests = fake.requests();
        assert_eq!(requests.len(), 1);
        let r = &requests[0];
        assert_eq!(r.path, format!("/3/device/{DEVICE}"));
        assert_eq!(r.header("apns-topic"), Some(TOPIC));
        assert_eq!(r.header("apns-push-type"), Some("alert"));
        assert_eq!(r.header("apns-priority"), Some("10"));
        assert_eq!(
            r.header("apns-expiration"),
            Some((NOW + 604_800).to_string().as_str())
        );
        assert_eq!(r.header("apns-collapse-id"), None);
        let bearer = r.header("authorization").unwrap();
        let token = bearer.strip_prefix("bearer ").unwrap();
        let claims: Value = serde_json::from_slice(&part(token, 1)).unwrap();
        assert_eq!(claims, json!({ "iss": TEAM_ID, "iat": NOW }));
        let body: Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(
            body,
            json!({
                "aps": {
                    "alert": { "title": "ZeroGrid", "body": "Neue Nachricht" },
                    "sound": "default",
                    "mutable-content": 1
                },
                "wake": WAKE
            })
        );
    }

    #[tokio::test]
    async fn a_call_push_tells_nothing() {
        let fake = FakeApple::start().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (apple, _) = apple(dir.path(), hosts(&fake, &fake));
        let apns = apns(&apple);
        assert_eq!(apns.send(&device(false), Push::Call, NOW).await, Sent::Done);

        let requests = fake.requests();
        assert_eq!(requests.len(), 1);
        let r = &requests[0];
        assert_eq!(r.path, format!("/3/device/{DEVICE}"));
        let mut told: Vec<(&str, &str)> = r
            .headers
            .iter()
            .filter(|(name, _)| name.starts_with("apns-"))
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        told.sort_unstable();
        assert_eq!(
            told,
            [
                ("apns-expiration", "0"),
                ("apns-priority", "10"),
                ("apns-push-type", "voip"),
                ("apns-topic", "de.zeibig.zerogrid.trail.voip"),
            ]
        );
        assert_eq!(r.body, br#"{"aps":{}}"#);
    }

    #[tokio::test]
    async fn the_token_is_signed_and_renewed() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = ApnsHosts {
            production: "http://127.0.0.1:9".into(),
            sandbox: "http://127.0.0.1:9".into(),
        };
        let (apple, public) = apple(dir.path(), hosts);
        let signer = Signer::load(&apple).unwrap();

        let token = signer.token(NOW);
        let header: Value = serde_json::from_slice(&part(&token, 0)).unwrap();
        assert_eq!(header, json!({ "alg": "ES256", "kid": KEY_ID }));
        let claims: Value = serde_json::from_slice(&part(&token, 1)).unwrap();
        assert_eq!(claims, json!({ "iss": TEAM_ID, "iat": NOW }));
        let (signed, _) = token.rsplit_once('.').unwrap();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public)
            .verify(signed.as_bytes(), &part(&token, 2))
            .unwrap();

        assert_eq!(signer.token(NOW + 49 * 60), token);
        let renewed = signer.token(NOW + 51 * 60);
        assert_ne!(renewed, token);
        let claims: Value = serde_json::from_slice(&part(&renewed, 1)).unwrap();
        assert_eq!(claims["iat"], json!(NOW + 51 * 60));
    }

    #[tokio::test]
    async fn sandbox_and_production_go_to_their_hosts() {
        let (production, sandbox) = (FakeApple::start().unwrap(), FakeApple::start().unwrap());
        let dir = tempfile::tempdir().unwrap();
        let (apple, _) = apple(dir.path(), hosts(&production, &sandbox));
        let apns = apns(&apple);

        assert_eq!(apns.send(&device(true), MESSAGE, NOW).await, Sent::Done);
        assert_eq!(
            (production.requests().len(), sandbox.requests().len()),
            (0, 1)
        );
        assert_eq!(apns.send(&device(false), MESSAGE, NOW).await, Sent::Done);
        assert_eq!(
            (production.requests().len(), sandbox.requests().len()),
            (1, 1)
        );
    }

    #[tokio::test]
    async fn answers_are_told_apart() {
        let fake = FakeApple::start().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (apple, _) = apple(dir.path(), hosts(&fake, &fake));
        let apns = apns(&apple);
        let reason = |status, reason: &str| FakeAnswer::Reason(status, reason.into());
        let cases = [
            (FakeAnswer::Status(200), Sent::Done),
            (
                reason(410, "Unregistered"),
                Sent::Gone("410 Unregistered".into()),
            ),
            (
                reason(400, "BadDeviceToken"),
                Sent::Gone("400 BadDeviceToken".into()),
            ),
            (
                reason(400, "DeviceTokenNotForTopic"),
                Sent::Gone("400 DeviceTokenNotForTopic".into()),
            ),
            (
                reason(429, "TooManyRequests"),
                Sent::Later("429 TooManyRequests".into()),
            ),
            (
                reason(500, "InternalServerError"),
                Sent::Later("500 InternalServerError".into()),
            ),
            (
                reason(503, "ServiceUnavailable"),
                Sent::Later("503 ServiceUnavailable".into()),
            ),
            (FakeAnswer::Status(503), Sent::Later("503".into())),
            (
                reason(400, "BadExpirationDate"),
                Sent::Refused("400 BadExpirationDate".into()),
            ),
            (
                reason(403, "InvalidProviderToken"),
                Sent::Refused("403 InvalidProviderToken".into()),
            ),
            (FakeAnswer::Status(404), Sent::Refused("404".into())),
            // Only Apple's short words are shown.
            (
                reason(403, &format!("Bad {DEVICE}")),
                Sent::Refused("403".into()),
            ),
        ];
        for (answer, sent) in cases {
            fake.answer(answer.clone());
            assert_eq!(
                apns.send(&device(false), MESSAGE, NOW).await,
                sent,
                "{answer:?}"
            );
        }

        // An answer whose body breaks off: the connection failed.
        fake.answer(FakeAnswer::BrokenBody(403));
        assert_eq!(
            apns.send(&device(false), MESSAGE, NOW).await,
            Sent::Later("no connection".into())
        );

        // No one listens: port 9 (discard) is closed on a machine that runs tests.
        let closed = ApnsHosts {
            production: "http://127.0.0.1:9".into(),
            sandbox: "http://127.0.0.1:9".into(),
        };
        let apple_closed = Apple {
            hosts: closed,
            ..apple.clone()
        };
        let apns_closed = apns_with_timeout(&apple_closed, Duration::from_secs(5));
        assert_eq!(
            apns_closed.send(&device(false), MESSAGE, NOW).await,
            Sent::Later("no connection".into())
        );

        // An answer that takes longer than allowed.
        fake.answer(FakeAnswer::Hang);
        let slow = apns_with_timeout(&apple, Duration::from_millis(300));
        assert_eq!(
            slow.send(&device(false), MESSAGE, NOW).await,
            Sent::Later("timeout".into())
        );
        assert_eq!(
            slow.send(&device(false), Push::Call, NOW).await,
            Sent::Later("timeout".into())
        );
    }

    /// A line to `target` on which every connection dies when it is told to:
    /// it stays open, but nothing gets through any more. New ones work.
    fn dying_line(target: &str) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let target = target.trim_start_matches("http://").to_owned();
        // How many connections, the oldest first, are dead.
        let dead = Arc::new(AtomicUsize::new(0));
        let deaths = dead.clone();
        std::thread::spawn(move || {
            for (number, client) in listener.incoming().flatten().enumerate() {
                let server = TcpStream::connect(&target).unwrap();
                let ways = [
                    (client.try_clone().unwrap(), server.try_clone().unwrap()),
                    (server, client),
                ];
                for (mut from, mut to) in ways {
                    let dead = deaths.clone();
                    std::thread::spawn(move || {
                        let mut buffer = [0; 4096];
                        while let Ok(n @ 1..) = from.read(&mut buffer) {
                            if dead.load(Ordering::SeqCst) <= number {
                                to.write_all(&buffer[..n]).unwrap();
                            }
                        }
                    });
                }
            }
        });
        (url, dead)
    }

    #[tokio::test]
    async fn a_dead_connection_is_not_used_again_for_calls() {
        let fake = FakeApple::start().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (url, dead) = dying_line(&fake.url);
        let hosts = ApnsHosts {
            production: url.clone(),
            sandbox: url,
        };
        let (apple, _) = apple(dir.path(), hosts);
        let apns = apns(&apple);
        let push = || async { apns.send(&device(false), Push::Call, NOW).await };
        assert_eq!(push().await, Sent::Done);
        dead.store(1, Ordering::SeqCst);
        let begun = Instant::now();
        assert!(matches!(push().await, Sent::Later(_)));
        assert!(begun.elapsed() < CALL_TIMEOUT, "{:?}", begun.elapsed());
        // The next try, as after a pause.
        assert_eq!(push().await, Sent::Done);
        assert_eq!(fake.requests().len(), 2);
    }

    fn apns_with_timeout(apple: &Apple, timeout: Duration) -> Apns {
        Apns::with_timeouts(apple, Signer::load(apple).unwrap(), timeout, timeout).unwrap()
    }

    #[test]
    fn a_key_that_is_none_names_only_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let hosts = ApnsHosts {
            production: "http://127.0.0.1:9".into(),
            sandbox: "http://127.0.0.1:9".into(),
        };
        let (apple, _) = apple(dir.path(), hosts);
        let ed25519 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let ed25519 = pem(ed25519.as_ref());
        let secret = "SECRETSECRETSECRETSECRETSECRETSECRET";
        let cases = [
            Some(secret.to_string()),
            Some(format!(
                "-----BEGIN PRIVATE KEY-----\n{secret}\n-----END PRIVATE KEY-----\n"
            )),
            Some(format!("-----BEGIN PRIVATE KEY-----\n{secret}\n")),
            Some(ed25519.clone()),
            None,
        ];
        for case in cases {
            match &case {
                Some(text) => std::fs::write(&apple.key_file, text).unwrap(),
                None => std::fs::remove_file(&apple.key_file).unwrap(),
            }
            let Err(err) = Signer::load(&apple) else {
                panic!("accepted {case:?}");
            };
            let shown = format!("{err} {err:?}");
            assert!(shown.contains("AuthKey_TEST.p8"), "{shown}");
            assert!(!shown.contains("SECRET"), "{shown}");
            let body = ed25519.lines().nth(1).unwrap();
            assert!(!shown.contains(&body[..20]), "{shown}");
        }
    }

    #[test]
    fn debug_of_a_target_hides_the_token() {
        let shown = format!("{:?}", device(true));
        assert!(!shown.contains(&DEVICE[..16]), "{shown}");
        assert!(shown.contains("sandbox: true"), "{shown}");
    }
}
