//! Checks against the values that OpenSSL made (`tools/make_fixtures.sh`).

use super::*;
use crate::asn1::oid;
use crate::asn1::writer::{self, sequence};
use crate::crypto::{BuiltinVerifier, Curve, Ed25519Backend, HashAlgorithm, PublicKey};
use crate::x509::{PathError, TrustAnchors};

const MESSAGE: &[u8] = b"The signed bytes of a PDF file.";
const IN_2026: i64 = 1_780_000_000;
const RSA: SignatureAlgorithm = SignatureAlgorithm::RsaPkcs1(HashAlgorithm::Sha256);
const ECDSA: SignatureAlgorithm = SignatureAlgorithm::Ecdsa(HashAlgorithm::Sha256);

fn data(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(path).unwrap()
}

fn certificate(name: &str) -> Certificate {
    Certificate::from_der(&data(&format!("{name}.der"))).unwrap()
}

fn check(cms: &[u8], message: &[u8]) -> std::result::Result<Signer, CmsError> {
    SignedData::from_der(cms)
        .unwrap()
        .verify(oid::DATA, message, &BuiltinVerifier)
}

fn positions(whole: &[u8], part: &[u8]) -> std::ops::Range<usize> {
    let start = whole
        .windows(part.len())
        .position(|window| window == part)
        .unwrap();
    start..start + part.len()
}

const VALID: [(&str, &str, SignatureAlgorithm); 10] = {
    use HashAlgorithm::{Sha256, Sha384, Sha512};
    use SignatureAlgorithm::{Ecdsa, Ed25519, RsaPkcs1, RsaPss};
    [
        ("rsa-pkcs1", "rsa", RsaPkcs1(Sha256)),
        ("rsa-pkcs1-sha512", "rsa", RsaPkcs1(Sha512)),
        (
            "rsa-pss",
            "rsa",
            RsaPss {
                hash: Sha256,
                salt_len: 32,
            },
        ),
        (
            "rsa2049-pss",
            "rsa2049",
            RsaPss {
                hash: Sha384,
                salt_len: 20,
            },
        ),
        ("rsa2049-pkcs1", "rsa2049", RsaPkcs1(Sha384)),
        ("p256", "p256", Ecdsa(Sha256)),
        ("p384", "p384", Ecdsa(Sha384)),
        ("p521", "p521", Ecdsa(Sha512)),
        ("p256-no-attributes", "p256", Ecdsa(Sha256)),
        ("ed25519", "signer", Ed25519),
    ]
};

#[test]
fn the_signatures_of_openssl_are_valid() {
    for (name, signer, algorithm) in VALID {
        let found = check(&data(&format!("{name}.p7s")), MESSAGE).unwrap();
        assert_eq!(found.algorithm, algorithm, "{name}");
        assert_eq!(found.certificate, certificate(signer), "{name}");
    }
}

#[test]
fn a_change_of_one_bit_makes_a_signature_invalid() {
    for (name, ..) in VALID {
        let cms = data(&format!("{name}.p7s"));
        let parsed = SignedData::from_der(&cms).unwrap();
        let mut message = MESSAGE.to_vec();
        for at in 0..message.len() {
            message[at] ^= 1 << (at % 8);
            assert!(check(&cms, &message).is_err(), "{name}, byte {at}");
            message[at] ^= 1 << (at % 8);
        }
        let mut signed_parts = vec![parsed.signer.signature.clone()];
        signed_parts.extend(
            parsed
                .signer
                .attributes
                .map(|attributes| attributes.signed[2..].to_vec()),
        );
        for part in signed_parts {
            for at in positions(&cms, &part).step_by(5) {
                let mut changed = cms.clone();
                changed[at] ^= 1;
                let passes = SignedData::from_der(&changed)
                    .is_ok_and(|cms| cms.verify(oid::DATA, MESSAGE, &BuiltinVerifier).is_ok());
                assert!(!passes, "{name}, byte {at}");
            }
        }
    }
}

#[test]
fn a_weak_or_an_old_algorithm_is_not_valid() {
    let error = |name| check(&data(name), MESSAGE).unwrap_err();
    assert_eq!(error("rsa1024.p7s"), CmsError::Verify(VerifyError::WeakKey));
    assert_eq!(
        error("rsa-sha1.p7s"),
        CmsError::Verify(VerifyError::Unsupported)
    );
}

