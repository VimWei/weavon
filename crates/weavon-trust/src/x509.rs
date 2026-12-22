mod path;
#[cfg(test)]
mod tests;

use crate::asn1::writer::{sequence, tlv};
use crate::asn1::{
    BIT_STRING, BOOLEAN, DerError, INTEGER, OCTET_STRING, OID, Reader, SEQUENCE, context, oid,
    read_time, unsigned,
};
use crate::cms::algorithm::signature_algorithm;
use crate::crypto::{Curve, PublicKey, SignatureAlgorithm};

pub use path::{PathError, TrustAnchors};

type Result<T> = std::result::Result<T, DerError>;

/// The bits of the `keyUsage` extension (RFC 5280, 4.2.1.3), bit 0 first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyUsage(u16);

impl KeyUsage {
    fn allows(self, bit: u32) -> bool {
        self.0 & (1 << bit) != 0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct BasicConstraints {
    is_issuer: bool,
    max_path_len: Option<u64>,
}

/// An X.509 certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    der: Vec<u8>,
    to_be_signed: Vec<u8>,
    serial: Vec<u8>,
    issuer: Vec<u8>,
    subject: Vec<u8>,
    not_before: i64,
    not_after: i64,
    public_key: PublicKey,
    basic_constraints: BasicConstraints,
    key_usage: Option<KeyUsage>,
    subject_key_id: Option<Vec<u8>>,
    stamps_time: bool,
    has_unknown_critical_extension: bool,
    algorithm: Option<SignatureAlgorithm>,
    signature: Vec<u8>,
}

impl Certificate {
    /// Reads a DER certificate.
    ///
    /// # Errors
    ///
    /// [`DerError`] when the bytes are not one certificate.
    pub fn from_der(der: &[u8]) -> Result<Self> {
        let mut outer = Reader::new(der);
        let mut certificate = outer.enter(SEQUENCE)?;
        outer.finish()?;
        let to_be_signed = certificate.expect(SEQUENCE)?;
        let outer_algorithm = certificate.expect(SEQUENCE)?;
        let signature = bit_string(certificate.expect(BIT_STRING)?.value)?;
        certificate.finish()?;

        let mut body = Reader::new(to_be_signed.value);
        body.optional(context(0))?;
        let serial = body.expect(INTEGER)?.value;
        if body.expect(SEQUENCE)?.whole != outer_algorithm.whole {
            return Err(DerError("a certificate names two signature algorithms"));
        }
        let issuer = body.expect(SEQUENCE)?.whole;
        let mut validity = body.enter(SEQUENCE)?;
        let not_before = read_time(validity.any()?)?;
        let not_after = read_time(validity.any()?)?;
        validity.finish()?;
        let subject = body.expect(SEQUENCE)?.whole;
        let public_key = public_key(body.expect(SEQUENCE)?.whole)?;
        let mut found = Certificate {
            der: der.to_vec(),
            to_be_signed: to_be_signed.whole.to_vec(),
            serial: serial.to_vec(),
            issuer: issuer.to_vec(),
            subject: subject.to_vec(),
            not_before,
            not_after,
            public_key,
            basic_constraints: BasicConstraints::default(),
            key_usage: None,
            subject_key_id: None,
            stamps_time: false,
            has_unknown_critical_extension: false,
            algorithm: signature_algorithm(outer_algorithm.value, None)?,
            signature: signature.to_vec(),
        };
        while !body.is_empty() {
            let field = body.any()?;
            if field.tag == context(3) {
                let mut extensions = Reader::new(field.value).enter(SEQUENCE)?;
                while !extensions.is_empty() {
                    found.extension(extensions.enter(SEQUENCE)?)?;
                }
            }
        }
        Ok(found)
    }

