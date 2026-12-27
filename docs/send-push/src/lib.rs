//! Messages for apps made with Uxide: the requests that a server sends to Apple,
//! to Firebase and to the push services of browsers. Nothing is sent here, so
//! any HTTP client will do; Apple wants HTTP/2.

use base64::prelude::{BASE64_STANDARD, BASE64_URL_SAFE_NO_PAD, Engine};
use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::hkdf::{HKDF_SHA256, KeyType, Salt};
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair, RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Map, Value, json};

/// What the user sees, and what the app gets.
#[derive(Debug, Clone, Default)]
pub struct Message {
    pub title: String,
    pub text: String,
    /// Where a tap opens the app, such as `/orders/7`.
    pub link: Option<String>,
    /// More for the app itself. Firebase takes only texts.
    pub data: Vec<(String, String)>,
}

impl Message {
    fn data(&self) -> Map<String, Value> {
        let link = self.link.iter().map(|link| ("link".to_string(), json!(link)));
        self.data.iter().map(|(name, value)| (name.clone(), json!(value))).chain(link).collect()
    }
}

/// A `POST` to a service.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

/// What the answer of a service means for the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Sent,
    /// The app is gone from the device, or has another token now: delete this one.
    Gone,
    /// Something else is wrong; the service says what.
    Refused(String),
}

/// Reads the answer of any of the three.
pub fn outcome(status: u16, body: &str) -> Outcome {
    let is_gone = match status {
        200..=299 => return Outcome::Sent,
        // Apple says this too when a token of the sandbox comes to the real service.
        400 => body.contains("BadDeviceToken"),
        // Google answers the same for a project that is not there.
        404 => !body.contains("googleapis.com") || body.contains("UNREGISTERED"),
        410 => true,
        _ => false,
    };
    if is_gone { Outcome::Gone } else { Outcome::Refused(format!("{status}: {}", body.trim())) }
}

fn encoded(bytes: impl AsRef<[u8]>) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(bytes)
}

fn decoded(text: &str) -> Result<Vec<u8>, String> {
    BASE64_URL_SAFE_NO_PAD.decode(text.trim().trim_end_matches('=')).map_err(|error| format!("not base64url: {error}"))
}

/// What is inside of a `.p8` or `.pem` file.
fn pem(text: &str) -> Result<Vec<u8>, String> {
    let lines: String = text.lines().filter(|line| !line.starts_with("-----")).map(str::trim).collect();
    BASE64_STANDARD.decode(lines).map_err(|error| format!("not a key file: {error}"))
}

/// A JSON Web Token: two parts in base64url, and the signature over them.
fn signed(header: &Value, claims: &Value, sign: impl Fn(&[u8]) -> Result<Vec<u8>, String>) -> Result<String, String> {
    let text = format!("{}.{}", encoded(header.to_string()), encoded(claims.to_string()));
    let signature = sign(text.as_bytes())?;
    Ok(format!("{text}.{}", encoded(signature)))
}

fn sign_with(key: &EcdsaKeyPair, text: &[u8]) -> Result<Vec<u8>, String> {
    key.sign(&SystemRandom::new(), text)
        .map(|signature| signature.as_ref().to_vec())
        .map_err(|_| "could not sign".into())
}

/// The Apple Push Notification service.
pub struct Apple {
    key: EcdsaKeyPair,
    key_id: String,
    team: String,
    topic: String,
}

impl Apple {
    /// `p8` is the text of the key file, and `topic` the bundle id of the app.
    pub fn new(p8: &str, key_id: &str, team: &str, topic: &str) -> Result<Self, String> {
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &pem(p8)?, &SystemRandom::new())
            .map_err(|error| format!("Apple's key cannot be read: {error}"))?;
        Ok(Apple { key, key_id: key_id.into(), team: team.into(), topic: topic.into() })
    }

    /// Proves who sends. Keep it for 20 to 60 minutes: Apple refuses older ones,
    /// and new ones that come more often.
    pub fn proof(&self, now: u64) -> Result<String, String> {
        let header = json!({ "alg": "ES256", "kid": self.key_id });
        signed(&header, &json!({ "iss": self.team, "iat": now }), |text| sign_with(&self.key, text))
    }

    /// `sandbox` is for tokens of the service `apns-sandbox`.
    pub fn request(&self, proof: &str, token: &str, sandbox: bool, message: &Message) -> Request {
        let host = if sandbox { "api.sandbox.push.apple.com" } else { "api.push.apple.com" };
        let mut body = message.data();
        let alert = json!({ "title": message.title, "body": message.text });
        body.insert("aps".into(), json!({ "alert": alert, "sound": "default" }));
        Request {
            url: format!("https://{host}/3/device/{token}"),
            headers: vec![
                ("authorization", format!("bearer {proof}")),
                ("apns-topic", self.topic.clone()),
                ("apns-push-type", "alert".into()),
                ("apns-priority", "10".into()),
            ],
            body: Value::Object(body).to_string().into_bytes(),
        }
    }
}