#[test]
fn an_ecdsa_signature_with_numbers_out_of_range_is_not_valid() {
    let key = certificate("p256");
    let whole = SignedData::from_der(&data("p256-no-attributes.p7s"))
        .unwrap()
        .signer
        .signature;
    let mut parts = Reader::new(&whole).enter(SEQUENCE).unwrap();
    let r = parts.expect(INTEGER).unwrap().whole;
    let s = parts.expect(INTEGER).unwrap().whole;
    let verify = |signature: &[u8]| {
        BuiltinVerifier.verify(
            key.public_key(),
            SignatureAlgorithm::Ecdsa(HashAlgorithm::Sha256),
            MESSAGE,
            signature,
        )
    };
    let order = [
        &[INTEGER, 33, 0][..],
        &[0xFF; 4],
        &[0; 4],
        &[0xFF; 8],
        &[
            0xBC, 0xE6, 0xFA, 0xAD, 0xA7, 0x17, 0x9E, 0x84, 0xF3, 0xB9, 0xCA, 0xC2, 0xFC, 0x63,
            0x25, 0x51,
        ],
    ]
    .concat();
    let zero = [INTEGER, 1, 0];
    let long = [&[INTEGER, 34, 1][..], &[0; 33]].concat();
    assert_eq!(verify(&sequence(&[r, s])), Ok(()));
    for signature in [
        sequence(&[&zero, s]),
        sequence(&[r, &zero]),
        sequence(&[&zero, &zero]),
        sequence(&[&order, s]),
        sequence(&[r, &order]),
        sequence(&[&long, s]),
        sequence(&[s, r]),
        sequence(&[r]),
        sequence(&[r, s, &zero]),
        [&sequence(&[r, s])[..], &[0]].concat(),
        Vec::new(),
    ] {
        assert_eq!(verify(&signature), Err(VerifyError::Invalid));
    }
}

#[test]
fn a_malformed_key_does_not_pass() {
    let PublicKey::Rsa { modulus, exponent } = certificate("rsa").public_key().clone() else {
        panic!("the certificate has an RSA key");
    };
    let signature = SignedData::from_der(&data("rsa-pkcs1.p7s"))
        .unwrap()
        .signer
        .signature;
    let mut even = modulus.clone();
    even[255] &= 0xFE;
    let rsa = |modulus: &[u8], exponent: &[u8]| PublicKey::Rsa {
        modulus: modulus.to_vec(),
        exponent: exponent.to_vec(),
    };
    let ecdsa = |curve, point: Vec<u8>| PublicKey::Ecdsa { curve, point };
    let on_no_curve = [&[4][..], &[1; 64]].concat();
    use VerifyError::{Invalid, Unsupported, WeakKey};
    for (key, algorithm, error) in [
        (rsa(&[], &[]), RSA, WeakKey),
        (rsa(&modulus[..255], &exponent), RSA, WeakKey),
        (rsa(&even, &exponent), RSA, Unsupported),
        (rsa(&modulus, &[]), RSA, Unsupported),
        (rsa(&modulus, &[1]), RSA, Unsupported),
        (rsa(&modulus, &[2]), RSA, Unsupported),
        (rsa(&[0xFF; 1025], &exponent), RSA, Unsupported),
        (ecdsa(Curve::P256, Vec::new()), ECDSA, Unsupported),
        (ecdsa(Curve::P256, vec![0]), ECDSA, Unsupported),
        (ecdsa(Curve::P256, on_no_curve), ECDSA, Invalid),
        (PublicKey::Other(Vec::new()), RSA, Unsupported),
        (rsa(&modulus, &exponent), ECDSA, Unsupported),
    ] {
        let found = BuiltinVerifier.verify(&key, algorithm, MESSAGE, &signature);
        assert_eq!(found, Err(error), "{key:?}");
    }
    let key = rsa(&modulus, &exponent);
    for signature in [&[][..], &signature[1..], &modulus, &[0; 256]] {
        assert_eq!(
            BuiltinVerifier.verify(&key, RSA, MESSAGE, signature),
            Err(Invalid)
        );
    }
    let salt_too_long = SignatureAlgorithm::RsaPss {
        hash: HashAlgorithm::Sha256,
        salt_len: usize::MAX,
    };
    assert_eq!(
        BuiltinVerifier.verify(&key, salt_too_long, MESSAGE, &signature),
        Err(Invalid)
    );
}

