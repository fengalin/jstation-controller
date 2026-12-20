//! J-Edit dump payload parsing and building.
//!
//! Payloads are raw concatenations of complete sysex messages.
//! A bank payload is a [`BankDump`] header, a [`StartBankDumpResp`],
//! one [`OneProgramDump`] followed by its [`OneProgramResp`] per program
//! and an [`EndBankDumpResp`].
//! A single program payload is a [`OneProgramDump`] followed by its [`OneProgramResp`].

use crate::{
    jstation::{
        procedure::{
            BankDump, EndBankDumpResp, OneProgramDump, OneProgramResp, Procedure, StartBankDumpResp,
        },
        sysex, Error, ProcedureBuilder, Program, ProgramId, ProgramNb,
    },
    midi::Channel,
};

#[derive(Debug, Clone, Copy)]
pub enum DumpKind {
    Bank,
    Program,
}

#[derive(Debug)]
pub enum Dump {
    /// A bank dump, programs in payload order.
    Bank(Vec<Program>),
    /// A single isolated program dump.
    Program(Program),
}

impl Dump {
    /// Parses a J-Edit dump payload.
    ///
    /// Dispatches on the first message to tell bank and single program payloads apart.
    pub fn parse(mut input: &[u8]) -> Result<Dump, Error> {
        let (rest, msg) = sysex::parse(input).map_err(Self::parse_err)?;
        input = rest;

        match msg.proc {
            Procedure::BankDump(_) => Self::parse_bank(input).map(Dump::Bank),
            Procedure::OneProgramDump(_) => Self::parse_program(input).map(Dump::Program),
            other => Err(Self::unexpected_proc(&other)),
        }
    }