/// Firebase Cloud Messaging, with its HTTP v1 API.
pub struct Firebase {
    key: RsaKeyPair,
    email: String,
    project: String,
    token_url: String,
}

impl Firebase {
    /// `account` is the JSON file of a service account.
    pub fn new(account: &str) -> Result<Self, String> {
        let account: Value =
            serde_json::from_str(account).map_err(|error| format!("not a service account: {error}"))?;
        let text = |name: &str| {
            account[name].as_str().map(str::to_string).ok_or_else(|| format!("the service account has no `{name}`"))
        };
        let key = RsaKeyPair::from_pkcs8(&pem(&text("private_key")?)?)
            .map_err(|error| format!("the key of the service account cannot be read: {error}"))?;
        Ok(Firebase { key, email: text("client_email")?, project: text("project_id")?, token_url: text("token_uri")? })
    }

    /// Asks Google for an access token. The answer has it as `access_token`; it
    /// holds for an hour.
    pub fn sign_in(&self, now: u64) -> Result<Request, String> {
        let claims = json!({
            "iss": self.email,
            "scope": "https://www.googleapis.com/auth/firebase.messaging",
            "aud": self.token_url,
            "iat": now,
            "exp": now + 3600,
        });
        let proof = signed(&json!({ "alg": "RS256", "typ": "JWT" }), &claims, |text| {
            let mut signature = vec![0; self.key.public().modulus_len()];
            let signed = self.key.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), text, &mut signature);
            signed.map(|()| signature).map_err(|_| "could not sign".to_string())
        })?;
        Ok(Request {
            url: self.token_url.clone(),
            headers: vec![("content-type", "application/x-www-form-urlencoded".into())],
            body: format!("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer&assertion={proof}")
                .into_bytes(),
        })
    }

    pub fn request(&self, access_token: &str, token: &str, message: &Message) -> Request {
        let body = json!({ "message": {
            // The id of an installation, which is what Uxide's apps have for a token.
            "fid": token,
            "notification": { "title": message.title, "body": message.text },
            "data": message.data(),
            "android": { "priority": "HIGH" },
        }});
        Request {
            url: format!("https://fcm.googleapis.com/v1/projects/{}/messages:send", self.project),
            headers: vec![
                ("authorization", format!("Bearer {access_token}")),
                ("content-type", "application/json".into()),
            ],
            body: body.to_string().into_bytes(),
        }
    }
}

/// Web Push. Each browser has a service of its own, and all speak alike.
pub struct Web {
    key: EcdsaKeyPair,
    subject: String,
}

impl Web {
    /// Makes a pair of keys: the public one for `push_key` in `uxide.toml`, and
    /// the private one for the server.
    pub fn keys() -> Result<(String, String), String> {
        let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .map_err(|_| "could not make a key")?;
        // Where the format has the 32 bytes of the private and the 65 of the public key.
        let bytes = made.as_ref();
        Ok((encoded(&bytes[bytes.len() - 65..]), encoded(&bytes[36..68])))
    }

    pub fn new(public: &str, private: &str, subject: &str) -> Result<Self, String> {
        let (public, private) = (decoded(public)?, decoded(private)?);
        let random = SystemRandom::new();
        let key =
            EcdsaKeyPair::from_private_key_and_public_key(&ECDSA_P256_SHA256_FIXED_SIGNING, &private, &public, &random)
                .map_err(|error| format!("the keys for Web Push are not a pair: {error}"))?;
        Ok(Web { key, subject: subject.into() })
    }

