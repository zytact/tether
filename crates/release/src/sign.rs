use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Context;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use ed25519_dalek::pkcs8::DecodePrivateKey;
use ed25519_dalek::{Signer, SigningKey};
use tether_core::release::verify_release;

pub fn sign_bundles(bundles: &[PathBuf]) -> anyhow::Result<()> {
    let pem = std::env::var("UPDATE_SIGNING_KEY").context("UPDATE_SIGNING_KEY is not set")?;
    let key = SigningKey::from_pkcs8_pem(pem.trim()).context("UPDATE_SIGNING_KEY is not an Ed25519 key")?;
    for bundle in bundles {
        let data = fs::read(bundle).with_context(|| format!("could not read {}", bundle.display()))?;
        let signature = BASE64_STANDARD.encode(key.sign(&data).to_bytes());
        verify_release(&data, &signature)
            .context("UPDATE_SIGNING_KEY does not match the key installed copies trust")?;
        fs::write(signature_path(bundle), signature)?;
    }
    Ok(())
}

pub fn signature_path(bundle: &Path) -> PathBuf {
    let mut path = bundle.as_os_str().to_owned();
    path.push(".sig");
    path.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_key_format_openssl_and_node_write() {
        let pem = "-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEINTuctv5E1hK1bbY8fdp+K06/nwoy/HU++CXqI9EdVhC\n-----END PRIVATE KEY-----\n";
        assert!(SigningKey::from_pkcs8_pem(pem.trim()).is_ok());
    }
}