/// The block that an RSA signature with 2048 bits must open to (RFC 8017,
/// 9.2), when the hash algorithm has these `parameters`.
fn pkcs1_block(message: &[u8], parameters: &[u8]) -> Vec<u8> {
    let hash = HashAlgorithm::Sha256;
    let algorithm = sequence(&[&writer::oid(hash.oid()), parameters]);
    let info = sequence(&[&algorithm, &writer::octets(&hash.digest(message))]);
    let filler = vec![0xFF; 256 - 3 - info.len()];
    [&[0, 1], &filler[..], &[0], &info].concat()
}

#[test]
fn zeros_in_front_do_not_change_an_rsa_key() {
    let PublicKey::Rsa { modulus, exponent } = certificate("rsa").public_key().clone() else {
        panic!("the certificate has an RSA key");
    };
    let signature = SignedData::from_der(&data("rsa-pkcs1.p7s")).unwrap().signer;
    let signed = signature.attributes.unwrap().signed;
    let verify = |modulus: &[u8], exponent: &[u8], algorithm, message: &[u8], signature: &[u8]| {
        let (modulus, exponent) = (modulus.to_vec(), exponent.to_vec());
        let key = PublicKey::Rsa { modulus, exponent };
        BuiltinVerifier.verify(&key, algorithm, message, signature)
    };
    let with_zeros = |number: &[u8]| [&[0; 3], number].concat();
    let long_key = (with_zeros(&modulus), with_zeros(&exponent));
    assert_eq!(
        verify(&long_key.0, &long_key.1, RSA, &signed, &signature.signature),
        Ok(())
    );

    let block = pkcs1_block(MESSAGE, &writer::null());
    for exponent in [&[1][..], &[0, 1], &[0, 0, 0, 1], &[0], &[0, 0], &[0, 2]] {
        let found = verify(&modulus, exponent, RSA, MESSAGE, &block);
        assert_eq!(found, Err(VerifyError::Unsupported), "{exponent:?}");
    }
}

#[test]
fn a_short_rsa_modulus_with_zeros_in_front_is_too_weak() {
    let pss = SignatureAlgorithm::RsaPss {
        hash: HashAlgorithm::Sha256,
        salt_len: 32,
    };
    let short = [&[0; 256][..], &[1, 1]].concat();
    for algorithm in [pss, RSA] {
        for modulus in [&short[..], &[0; 256], &[0; 2048]] {
            let key = PublicKey::Rsa {
                modulus: modulus.to_vec(),
                exponent: vec![3],
            };
            let found = BuiltinVerifier.verify(&key, algorithm, MESSAGE, &[0, 1]);
            assert_eq!(found, Err(VerifyError::WeakKey), "{algorithm:?}");
        }
    }
}

/// The number `signature` is 3 * 2^681, so its cube is 27 * 2^2043. With the
/// modulus `cube - block`, the signature opens to `block`.
#[test]
fn an_rsa_signature_names_its_hash_with_a_null_parameter() {
    let hash = HashAlgorithm::Sha256;
    let mut messages = (0u8..).map(|byte| [byte]);
    let message = messages
        .find(|message| hash.digest(message)[31] % 2 == 1)
        .unwrap();
    let mut signature = [0; 256];
    signature[256 - 86] = 3 << 1;
    let verify = |parameters: &[u8]| {
        let mut modulus = vec![0u8; 256];
        modulus[0] = 27 << 3;
        let mut borrow = 0;
        let block = pkcs1_block(&message, parameters);
        for (digit, part) in modulus.iter_mut().zip(block).rev() {
            let rest = 0x100 + i32::from(*digit) - i32::from(part) - borrow;
            *digit = rest as u8;
            borrow = i32::from(rest < 0x100);
        }
        let exponent = vec![3];
        let key = PublicKey::Rsa { modulus, exponent };
        BuiltinVerifier.verify(&key, RSA, &message, &signature)
    };
    assert_eq!(verify(&writer::null()), Ok(()));
    assert_eq!(verify(&[]), Err(VerifyError::Invalid));
}

#[test]
fn a_signature_of_another_certificate_is_not_valid() {
    let cms = data("rsa-pkcs1-sha512.p7s");
    let mut parsed = SignedData::from_der(&cms).unwrap();
    let attributes = parsed.signer.attributes.as_mut().unwrap();
    attributes.certificate.as_mut().unwrap().digest[0] ^= 1;
    let found = parsed.verify(oid::DATA, MESSAGE, &BuiltinVerifier);
    assert_eq!(found.unwrap_err(), CmsError::WrongCertificate);

    let mut parsed = SignedData::from_der(&cms).unwrap();
    let own = certificate("rsa");
    parsed
        .certificates
        .retain(|certificate| *certificate != own);
    let found = parsed.verify(oid::DATA, MESSAGE, &BuiltinVerifier);
    assert_eq!(found.unwrap_err(), CmsError::WrongCertificate);
}