    fn extension(&mut self, mut extension: Reader<'_>) -> Result<()> {
        let id = extension.expect(OID)?.value;
        let critical = extension
            .optional(BOOLEAN)?
            .is_some_and(|flag| flag.value != [0]);
        let mut value = Reader::new(extension.expect(OCTET_STRING)?.value);
        extension.finish()?;
        if id == oid::BASIC_CONSTRAINTS {
            let mut parts = value.enter(SEQUENCE)?;
            self.basic_constraints = BasicConstraints {
                is_issuer: parts
                    .optional(BOOLEAN)?
                    .is_some_and(|flag| flag.value != [0]),
                max_path_len: parts
                    .optional(INTEGER)?
                    .map(|number| unsigned(number.value))
                    .transpose()?
                    .map(|digits| {
                        digits.iter().fold(0, |number: u64, &digit| {
                            number.saturating_mul(256) + u64::from(digit)
                        })
                    }),
            };
        } else if id == oid::KEY_USAGE {
            let bits = value.expect(BIT_STRING)?.value.get(1..).unwrap_or_default();
            let bits = bits
                .iter()
                .take(2)
                .enumerate()
                .fold(0u16, |all, (at, byte)| {
                    all | u16::from(byte.reverse_bits()) << (8 * at)
                });
            self.key_usage = Some(KeyUsage(bits));
        } else if id == oid::EXTENDED_KEY_USAGE {
            let mut purposes = value.enter(SEQUENCE)?;
            while !purposes.is_empty() {
                self.stamps_time |= purposes.expect(OID)?.value == oid::TIME_STAMPING;
            }
        } else if id == oid::SUBJECT_KEY_ID {
            self.subject_key_id = Some(value.expect(OCTET_STRING)?.value.to_vec());
        } else {
            self.has_unknown_critical_extension |= critical;
        }
        Ok(())
    }

    /// Returns the DER bytes of the certificate.
    pub fn der(&self) -> &[u8] {
        &self.der
    }

    /// Returns the public key.
    pub fn public_key(&self) -> &PublicKey {
        &self.public_key
    }

    /// Returns the DER bytes of the name of the owner.
    pub fn subject(&self) -> &[u8] {
        &self.subject
    }

    /// Returns the DER bytes of the name of the issuer.
    pub fn issuer(&self) -> &[u8] {
        &self.issuer
    }

    /// Returns the first and the last second in which the certificate is
    /// valid, as seconds after 1970-01-01T00:00:00Z.
    pub fn validity(&self) -> (i64, i64) {
        (self.not_before, self.not_after)
    }

    pub(crate) fn stamps_time(&self) -> bool {
        self.stamps_time
    }

    pub(crate) fn issuer_and_serial(&self) -> Vec<u8> {
        sequence(&[&self.issuer, &tlv(INTEGER, &self.serial)])
    }

    pub(crate) fn has_issuer_and_serial(&self, issuer: &[u8], serial: &[u8]) -> bool {
        self.issuer == issuer && self.serial == serial
    }

    pub(crate) fn has_key_id(&self, id: &[u8]) -> bool {
        self.subject_key_id.as_deref() == Some(id)
    }
}

fn bit_string(value: &[u8]) -> Result<&[u8]> {
    match value {
        [0, bytes @ ..] => Ok(bytes),
        _ => Err(DerError("a key or a signature is not a number of bytes")),
    }
}

fn public_key(info: &[u8]) -> Result<PublicKey> {
    let mut parts = Reader::new(info).enter(SEQUENCE)?;
    let mut algorithm = parts.enter(SEQUENCE)?;
    let id = algorithm.expect(OID)?.value;
    let bytes = bit_string(parts.expect(BIT_STRING)?.value)?;
    parts.finish()?;
    let other = || PublicKey::Other(info.to_vec());
    Ok(if id == oid::ED25519 {
        <[u8; 32]>::try_from(bytes).map_or_else(|_| other(), PublicKey::Ed25519)
    } else if id == oid::RSA {
        let mut numbers = Reader::new(bytes).enter(SEQUENCE)?;
        PublicKey::Rsa {
            modulus: unsigned(numbers.expect(INTEGER)?.value)?.to_vec(),
            exponent: unsigned(numbers.expect(INTEGER)?.value)?.to_vec(),
        }
    } else if id == oid::EC_PUBLIC_KEY {
        let curve = match algorithm.optional(OID)?.map(|name| name.value) {
            Some(oid::P256) => Curve::P256,
            Some(oid::P384) => Curve::P384,
            Some(oid::P521) => Curve::P521,
            _ => return Ok(other()),
        };
        PublicKey::Ecdsa {
            curve,
            point: bytes.to_vec(),
        }
    } else {
        other()
    })
}
