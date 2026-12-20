use nom::IResult;

use crate::jstation::{
    take_split_bytes_u16, take_split_bytes_u8, BufferBuilder, ProcedureBuilder, ProcedureId,
};

#[derive(Debug)]
pub struct BankDumpReq;

impl ProcedureId for BankDumpReq {
    const ID: u8 = 0x24;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for BankDumpReq {}

impl BankDumpReq {
    pub fn parse<'i>(input: &'i [u8], _checksum: &mut u8) -> IResult<&'i [u8], BankDumpReq> {
        Ok((input, BankDumpReq))
    }
}

#[derive(Debug, Copy, Clone)]
pub struct StartBankDumpResp {
    pub total_len: u16,
}

impl ProcedureId for StartBankDumpResp {
    const ID: u8 = 0x25;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for StartBankDumpResp {
    fn push_variable_size_data(&self, buffer: &mut BufferBuilder) {
        buffer.push_variable_size_data(self.total_len.to_le_bytes().into_iter());
    }
}

impl StartBankDumpResp {
    pub fn parse<'i>(input: &'i [u8], checksum: &mut u8) -> IResult<&'i [u8], StartBankDumpResp> {
        let (i, total_len_size) = take_split_bytes_u16(input, checksum)?;
        if total_len_size > 2 {
            // Quoting gstation-edit:
            // > For some reasons, data len in a bank export from J-Edit
            // > is 4 when the actual size to read is 2 just like
            // > for the regular StartBankDumpResponse sent by the J-Station
            log::debug!("Ingoring incorrect StartBankDumpResp size");
        }

        let (i, total_len) = take_split_bytes_u16(i, checksum)?;

        Ok((i, StartBankDumpResp { total_len }))
    }
}

#[derive(Debug, Default)]
pub struct EndBankDumpResp;

impl ProcedureId for EndBankDumpResp {
    const ID: u8 = 0x26;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for EndBankDumpResp {}

impl EndBankDumpResp {
    pub fn parse<'i>(input: &'i [u8], _checksum: &mut u8) -> IResult<&'i [u8], EndBankDumpResp> {
        Ok((input, EndBankDumpResp))
    }
}

/// Header message of a bank dump in a J-Edit file.
///
/// Followed by [`StartBankDumpResp`], the program dumps and [`EndBankDumpResp`].
/// The meaning of `value1` and `value2` is unknown. J-Edit writes 1 for both.
#[derive(Debug)]
pub struct BankDump {
    pub value1: u8,
    pub value2: u8,
}

impl ProcedureId for BankDump {
    const ID: u8 = 0x71;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for BankDump {
    fn push_fixed_size_data(&self, buffer: &mut BufferBuilder) {
        // Null length is always 0 in J-Edit files
        buffer.push_fixed_size_data(
            [self.value1, self.value2]
                .into_iter()
                .chain(0u16.to_le_bytes()),
        );
    }
}

impl BankDump {
    pub fn parse<'i>(input: &'i [u8], checksum: &mut u8) -> IResult<&'i [u8], BankDump> {
        let (i, value1) = take_split_bytes_u8(input, checksum)?;
        let (i, value2) = take_split_bytes_u8(i, checksum)?;
        let (i, _null_len) = take_split_bytes_u16(i, checksum)?;

        Ok((i, BankDump { value1, value2 }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{jstation::{sysex, Procedure}, midi::Channel};

    #[test]
    fn bank_dump_round_trip() {
        let bytes = BankDump { value1: 1, value2: 1 }.build_for(Channel::ALL);

        let (_, msg) = sysex::parse(&bytes).expect("valid message");

        let Procedure::BankDump(dump) = msg.proc else {
            panic!("expected a BankDump");
        };

        assert_eq!(dump.value1, 1);
        assert_eq!(dump.value2, 1);
    }

    #[test]
    fn start_bank_dump_resp_wire_format() {
        let bytes = StartBankDumpResp { total_len: 0x1234 }.build_for(Channel::ALL);

        assert_eq!(bytes.len(), 19);
        assert_eq!(bytes[0], 0xf0);
        assert_eq!(&bytes[1..4], &[0x00, 0x00, 0x10]);
        assert_eq!(bytes[4], 0x7e);
        assert_eq!(bytes[5], 0x54);
        assert_eq!(bytes[6], 0x25);
        assert_eq!(&bytes[7..9], &[0x00, 0x01]);
        // Length prefix counts raw bytes (2), not wire bytes
        assert_eq!(&bytes[9..13], &[0x00, 0x02, 0x00, 0x00]);
        assert_eq!(&bytes[13..17], &[0x00, 0x34, 0x00, 0x12]);

        let checksum = bytes[1..17].iter().fold(0u8, |acc, byte| acc ^ *byte);
        assert_eq!(bytes[17], checksum);
        assert_eq!(bytes[18], 0xf7);

        let (_, msg) = sysex::parse(&bytes).expect("valid message");

        let Procedure::StartBankDumpResp(resp) = msg.proc else {
            panic!("expected a StartBankDumpResp");
        };

        assert_eq!(resp.total_len, 0x1234);
    }

    #[test]
    fn start_bank_dump_resp_parses_jedit_length() {
        let mut bytes = StartBankDumpResp { total_len: 0x1234 }.build_for(Channel::ALL);

        // J-Edit writes 4 in the length field instead of 2
        bytes[9..13].copy_from_slice(&[0x00, 0x04, 0x00, 0x00]);
        bytes[17] = bytes[1..17].iter().fold(0u8, |acc, byte| acc ^ *byte);

        let (_, msg) = sysex::parse(&bytes).expect("valid message");

        let Procedure::StartBankDumpResp(resp) = msg.proc else {
            panic!("expected a StartBankDumpResp");
        };

        assert_eq!(resp.total_len, 0x1234);
    }
}