#[test]
fn a_timestamp_of_openssl_covers_the_digest_of_the_message() {
    let token = SignedData::from_der(&data("timestamp.p7s")).unwrap();
    let content = token.content.clone().unwrap();
    let signer = token
        .verify(oid::TST_INFO, &content, &BuiltinVerifier)
        .unwrap();
    assert!(signer.certificate.stamps_time());
    assert!(!certificate("rsa").stamps_time());
    let stamp = TimeStamp::from_der(&content).unwrap();
    assert_eq!(stamp.hash, Some(HashAlgorithm::Sha256));
    assert_eq!(stamp.digest, HashAlgorithm::Sha256.digest(MESSAGE));
    let error = token.verify(oid::DATA, &content, &BuiltinVerifier);
    assert_eq!(error.unwrap_err(), CmsError::WrongContentType);
}

#[test]
fn a_signature_of_a_key_backend_is_valid() {
    let key = Ed25519Backend::new([7; 32], [data("signer.der"), data("issuing.der")]);
    let digest = HashAlgorithm::Sha512.digest(MESSAGE);
    let cms = signed_data(&key, &certificate("signer"), &digest).unwrap();
    let signer = check(&cms, MESSAGE).unwrap();
    assert_eq!(signer.certificate, certificate("signer"));
    assert_eq!(check(&cms, b"other").unwrap_err(), CmsError::WrongDigest);
}

#[test]
fn every_part_of_a_value_reads_without_a_panic() {
    for name in ["rsa-pss.p7s", "p384.p7s", "timestamp.p7s", "tsa.der"] {
        let whole = data(name);
        for end in 0..whole.len() {
            assert!(SignedData::from_der(&whole[..end]).is_err(), "{name}");
            assert!(Certificate::from_der(&whole[..end]).is_err(), "{name}");
        }
        for at in 0..whole.len() {
            for value in [0, 1, 0x7F, 0x80, 0x84, 0xFF] {
                let mut changed = whole.clone();
                changed[at] = value;
                let _ = SignedData::from_der(&changed);
                let _ = Certificate::from_der(&changed);
                let _ = TimeStamp::from_der(&changed);
            }
        }
    }
}

fn path(signer: &str, others: &[&str], time: i64) -> std::result::Result<usize, PathError> {
    let anchors = TrustAnchors::new([certificate("root")]);
    let others: Vec<Certificate> = others.iter().map(|name| certificate(name)).collect();
    anchors
        .path(&certificate(signer), &others, time, &BuiltinVerifier)
        .map(|path| path.len())
}

#[test]
fn a_path_leads_through_the_issuers_to_a_trusted_certificate() {
    for signer in ["rsa", "rsa2049", "p256", "p384", "p521", "signer", "tsa"] {
        assert_eq!(
            path(signer, &["rsa", "issuing"], IN_2026),
            Ok(3),
            "{signer}"
        );
    }
    assert_eq!(path("root", &[], IN_2026), Ok(1));
}

#[test]
fn a_path_with_a_fault_is_not_trusted() {
    let error = |signer, others: &[&str]| path(signer, others, IN_2026).unwrap_err();
    assert_eq!(error("rsa", &[]), PathError::NoTrustedIssuer);
    assert_eq!(
        error("below-leaf", &["p256", "issuing"]),
        PathError::NotAnIssuer
    );
    assert_eq!(
        error("too-deep", &["sub-issuer", "short-path"]),
        PathError::NotAnIssuer
    );
    assert_eq!(error("expired", &["issuing"]), PathError::NotValidAtTime);
    assert_eq!(
        error("critical", &["issuing"]),
        PathError::UnknownCriticalExtension
    );

    let mut der = data("signer.der");
    let last = der.len() - 1;
    der[last] ^= 1;
    let forged = Certificate::from_der(&der).unwrap();
    let anchors = TrustAnchors::new([certificate("issuing")]);
    assert_eq!(
        anchors.path(&forged, &[], IN_2026, &BuiltinVerifier),
        Err(PathError::Signature(VerifyError::Invalid))
    );
}