    /// `subscription` is the token from the browser, which is JSON.
    pub fn request(&self, subscription: &str, message: &Message, now: u64) -> Result<Request, String> {
        let subscription: Value =
            serde_json::from_str(subscription).map_err(|error| format!("not a subscription: {error}"))?;
        let text = |value: &Value| value.as_str().map(str::to_string).ok_or("the subscription is not complete");
        let url = text(&subscription["endpoint"])?;
        // It comes from a user, and this server is going to call it.
        let host = url.strip_prefix("https://").and_then(|rest| rest.split('/').next());
        let host = host.filter(|host| !host.is_empty()).ok_or("the subscription has no address with https")?;
        let claims = json!({ "aud": format!("https://{host}"), "exp": now + 12 * 3600, "sub": self.subject });
        let proof = signed(&json!({ "alg": "ES256", "typ": "JWT" }), &claims, |text| sign_with(&self.key, text))?;
        let keys = &subscription["keys"];
        let (browser, secret) = (decoded(&text(&keys["p256dh"])?)?, decoded(&text(&keys["auth"])?)?);
        let mut body = json!({ "title": message.title, "body": message.text, "link": message.link });
        body["data"] = message.data.iter().map(|(name, value)| (name.clone(), json!(value))).collect();
        Ok(Request {
            url,
            headers: vec![
                ("authorization", format!("vapid t={proof}, k={}", encoded(self.key.public_key()))),
                ("content-encoding", "aes128gcm".into()),
                ("content-type", "application/octet-stream".into()),
                // How long the service keeps it for a browser that is not running, in seconds.
                ("ttl", (24 * 3600).to_string()),
                ("urgency", "high".into()),
            ],
            body: encrypt(body.to_string().as_bytes(), &browser, &secret)?,
        })
    }
}

/// Encrypts a message so that only the browser can read it (RFC 8291).
fn encrypt(text: &[u8], browser: &[u8], secret: &[u8]) -> Result<Vec<u8>, String> {
    let random = SystemRandom::new();
    let failed = |_| "could not encrypt".to_string();
    let own = EphemeralPrivateKey::generate(&ECDH_P256, &random).map_err(failed)?;
    let own_public = own.compute_public_key().map_err(failed)?;
    let mut salt = [0; 16];
    random.fill(&mut salt).map_err(failed)?;
    let shared = agree_ephemeral(own, &UnparsedPublicKey::new(&ECDH_P256, browser), <[u8]>::to_vec)
        .map_err(|_| "the key of the browser is not one")?;
    seal(text, &shared, browser, secret, own_public.as_ref(), &salt)
}

fn seal(
    text: &[u8],
    shared: &[u8],
    browser: &[u8],
    secret: &[u8],
    own: &[u8],
    salt: &[u8; 16],
) -> Result<Vec<u8>, String> {
    // The services take no more than 4096 bytes: 86 are the header and 17 the end.
    if text.len() > 3993 {
        return Err("a message for a browser has at most 3993 bytes".into());
    }
    let input: [u8; 32] = derive(secret, shared, &[b"WebPush: info\0", browser, own])?;
    let key: [u8; 16] = derive(salt, &input, &[b"Content-Encoding: aes128gcm\0"])?;
    let nonce: [u8; 12] = derive(salt, &input, &[b"Content-Encoding: nonce\0"])?;

    // A 2 ends the only record.
    let mut sealed = [text, &[2]].concat();
    let key = UnboundKey::new(&AES_128_GCM, &key).map_err(|_| "could not encrypt")?;
    let nonce = Nonce::assume_unique_for_key(nonce);
    LessSafeKey::new(key)
        .seal_in_place_append_tag(nonce, Aad::empty(), &mut sealed)
        .map_err(|_| "could not encrypt")?;
    Ok([salt.as_slice(), &4096_u32.to_be_bytes(), &[own.len() as u8], own, &sealed].concat())
}

/// HKDF with SHA-256.
fn derive<const LENGTH: usize>(salt: &[u8], secret: &[u8], info: &[&[u8]]) -> Result<[u8; LENGTH], String> {
    struct Length(usize);
    impl KeyType for Length {
        fn len(&self) -> usize {
            self.0
        }
    }
    let mut key = [0; LENGTH];
    let secret = Salt::new(HKDF_SHA256, salt).extract(secret);
    let made = secret.expand(info, Length(LENGTH)).and_then(|made| made.fill(&mut key));
    made.map(|()| key).map_err(|_| "could not derive a key".into())
}

