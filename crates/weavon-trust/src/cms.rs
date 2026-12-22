pub(crate) mod algorithm;
mod build;
#[cfg(test)]
mod tests;
mod timestamp;

use crate::asn1::{
    DerError, INTEGER, OCTET_STRING, OID, Reader, SEQUENCE, SET, context, oid, unsigned,
};
use crate::crypto::{HashAlgorithm, SignatureAlgorithm, SignatureVerifier, VerifyError};
use crate::x509::Certificate;

pub(crate) use build::signed_data;
pub(crate) use timestamp::TimeStamp;

type Result<T> = std::result::Result<T, DerError>;

#[derive(Debug, Clone)]
pub(crate) struct SignedData {
    /// A signature of a PDF file has none, because the file is the content.
    pub(crate) content: Option<Vec<u8>>,
    content_type: Vec<u8>,
    pub(crate) certificates: Vec<Certificate>,
    signer: SignerInfo,
}

#[derive(Debug, Clone)]
struct SignerInfo {
    id: SignerId,
    hash: Option<HashAlgorithm>,
    algorithm: Option<SignatureAlgorithm>,
    attributes: Option<Attributes>,
    signature: Vec<u8>,
}

#[derive(Debug, Clone)]
enum SignerId {
    IssuerAndSerial { issuer: Vec<u8>, serial: Vec<u8> },
    KeyId(Vec<u8>),
}

#[derive(Debug, Clone)]
struct Attributes {
    /// The bytes that the signer signs, which have the tag of a SET (RFC
    /// 5652, 5.4).
    signed: Vec<u8>,
    content_type: Vec<u8>,
    message_digest: Vec<u8>,
    certificate: Option<CertificateDigest>,
}

#[derive(Debug, Clone)]
struct CertificateDigest {
    /// `None` for a hash that this crate does not know.
    hash: Option<HashAlgorithm>,
    digest: Vec<u8>,
}

#[derive(Debug, Clone)]
pub(crate) struct Signer {
    pub(crate) certificate: Certificate,
    pub(crate) algorithm: SignatureAlgorithm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmsError {
    WrongDigest,
    Verify(VerifyError),
    WrongCertificate,
    WrongContentType,
}

impl SignedData {
    pub(crate) fn from_der(der: &[u8]) -> Result<Self> {
        let mut outer = Reader::new(der);
        let mut info = outer.enter(SEQUENCE)?;
        outer.finish()?;
        if info.expect(OID)?.value != oid::SIGNED_DATA {
            return Err(DerError("the value is not a SignedData"));
        }
        let mut body = info.enter(context(0))?.enter(SEQUENCE)?;
        body.expect(INTEGER)?;
        body.expect(SET)?;
        let mut content_info = body.enter(SEQUENCE)?;
        let content_type = content_info.expect(OID)?.value.to_vec();
        let content = content_info
            .optional(context(0))?
            .map(|content| Reader::new(content.value).expect(OCTET_STRING))
            .transpose()?
            .map(|content| content.value.to_vec());
        let mut certificates = Vec::new();
        if let Some(set) = body.optional(context(0))? {
            let mut set = Reader::new(set.value);
            while !set.is_empty() {
                let certificate = set.any()?;
                if certificate.tag == SEQUENCE {
                    certificates.push(Certificate::from_der(certificate.whole)?);
                }
            }
        }
        body.optional(context(1))?;
        let mut signers = body.enter(SET)?;
        let signer = SignerInfo::read(signers.enter(SEQUENCE)?)?;
        if !signers.is_empty() {
            return Err(DerError("the signature has more than one signer"));
        }
        Ok(SignedData {
            content,
            content_type,
            certificates,
            signer,
        })
    }

