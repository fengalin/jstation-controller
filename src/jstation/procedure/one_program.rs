use nom::{error::{self, Error}, IResult};

use crate::jstation::{
    data::{Program, ProgramData, ProgramId},
    take_split_bytes_u16, take_split_bytes_u8, take_u8, BufferBuilder, ProcedureBuilder, ProcedureId,
};

#[derive(Debug)]
pub struct OneProgramReq {
    pub id: ProgramId,
}

impl ProcedureId for OneProgramReq {
    const ID: u8 = 0x01;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for OneProgramReq {
    fn push_fixed_size_data(&self, buffer: &mut BufferBuilder) {
        buffer.push_fixed_size_data([
            self.id.bank().into(),
            self.id.nb().into(),
        ].into_iter());
    }
}

impl OneProgramReq {
    pub fn parse<'i>(input: &'i [u8], checksum: &mut u8) -> IResult<&'i [u8], OneProgramReq> {
        let (i, bank) = take_u8(input, checksum)?;
        let (i, nb) = take_u8(i, checksum)?;

        let id = ProgramId::try_from_raw(bank, nb).map_err(|err| {
            log::error!("OneProgramReq: {err}");

            nom::Err::Failure(nom::error::Error::new(
                input,
                nom::error::ErrorKind::TooLarge,
            ))
        })?;

        Ok((i, OneProgramReq { id }))
    }
}

#[derive(Debug)]
pub struct OneProgramResp {
    pub prog: Program,
}

impl OneProgramResp {
    pub fn from(prog: &Program) -> OneProgramRefResp<'_> {
        OneProgramRefResp(prog)
    }
}

impl ProcedureId for OneProgramResp {
    const ID: u8 = 0x02;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for OneProgramResp {
    fn push_fixed_size_data(&self, buffer: &mut BufferBuilder) {
        OneProgramRefResp(&self.prog).push_fixed_size_data(buffer)
    }

    fn push_variable_size_data(&self, buffer: &mut BufferBuilder) {
        OneProgramRefResp(&self.prog).push_variable_size_data(buffer)
    }
}

#[derive(Debug)]
pub struct OneProgramRefResp<'a>(pub &'a Program);

impl<'a> ProcedureId for OneProgramRefResp<'a> {
    const ID: u8 = OneProgramResp::ID;
    const VERSION: u8 = OneProgramResp::VERSION;
}

impl<'a> ProcedureBuilder for OneProgramRefResp<'a> {
    fn push_fixed_size_data(&self, buffer: &mut BufferBuilder) {
        buffer.push_fixed_size_data([
            self.0.id().bank().into(),
            self.0.id().nb().into(),
        ].into_iter());
    }

    fn push_variable_size_data(&self, buffer: &mut BufferBuilder) {
        let buf = Vec::<u8>::from_iter(self.0.data().serialize());
        buffer.push_variable_size_data(buf.into_iter());
    }
}

impl OneProgramResp {
    pub fn parse<'i>(input: &'i [u8], checksum: &mut u8) -> IResult<&'i [u8], OneProgramResp> {
        let (i, bank) = take_split_bytes_u8(input, checksum)?;
        let (i, nb) = take_split_bytes_u8(i, checksum)?;

        let id = ProgramId::try_from_raw(bank, nb).map_err(|err| {
            log::error!("OneProgramResp: {err}");

            nom::Err::Failure(nom::error::Error::new(
                input,
                nom::error::ErrorKind::TooLarge,
            ))
        })?;

        let (i, len) = take_split_bytes_u16(i, checksum)?;

        let (i, prog_data) = ProgramData::parse(i, checksum, len)
            .map_err(|err| {
                log::error!("OneProgramResp: {err}");

                nom::Err::Failure(Error::new(
                    input,
                    error::ErrorKind::LengthValue,
                ))
            })?;

        Ok((i, OneProgramResp { prog: Program::new(id, prog_data) }))
    }
}

/// Header message of a program dump in a J-Edit file.
///
/// Followed by the dumped program as a [`OneProgramResp`] message.
/// `id.nb()` is 0 for isolated single program files.
#[derive(Debug)]
pub struct OneProgramDump {
    pub id: ProgramId,
}

impl ProcedureId for OneProgramDump {
    const ID: u8 = 0x70;
    const VERSION: u8 = 1;
}

impl ProcedureBuilder for OneProgramDump {
    fn push_fixed_size_data(&self, buffer: &mut BufferBuilder) {
        // Unknown field is always 1 and null length always 0 in J-Edit files
        buffer.push_fixed_size_data(
            [self.id.bank().into(), self.id.nb().into(), 1]
                .into_iter()
                .chain(0u16.to_le_bytes()),
        );
    }
}

impl OneProgramDump {
    pub fn parse<'i>(input: &'i [u8], checksum: &mut u8) -> IResult<&'i [u8], OneProgramDump> {
        let (i, bank) = take_split_bytes_u8(input, checksum)?;
        let (i, nb) = take_split_bytes_u8(i, checksum)?;
        let (i, _unknown) = take_split_bytes_u8(i, checksum)?;
        let (i, _null_len) = take_split_bytes_u16(i, checksum)?;

        let id = ProgramId::try_from_raw(bank, nb).map_err(|err| {
            log::error!("OneProgramDump: {err}");

            nom::Err::Failure(nom::error::Error::new(
                input,
                nom::error::ErrorKind::TooLarge,
            ))
        })?;

        Ok((i, OneProgramDump { id }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        jstation::{sysex, Procedure, ProgramNb},
        midi::Channel,
    };

    #[test]
    fn one_program_dump_round_trip() {
        let id = ProgramId::new_user(ProgramNb::try_from(5).expect("valid number"));
        let bytes = OneProgramDump { id }.build_for(Channel::ALL);

        let (_, msg) = sysex::parse(&bytes).expect("valid message");

        let Procedure::OneProgramDump(dump) = msg.proc else {
            panic!("expected a OneProgramDump");
        };

        assert_eq!(dump.id, id);
    }

    #[test]
    fn one_program_dump_isolated_round_trip() {
        let id = ProgramId::new_user(ProgramNb::default());
        let bytes = OneProgramDump { id }.build_for(Channel::ALL);

        let (_, msg) = sysex::parse(&bytes).expect("valid message");

        let Procedure::OneProgramDump(dump) = msg.proc else {
            panic!("expected a OneProgramDump");
        };

        assert_eq!(dump.id, id);
    }
}