#[cfg(test)]
mod tests {
    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};

    use super::*;

    fn message() -> Message {
        Message {
            title: "Your order".into(),
            text: "It is here".into(),
            link: Some("/orders/7".into()),
            data: vec![("kind".into(), "order".into())],
        }
    }

    fn header<'a>(request: &'a Request, name: &str) -> &'a str {
        request.headers.iter().find(|(own, _)| *own == name).map_or("", |(_, value)| value)
    }

    /// Checks the signature of a token and returns what it claims.
    fn claims(token: &str, public: &[u8]) -> Value {
        let (text, signature) = token.rsplit_once('.').unwrap();
        let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, public);
        key.verify(text.as_bytes(), &decoded(signature).unwrap()).unwrap();
        serde_json::from_slice(&decoded(text.split_once('.').unwrap().1).unwrap()).unwrap()
    }

    #[test]
    fn a_message_is_encrypted_like_the_example_of_the_standard() {
        // RFC 8291, section 5 and appendix A.
        let browser = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
        let own = "BP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A8";
        let bytes = |text: &str| decoded(text).unwrap();
        let sealed = seal(
            b"When I grow up, I want to be a watermelon",
            &bytes("kyrL1jIIOHEzg3sM2ZWRHDRB62YACZhhSlknJ672kSs"),
            &bytes(browser),
            &bytes("BTBZMqHH6r4Tts7J_aSIgg"),
            &bytes(own),
            &bytes("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap(),
        );
        assert_eq!(
            encoded(sealed.unwrap()),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK\
             6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn a_browser_gets_a_signed_request_for_its_own_service() {
        let (public, private) = Web::keys().unwrap();
        assert!(public.len() == 87 && public.starts_with('B') && private.len() == 43);
        let web = Web::new(&public, &private, "mailto:push@example.com").unwrap();
        let (browser, _) = Web::keys().unwrap();
        let subscription = json!({
            "endpoint": "https://push.example.com/send/abc",
            "keys": { "p256dh": browser, "auth": "BTBZMqHH6r4Tts7J_aSIgg" },
        });
        let request = web.request(&subscription.to_string(), &message(), 1000).unwrap();
        assert_eq!(request.url, "https://push.example.com/send/abc");
        let proof = header(&request, "authorization").strip_prefix("vapid t=").unwrap();
        let (proof, key) = proof.split_once(", k=").unwrap();
        assert_eq!(key, public);
        let claims = claims(proof, &decoded(&public).unwrap());
        assert_eq!((claims["aud"].as_str(), claims["exp"].as_u64()), (Some("https://push.example.com"), Some(44200)));
        assert!(!String::from_utf8_lossy(&request.body).contains("order"));

        let inside = json!({ "endpoint": "http://localhost/admin", "keys": subscription["keys"] });
        assert!(web.request(&inside.to_string(), &message(), 1000).unwrap_err().contains("https"));
    }

    #[test]
    fn apple_gets_the_text_the_link_and_a_proof() {
        let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new()).unwrap();
        let file = BASE64_STANDARD.encode(made.as_ref());
        let file =
            format!("-----BEGIN PRIVATE KEY-----\n{}\n{}\n-----END PRIVATE KEY-----\n", &file[..64], &file[64..]);
        let apple = Apple::new(&file, "KEY", "TEAM", "com.example.shop").unwrap();
        let proof = apple.proof(1000).unwrap();
        let claims = claims(&proof, &made.as_ref()[made.as_ref().len() - 65..]);
        assert_eq!((claims["iss"].as_str(), claims["iat"].as_u64()), (Some("TEAM"), Some(1000)));

        let request = apple.request(&proof, "ab12", true, &message());
        assert_eq!(request.url, "https://api.sandbox.push.apple.com/3/device/ab12");
        assert_eq!(header(&request, "apns-topic"), "com.example.shop");
        let body: Value = serde_json::from_slice(&request.body).unwrap();
        assert_eq!(body["aps"]["alert"], json!({ "title": "Your order", "body": "It is here" }));
        assert_eq!((body["link"].as_str(), body["kind"].as_str()), (Some("/orders/7"), Some("order")));
    }

    #[test]
    fn a_token_that_no_app_has_any_more_is_told_from_other_trouble() {
        assert_eq!(outcome(201, ""), Outcome::Sent);
        assert_eq!(outcome(410, r#"{"reason":"Unregistered"}"#), Outcome::Gone);
        assert_eq!(outcome(400, r#"{"reason":"BadDeviceToken"}"#), Outcome::Gone);
        assert_eq!(outcome(404, r#"{"@type":"type.googleapis.com/x","errorCode":"UNREGISTERED"}"#), Outcome::Gone);
        assert!(matches!(outcome(404, r#"{"@type":"type.googleapis.com/x"}"#), Outcome::Refused(_)));
        assert_eq!(outcome(403, "InvalidProviderToken"), Outcome::Refused("403: InvalidProviderToken".into()));
    }
}