    pub fn build_from_bank<'a>(programs: impl IntoIterator<Item = &'a Program>) -> Vec<u8> {
        let mut block = Vec::new();

        for prog in programs {
            block.extend(OneProgramDump { id: prog.id() }.build_for(Channel::ALL));
            block.extend(OneProgramResp::from(prog).build_for(Channel::ALL));
        }

        let total_len: u16 = block.len().try_into().expect("Bank dump size overflow");
        let mut bytes = BankDump {
            value1: 1,
            value2: 1,
        }
        .build_for(Channel::ALL);
        bytes.extend(StartBankDumpResp { total_len }.build_for(Channel::ALL));
        bytes.extend(block);
        bytes.extend(EndBankDumpResp.build_for(Channel::ALL));

        bytes
    }

    /// Builds an isolated single program payload from `prog`.
    ///
    /// The program number is set to 0 in both messages.
    pub fn build_from_program(prog: &Program) -> Vec<u8> {
        let id = ProgramId::new(prog.id().bank(), ProgramNb::default());
        let isolated = Program::new(id, prog.data().clone());

        let mut bytes = OneProgramDump { id }.build_for(Channel::ALL);
        bytes.extend(OneProgramResp::from(&isolated).build_for(Channel::ALL));

        bytes
    }

    fn parse_bank(mut input: &[u8]) -> Result<Vec<Program>, Error> {
        let mut programs = Vec::new();

        loop {
            let (rest, msg) = sysex::parse(input).map_err(Self::parse_err)?;
            input = rest;

            match msg.proc {
                Procedure::StartBankDumpResp(_) => {}
                Procedure::OneProgramDump(_) => {
                    let (rest, msg) = sysex::parse(input).map_err(Self::parse_err)?;
                    input = rest;

                    match msg.proc {
                        Procedure::OneProgramResp(resp) => programs.push(resp.prog),
                        other => return Err(Self::unexpected_proc(&other)),
                    }
                }
                Procedure::EndBankDumpResp(_) => break,
                other => return Err(Self::unexpected_proc(&other)),
            }
        }

        Ok(programs)
    }

    fn parse_program(input: &[u8]) -> Result<Program, Error> {
        let (_, msg) = sysex::parse(input).map_err(Self::parse_err)?;

        match msg.proc {
            Procedure::OneProgramResp(resp) => Ok(resp.prog),
            other => Err(Self::unexpected_proc(&other)),
        }
    }

    fn parse_err(err: nom::Err<nom::error::Error<&[u8]>>) -> Error {
        log::error!("Failed to parse dump payload: {err}");

        Error::Parse
    }

    fn unexpected_proc(proc: &Procedure) -> Error {
        log::error!("Unexpected procedure in dump payload: {proc:?}");

        Error::with_context("Unexpected message in dump payload", Error::Parse)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::jstation::{
        data::ProgramData, dsp, prelude::ProgramParameter, split_bytes, ProgramsBank,
    };

    pub(crate) fn program_data(name: &str, seed: u8) -> ProgramData {
        let mut wire = Vec::new();
        let mut checksum = 0;

        for i in 0..ProgramData::PARAM_COUNT {
            for byte in split_bytes::from_u8(seed.wrapping_add(i as u8)) {
                wire.push(byte);
                checksum ^= byte;
            }
        }

        for byte in name.bytes().chain(std::iter::once(0)) {
            for split in split_bytes::from_u8(byte) {
                wire.push(split);
                checksum ^= split;
            }
        }

        let len = (ProgramData::PARAM_COUNT + name.len() + 1) as u16;
        let (_, mut data) =
            ProgramData::parse(&wire, &mut checksum, len).expect("valid program data");

        // Sanitize parameter values through the dsp so set_from accepts them
        dsp::Dsp::default().store(&mut data);
        data.store_name(name);

        data
    }

    pub(crate) fn program(bank: ProgramsBank, nb: u8, name: &str, seed: u8) -> Program {
        let nb = ProgramNb::try_from(nb).expect("valid program number");

        Program::new(ProgramId::new(bank, nb), program_data(name, seed))
    }

    fn assert_same_program(a: &Program, b: &Program) {
        assert_eq!(a.id(), b.id());
        assert_eq!(a.name(), b.name());
        assert_eq!(
            a.data().serialize().collect::<Vec<_>>(),
            b.data().serialize().collect::<Vec<_>>()
        );
    }

    #[test]
    fn bank_payload_round_trip() {
        let programs = vec![
            program(ProgramsBank::User, 0, "Clean", 1),
            program(ProgramsBank::User, 5, "Crunch", 2),
            program(ProgramsBank::Factory, 3, "Lead", 3),
        ];

        let bytes = Dump::build_from_bank(&programs);

        let Dump::Bank(parsed) = Dump::parse(&bytes).expect("valid bank payload") else {
            panic!("expected a bank payload");
        };

        assert_eq!(parsed.len(), programs.len());

        for (parsed, prog) in parsed.iter().zip(programs.iter()) {
            assert_same_program(parsed, prog);
        }
    }

    #[test]
    fn program_payload_round_trip() {
        let prog = program(ProgramsBank::User, 7, "Solo", 9);
        let bytes = Dump::build_from_program(&prog);

        let Dump::Program(parsed) = Dump::parse(&bytes).expect("valid program payload") else {
            panic!("expected a program payload");
        };

        assert_eq!(parsed.id().bank(), ProgramsBank::User);
        assert_eq!(parsed.id().nb(), ProgramNb::default());
        assert_eq!(parsed.name(), prog.name());
        assert_eq!(
            parsed.data().serialize().collect::<Vec<_>>(),
            prog.data().serialize().collect::<Vec<_>>()
        );
    }

    #[test]
    fn parse_rejects_garbage() {
        assert!(Dump::parse(&[0x01, 0x02, 0x03]).is_err());
    }

    #[test]
    fn parse_rejects_unexpected_first_message() {
        let bytes = EndBankDumpResp.build_for(Channel::ALL);

        assert!(Dump::parse(&bytes).is_err());
    }

    #[test]
    fn parse_bank_rejects_missing_program_message() {
        let id = ProgramId::new_user(ProgramNb::default());
        let mut bytes = OneProgramDump { id }.build_for(Channel::ALL);
        bytes.extend(EndBankDumpResp.build_for(Channel::ALL));

        assert!(Dump::parse(&bytes).is_err());
    }
}