    pub(crate) fn verify(
        &self,
        content_type: &[u8],
        message: &[u8],
        verifier: &dyn SignatureVerifier,
    ) -> std::result::Result<Signer, CmsError> {
        if self.content_type != content_type {
            return Err(CmsError::WrongContentType);
        }
        let unsupported = CmsError::Verify(VerifyError::Unsupported);
        let algorithm = self.signer.algorithm.ok_or(unsupported)?;
        let certificate = self
            .certificates
            .iter()
            .find(|certificate| self.signer.id.names(certificate))
            .ok_or(CmsError::WrongCertificate)?;
        let signed = match &self.signer.attributes {
            None => message,
            Some(attributes) => {
                let hash = self.signer.hash.ok_or(unsupported)?;
                if attributes.content_type != content_type {
                    return Err(CmsError::WrongContentType);
                }
                if attributes.message_digest != hash.digest(message) {
                    return Err(CmsError::WrongDigest);
                }
                attributes.names_certificate(certificate)?;
                &attributes.signed
            }
        };
        verifier
            .verify(
                certificate.public_key(),
                algorithm,
                signed,
                &self.signer.signature,
            )
            .map_err(CmsError::Verify)?;
        Ok(Signer {
            certificate: certificate.clone(),
            algorithm,
        })
    }
}

impl SignerId {
    fn names(&self, certificate: &Certificate) -> bool {
        match self {
            SignerId::IssuerAndSerial { issuer, serial } => {
                certificate.has_issuer_and_serial(issuer, serial)
            }
            SignerId::KeyId(id) => certificate.has_key_id(id),
        }
    }
}

impl SignerInfo {
    fn read(mut parts: Reader<'_>) -> Result<Self> {
        unsigned(parts.expect(INTEGER)?.value)?;
        let id = match parts.optional(SEQUENCE)? {
            Some(name) => {
                let mut name = Reader::new(name.value);
                SignerId::IssuerAndSerial {
                    issuer: name.expect(SEQUENCE)?.whole.to_vec(),
                    serial: name.expect(INTEGER)?.value.to_vec(),
                }
            }
            None => SignerId::KeyId(parts.expect(KEY_ID)?.value.to_vec()),
        };
        let hash = HashAlgorithm::from_oid(parts.enter(SEQUENCE)?.expect(OID)?.value);
        let attributes = parts
            .optional(context(0))?
            .map(|attributes| Attributes::read(attributes.value))
            .transpose()?;
        let algorithm = algorithm::signature_algorithm(parts.expect(SEQUENCE)?.value, hash)?;
        let signature = parts.expect(OCTET_STRING)?.value.to_vec();
        parts.optional(context(1))?;
        parts.finish()?;
        Ok(SignerInfo {
            id,
            hash,
            algorithm,
            attributes,
            signature,
        })
    }
}

/// The tag of `[0]` for a value with no parts, as `SubjectKeyIdentifier` has
/// it in a `SignerIdentifier`.
const KEY_ID: u8 = 0x80;

impl Attributes {
    fn read(value: &[u8]) -> Result<Self> {
        let mut attributes = Reader::new(value);
        let mut content_type = None;
        let mut message_digest = None;
        let mut certificate = None;
        while !attributes.is_empty() {
            let mut attribute = attributes.enter(SEQUENCE)?;
            let id = attribute.expect(OID)?.value;
            let mut values = attribute.enter(SET)?;
            let twice = DerError("a signed attribute occurs two times");
            if id == oid::CONTENT_TYPE {
                let found = values.expect(OID)?.value.to_vec();
                values.finish()?;
                content_type.replace(found).map_or(Ok(()), |_| Err(twice))?;
            } else if id == oid::MESSAGE_DIGEST {
                let found = values.expect(OCTET_STRING)?.value.to_vec();
                values.finish()?;
                message_digest
                    .replace(found)
                    .map_or(Ok(()), |_| Err(twice))?;
            } else if id == oid::SIGNING_CERTIFICATE_V2 {
                let found = certificate_digest(values.enter(SEQUENCE)?)?;
                certificate.replace(found).map_or(Ok(()), |_| Err(twice))?;
            }
        }
        let missing = DerError("the signed attributes lack the type or the digest of the content");
        Ok(Attributes {
            signed: crate::asn1::writer::tlv(SET, value),
            content_type: content_type.ok_or(missing)?,
            message_digest: message_digest.ok_or(missing)?,
            certificate,
        })
    }

    fn names_certificate(&self, certificate: &Certificate) -> std::result::Result<(), CmsError> {
        let Some(named) = &self.certificate else {
            return Ok(());
        };
        match named.hash {
            None => Err(CmsError::Verify(VerifyError::Unsupported)),
            Some(hash) if hash.digest(certificate.der()) == named.digest => Ok(()),
            Some(_) => Err(CmsError::WrongCertificate),
        }
    }
}

/// Reads the first `ESSCertIDv2` of a `SigningCertificateV2` (RFC 5035, 4).
fn certificate_digest(mut value: Reader<'_>) -> Result<CertificateDigest> {
    let mut first = value.enter(SEQUENCE)?.enter(SEQUENCE)?;
    let hash = match first.optional(SEQUENCE)? {
        None => Some(HashAlgorithm::Sha256),
        Some(algorithm) => HashAlgorithm::from_oid(Reader::new(algorithm.value).expect(OID)?.value),
    };
    let digest = first.expect(OCTET_STRING)?.value.to_vec();
    Ok(CertificateDigest { hash, digest })
}
