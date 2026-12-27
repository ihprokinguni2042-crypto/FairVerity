use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SignedText {
    pub(crate) payload: String,
    signature: String,
}

impl SignedText {
    pub(crate) fn sign(domain: &[u8], payload: String, key: &SigningKey) -> Self {
        let signature = key.sign(&message(domain, &payload));
        Self {
            payload,
            signature: hex::encode(signature.to_bytes()),
        }
    }

    pub(crate) fn verifies(&self, domain: &[u8], key: &VerifyingKey) -> bool {
        let mut signature = [0; 64];
        is_lower_hex(&self.signature, 128)
            && hex::decode_to_slice(&self.signature, &mut signature).is_ok()
            && key
                .verify_strict(
                    &message(domain, &self.payload),
                    &Signature::from_bytes(&signature),
                )
                .is_ok()
    }
}

pub(crate) fn is_lower_hex(value: &str, len: usize) -> bool {
    value.len() == len
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn message(domain: &[u8], payload: &str) -> Vec<u8> {
    let mut message = Vec::with_capacity(domain.len() + payload.len());
    message.extend_from_slice(domain);
    message.extend_from_slice(payload.as_bytes());
    message
}
