use crate::asn1::writer::{null, oid as oid_value, sequence, small_integer, tlv};
use crate::asn1::{DerError, INTEGER, OID, Reader, SEQUENCE, context, oid, unsigned};
use crate::crypto::{HashAlgorithm, SignatureAlgorithm};

type Result<T> = std::result::Result<T, DerError>;

/// The number of salt bytes of RSASSA-PSS when the parameters do not state
/// it (RFC 8017, A.2.3).
const DEFAULT_SALT_LEN: usize = 20;

const WITH_HASH: [(&[u8], SignatureAlgorithm); 6] = [
    (
        oid::RSA_SHA256,
        SignatureAlgorithm::RsaPkcs1(HashAlgorithm::Sha256),
    ),
    (
        oid::RSA_SHA384,
        SignatureAlgorithm::RsaPkcs1(HashAlgorithm::Sha384),
    ),
    (
        oid::RSA_SHA512,
        SignatureAlgorithm::RsaPkcs1(HashAlgorithm::Sha512),
    ),
    (
        oid::ECDSA_SHA256,
        SignatureAlgorithm::Ecdsa(HashAlgorithm::Sha256),
    ),
    (
        oid::ECDSA_SHA384,
        SignatureAlgorithm::Ecdsa(HashAlgorithm::Sha384),
    ),
    (
        oid::ECDSA_SHA512,
        SignatureAlgorithm::Ecdsa(HashAlgorithm::Sha512),
    ),
];

/// An algorithm that names no hash takes `digest`, the digest algorithm of
/// the signer.
pub(crate) fn signature_algorithm(
    parts: &[u8],
    digest: Option<HashAlgorithm>,
) -> Result<Option<SignatureAlgorithm>> {
    let mut parts = Reader::new(parts);
    let id = parts.expect(OID)?.value;
    if let Some((_, algorithm)) = WITH_HASH.iter().find(|(known, _)| *known == id) {
        return Ok(Some(*algorithm));
    }
    if id == oid::ED25519 {
        return Ok(Some(SignatureAlgorithm::Ed25519));
    }
    if id == oid::RSA {
        return Ok(digest.map(SignatureAlgorithm::RsaPkcs1));
    }
    if id == oid::EC_PUBLIC_KEY {
        return Ok(digest.map(SignatureAlgorithm::Ecdsa));
    }
    if id == oid::RSA_PSS {
        return pss(parts.enter(SEQUENCE)?);
    }
    Ok(None)
}

/// Reads `RSASSA-PSS-params` (RFC 8017, A.2.3).
fn pss(mut parameters: Reader<'_>) -> Result<Option<SignatureAlgorithm>> {
    let hash = match parameters.optional(context(0))? {
        Some(hash) => {
            HashAlgorithm::from_oid(Reader::new(hash.value).enter(SEQUENCE)?.expect(OID)?.value)
        }
        None => None,
    };
    let mask_hash = match parameters.optional(context(1))? {
        Some(mask) => {
            let mut mask = Reader::new(mask.value).enter(SEQUENCE)?;
            let is_mgf1 = mask.expect(OID)?.value == oid::MGF1;
            let hash = HashAlgorithm::from_oid(mask.enter(SEQUENCE)?.expect(OID)?.value);
            hash.filter(|_| is_mgf1)
        }
        None => None,
    };
    let salt_len = match parameters.optional(context(2))? {
        Some(len) => unsigned(Reader::new(len.value).expect(INTEGER)?.value)?
            .iter()
            .fold(0usize, |len, &byte| {
                len.saturating_mul(256).saturating_add(usize::from(byte))
            }),
        None => DEFAULT_SALT_LEN,
    };
    Ok(hash
        .filter(|_| hash == mask_hash)
        .map(|hash| SignatureAlgorithm::RsaPss { hash, salt_len }))
}

pub(super) fn write_signature_algorithm(algorithm: SignatureAlgorithm) -> Vec<u8> {
    if let SignatureAlgorithm::RsaPss { hash, salt_len } = algorithm {
        let hash_id = sequence(&[&oid_value(hash.oid()), &null()]);
        let mask = sequence(&[&oid_value(oid::MGF1), &hash_id]);
        let salt_len = small_integer(u8::try_from(salt_len).unwrap_or(u8::MAX));
        let parameters = sequence(&[
            &tlv(context(0), &hash_id),
            &tlv(context(1), &mask),
            &tlv(context(2), &salt_len),
        ]);
        return sequence(&[&oid_value(oid::RSA_PSS), &parameters]);
    }
    let id = WITH_HASH
        .iter()
        .find(|(_, known)| *known == algorithm)
        .map_or(oid::ED25519, |(id, _)| id);
    match algorithm {
        SignatureAlgorithm::RsaPkcs1(_) => sequence(&[&oid_value(id), &null()]),
        _ => sequence(&[&oid_value(id)]),
    }
}
