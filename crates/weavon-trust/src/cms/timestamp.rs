use crate::asn1::read_time;
use crate::asn1::{DerError, GENERALIZED_TIME, INTEGER, OCTET_STRING, OID, Reader, SEQUENCE};
use crate::crypto::HashAlgorithm;

/// The parts of a `TSTInfo` (RFC 3161, 2.4.2) that tie a time to a digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TimeStamp {
    pub(crate) hash: Option<HashAlgorithm>,
    pub(crate) digest: Vec<u8>,
    pub(crate) time: i64,
}

impl TimeStamp {
    pub(crate) fn from_der(der: &[u8]) -> Result<Self, DerError> {
        let mut info = Reader::new(der).enter(SEQUENCE)?;
        info.expect(INTEGER)?;
        info.expect(OID)?;
        let mut imprint = info.enter(SEQUENCE)?;
        let hash = HashAlgorithm::from_oid(imprint.enter(SEQUENCE)?.expect(OID)?.value);
        let digest = imprint.expect(OCTET_STRING)?.value.to_vec();
        info.expect(INTEGER)?;
        let time = read_time(info.expect(GENERALIZED_TIME)?)?;
        Ok(TimeStamp { hash, digest, time })
    }
}
