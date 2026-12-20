pub mod data;
pub use data::{dsp, CCParameter, Program, ProgramData, ProgramId, ProgramNb, ProgramsBank};

pub mod dump;

mod error;
pub use error::Error;

mod interface;
pub use interface::{Interface, Listener};

mod midi;
pub use midi::*;

pub mod procedure;
pub use procedure::{Procedure, ProcedureBuilder, ProcedureId};

pub mod prelude {
    pub use super::data::{
        BoolParameter, CCParameterSetter, ConstRangeParameter, DiscreteParameter, ParameterSetter,
        ProgramParameter, VariableRangeParameter,
    };
    pub use super::JStationImpl;
}

use std::{collections::BTreeMap, sync::Arc};

use dump::Dump;
use prelude::*;

pub struct JStation {
    iface: Interface,
    dsp: dsp::Dsp,
    bank: ProgramsBank,
    programs: BTreeMap<ProgramId, Program>,
    cur_prog_id: Option<ProgramId>,
    has_changed: bool,
    pending_factory_request: Option<ProgramId>,
    bank_dump_in_progress: bool,
    restore: Option<Restore>,
    restore_outcome: Option<Result<usize, Error>>,
}

/// A bank restore being written to the device, one program at a time.
struct Restore {
    programs: Vec<Program>,
    /// Index of the program being stored, waiting for its acknowledgment.
    next: usize,
}

/// Progress of a bank restore running on the device.
pub struct RestoreProgress<'a> {
    /// 1-based index of the program being stored.
    pub current: usize,
    pub total: usize,
    pub name: &'a str,
}

impl JStation {
    pub fn new(app_name: Arc<str>) -> Self {
        JStation {
            iface: Interface::new(app_name),
            dsp: dsp::Dsp::default(),
            bank: ProgramsBank::default(),
            programs: BTreeMap::new(),
            cur_prog_id: None,
            has_changed: false,
            pending_factory_request: None,
            bank_dump_in_progress: false,
            restore: None,
            restore_outcome: None,
        }
    }

    fn load_prog(&mut self, prog_id: ProgramId) -> Result<(), Error> {
        if let Some(prog) = self.programs.get(&prog_id) {
            self.dsp.set_from(prog.data()).unwrap();
        } else if let Err(err) = self.iface.request_program(prog_id) {
            self.cur_prog_id = None;

            return Err(err);
        }

        Ok(())
    }

    fn update_has_changed(&mut self) {
        let cur_prog = self
            .cur_prog_id
            .and_then(|prog_id| self.programs.get(&prog_id));
        if let Some(cur_prog) = cur_prog {
            self.has_changed = self.dsp.has_changed(cur_prog.data());
        }
    }

    fn next_missing_factory_program(&self) -> Option<ProgramId> {
        ProgramNb::enumerate()
            .map(ProgramId::new_factory)
            .find(|prog_id| !self.programs.contains_key(prog_id))
    }

    fn start_factory_download(&mut self) {
        // Downloads and restores must not interleave on the device
        if !self.bank.is_factory()
            || self.pending_factory_request.is_some()
            || self.restore.is_some()
        {
            return;
        }

        if let Some(prog_id) = self.next_missing_factory_program() {
            match self.iface.request_program(prog_id) {
                Ok(()) => self.pending_factory_request = Some(prog_id),
                Err(err) => log::error!("Factory download request failed: {err}"),
            }
        }
    }

    fn advance_factory_download(&mut self) {
        self.pending_factory_request = None;
        self.start_factory_download();
    }

    fn store_program(&mut self, prog: &Program) -> Result<(), Error> {
        if prog.id().bank().is_factory() {
            return Err(Error::FactoryBankReadOnly);
        }

        self.iface.store_program(prog)
    }

    fn advance_restore(&mut self) {
        let Some(mut restore) = self.restore.take() else {
            return;
        };

        let acked = &restore.programs[restore.next..restore.next + 1];
        if let Err(err) = self.merge_programs(acked) {
            log::error!("Restore import failed: {err}");
            self.restore_outcome = Some(Err(err));
            return;
        }
        restore.next += 1;

        if restore.next < restore.programs.len() {
            match self.store_program(&restore.programs[restore.next]) {
                Ok(()) => self.restore = Some(restore),
                Err(err) => {
                    log::error!("Restore store failed: {err}");
                    self.restore_outcome = Some(Err(err));
                }
            }
        } else {
            self.restore_outcome = Some(Ok(restore.programs.len()));
        }
    }

    /// Merges `programs` into the program cache, keyed by their own ids.
    ///
    /// When the current program is among them, applies its data to the dsp.
    /// Does not write to the device.
    fn merge_programs(&mut self, programs: &[Program]) -> Result<(), Error> {
        for prog in programs {
            let id = prog.id();
            self.programs
                .insert(id, Program::new(id, prog.data().clone()));

            if self.cur_prog_id == Some(id) {
                let prog = self.programs.get(&id).expect("program inserted above");
                self.dsp.set_from(prog.data())?;
            }
        }

        self.update_has_changed();

        Ok(())
    }
}

impl JStationImpl for JStation {
    type Inner = Self;

    fn inner(&self) -> &Self::Inner {
        self
    }

    fn inner_mut(&mut self) -> &mut Self::Inner {
        self
    }

    fn iface(&self) -> &Interface {
        &self.iface
    }

    fn iface_mut(&mut self) -> &mut Interface {
        &mut self.iface
    }

    fn dsp(&self) -> &dsp::Dsp {
        &self.dsp
    }

    fn cur_prog_id(&self) -> Option<ProgramId> {
        self.cur_prog_id
    }

    fn programs_bank(&self) -> ProgramsBank {
        self.bank
    }

    fn factory_download_in_progress(&self) -> bool {
        self.pending_factory_request.is_some()
    }

    fn bank_dump_in_progress(&self) -> bool {
        self.bank_dump_in_progress
    }

    fn get_program(&self, prog_id: ProgramId) -> Option<&Program> {
        self.programs.get(&prog_id)
    }

    fn has_changed(&self) -> bool {
        self.has_changed
    }

    fn clear(&mut self) {
        self.iface.clear();
        self.bank = ProgramsBank::default();
        self.programs.clear();
        self.cur_prog_id = None;
        self.has_changed = false;
        self.pending_factory_request = None;
        self.bank_dump_in_progress = false;
        self.restore = None;
        self.restore_outcome = None;
    }

    fn handle_device(&mut self, msg: Message) -> Result<(), Error> {
        use Message::*;
        match msg {
            SysEx(sysex) => {
                use Procedure::*;
                match Arc::try_unwrap(sysex).unwrap().proc {
                    NotifyStore(resp) => {
                        // Stores are paced by their Ok acks while restoring
                        if self.restore.is_none() {
                            let prog_id = ProgramId::new_user(resp.nb);
                            self.cur_prog_id = Some(prog_id);
                            self.iface.request_program(prog_id).expect("Not connected");
                            self.has_changed = false;
                        }
                    }
                    NotifyUtility(_) => {
                        self.iface
                            .request_utility_settings()
                            .expect("Not connected");
                    }
                    WhoAmIResp(resp) => {
                        self.programs.clear();

                        self.iface.have_who_am_i_resp(resp).inspect_err(|_| {
                            self.clear();
                        })?;
                    }
                    UtilitySettingsResp(resp) => {
                        self.dsp.utility_settings = resp.try_into()?;

                        if self.programs.is_empty() {
                            self.iface.bank_dump()?;
                            self.bank_dump_in_progress = true;
                        }
                        // When changing channel from the J-Station,
                        // `NotifyUtility` is sent on the new channel.
                        // Better change the channel from the application instead.
                    }
                    ProgramIndicesResp(_) => (),
                    OneProgramResp(resp) => {
                        let prog_id = resp.prog.id();
                        let download_response = self.pending_factory_request == Some(prog_id);

                        if !download_response && self.cur_prog_id.is_some() {
                            self.dsp.set_from(resp.prog.data())?;
                        }

                        self.programs.insert(prog_id, resp.prog);

                        if download_response {
                            self.advance_factory_download();
                        }
                    }
                    ProgramUpdateResp(resp) => {
                        self.dsp.set_from(&resp.prog_data)?;
                        self.has_changed = resp.has_changed;

                        let prog = self
                            .programs
                            .iter()
                            .find(|(_, prog)| !self.dsp.has_changed(prog.data()));

                        if let Some((_, prog)) = prog {
                            self.cur_prog_id = Some(prog.id());
                        } else {
                            // This can occur on startup when the program on device `has_changed`
                            // or if a factory program is selected.
                            self.cur_prog_id = None;
                            return Err(Error::ProgramIdenticationFailure);
                        }
                    }
                    StartBankDumpResp(_) => {
                        self.bank = ProgramsBank::default();
                    }
                    EndBankDumpResp(_) => {
                        self.bank_dump_in_progress = false;
                        self.iface.program_update_req()?;
                    }
                    ToMessageResp(resp) => match resp.res {
                        Ok(req_proc) => {
                            log::debug!("Proc. x{req_proc:02x}: Ok");

                            if req_proc == procedure::OneProgramResp::ID {
                                self.advance_restore();
                            }
                        }
                        Err(err) => panic!("{err}"),
                    },
                    other => {
                        log::debug!("Unhandled {other:?}");
                    }
                }
            }
            ChannelVoice(cv) => {
                use channel_voice::Message::*;
                match cv.msg {
                    CC(cc) => match self.dsp.set_cc(cc) {
                        Ok(Some(_)) => self.update_has_changed(),
                        Ok(None) => log::trace!("Unchanged value for {cc:?}"),
                        Err(err) => log::warn!("{err}"),
                    },
                    ProgramChange(prog_id) => {
                        self.cur_prog_id = Some(prog_id);
                        self.bank = prog_id.bank();

                        self.load_prog(prog_id)?;
                        self.start_factory_download();
                    }
                }
            }
        }

        Ok(())
    }

    fn change_program(&mut self, id: ProgramId) -> Result<(), Error> {
        self.iface.change_program(id)?;

        self.cur_prog_id = Some(id);
        self.has_changed = false;

        self.load_prog(id)?;

        Ok(())
    }

    fn store_to(&mut self, nb: ProgramNb) -> Result<(), Error> {
        let prog_id = ProgramId::new_user(nb);

        if self.cur_prog_id != Some(prog_id) {
            self.iface
                .change_program(prog_id)
                .expect("Changing to known user program");
            self.bank = ProgramsBank::User;
            self.cur_prog_id = Some(prog_id);
        }

        let prog = self
            .programs
            .get_mut(&prog_id)
            .expect("Storing to selected and known program");

        if self.dsp.has_changed(prog.data()) {
            self.dsp.store(prog.data_mut());

            // Technically, the program is actually stored on
            // device after reception of the Ok ack for proc x02.
            self.iface.store_program(prog)?;

            self.has_changed = false;
        }

        Ok(())
    }

    fn import_program(&mut self, program: &Program) -> Result<(), Error> {
        let Some(cur_prog_id) = self.cur_prog_id else {
            log::debug!("No current program to import into");

            return Ok(());
        };
        if cur_prog_id.bank().is_factory() {
            return Err(Error::FactoryBankReadOnly);
        }

        self.programs.insert(
            cur_prog_id,
            Program::new(cur_prog_id, program.data().clone()),
        );

        let prog = self
            .programs
            .get(&cur_prog_id)
            .expect("program inserted above");

        if self.dsp.has_changed(prog.data()) {
            self.dsp.set_from(prog.data())?;
            self.iface.store_program(prog)?;
        }

        self.update_has_changed();

        Ok(())
    }

    fn start_restore(&mut self, programs: &[Program]) -> Result<(), Error> {
        if self.factory_download_in_progress() {
            return Err(Error::FactoryDownloadInProgress);
        }
        assert!(self.restore.is_none(), "restore already running");

        if programs.iter().any(|prog| prog.id().bank().is_factory()) {
            return Err(Error::FactoryBankReadOnly);
        }
        let first = programs.first().expect("no programs to restore");

        self.store_program(first)?;
        self.restore = Some(Restore {
            programs: programs
                .iter()
                .map(|prog| Program::new(prog.id(), prog.data().clone()))
                .collect(),
            next: 0,
        });

        Ok(())
    }

    fn cancel_restore(&mut self) {
        self.restore = None;
    }

    fn restore_progress(&self) -> Option<RestoreProgress<'_>> {
        self.restore.as_ref().map(|restore| {
            let prog = &restore.programs[restore.next];

            RestoreProgress {
                current: restore.next + 1,
                total: restore.programs.len(),
                name: prog.name(),
            }
        })
    }

    fn take_restore_outcome(&mut self) -> Option<Result<usize, Error>> {
        self.restore_outcome.take()
    }

    fn export_bank(&self) -> Option<Vec<u8>> {
        let programs = self
            .programs
            .values()
            .filter(|prog| prog.id().bank() == self.bank)
            .map(|prog| Program::new(prog.export_id(), prog.data().clone()))
            .collect::<Vec<_>>();

        (!programs.is_empty()).then(|| Dump::build_from_bank(&programs))
    }

    fn export_program(&self) -> Option<Vec<u8>> {
        self.cur_prog_id
            .and_then(|prog_id| self.programs.get(&prog_id))
            .map(|prog| {
                Dump::build_from_program(&Program::new(prog.export_id(), prog.data().clone()))
            })
    }

    fn undo(&mut self) -> Result<(), Error> {
        self.iface.reload_program()?;
        if let Some(cur_prog_id) = self.cur_prog_id {
            self.load_prog(cur_prog_id)?;
        }

        self.has_changed = false;

        Ok(())
    }

    fn rename(&mut self, name: impl ToString) {
        self.dsp.name = ProgramData::format_name(name.to_string());
        self.update_has_changed();
    }

    fn select_bank(&mut self, bank: ProgramsBank) {
        self.bank = bank;
        self.start_factory_download();
    }

    fn update_param(&mut self, param: dsp::Parameter) {
        if self.dsp.set(param).is_some() {
            if let Some(cc) = param.to_cc() {
                // FIXME handle the error
                let _ = self.iface.send_cc(cc);
            } else {
                log::error!("No CC for {:?}", param);
            }

            self.update_has_changed();
        }
    }

    fn update_utility_settings(&mut self, settings: dsp::UtilitySettings) {
        if let Err(err) = self.iface.update_utility_settings(settings) {
            log::debug!("Failed to update device utility settings: {err}");
        }

        if self.dsp.utility_settings.midi_channel != settings.midi_channel {
            self.iface.change_chan(settings.midi_channel.into())
        }

        self.dsp.utility_settings = settings;
    }
}

/// `JStationImpl` common interface.
///
/// This trait can be implemented by decorators so they get
/// access to base implementation without the need to redefine
/// every methods.
pub trait JStationImpl {
    type Inner: JStationImpl;

    fn inner(&self) -> &Self::Inner;

    fn inner_mut(&mut self) -> &mut Self::Inner;

    fn iface(&self) -> &Interface {
        self.inner().iface()
    }

    fn iface_mut(&mut self) -> &mut Interface {
        self.inner_mut().iface_mut()
    }

    fn dsp(&self) -> &dsp::Dsp {
        self.inner().dsp()
    }

    fn cur_prog_id(&self) -> Option<ProgramId> {
        self.inner().cur_prog_id()
    }

    fn programs_bank(&self) -> ProgramsBank {
        self.inner().programs_bank()
    }

    /// Returns whether a factory bank download is running.
    fn factory_download_in_progress(&self) -> bool {
        self.inner().factory_download_in_progress()
    }

    /// Returns whether the user bank dump is in progress.
    fn bank_dump_in_progress(&self) -> bool {
        self.inner().bank_dump_in_progress()
    }

    fn get_program(&self, prog_id: ProgramId) -> Option<&Program> {
        self.inner().get_program(prog_id)
    }

    fn has_changed(&self) -> bool {
        self.inner().has_changed()
    }

    fn refresh(&mut self) -> Result<(), Error> {
        self.iface_mut().refresh()
    }

    fn clear(&mut self) {
        self.inner_mut().clear();
    }

    fn tuner_on(&mut self) -> Result<(), Error> {
        self.iface_mut().tuner_on()
    }

    fn tuner_off(&mut self) -> Result<(), Error> {
        self.iface_mut().tuner_off()
    }

    fn handle_device(&mut self, msg: Message) -> Result<(), Error> {
        self.inner_mut().handle_device(msg)
    }

    fn change_program(&mut self, id: ProgramId) -> Result<(), Error> {
        self.inner_mut().change_program(id)
    }

    fn store_to(&mut self, nb: ProgramNb) -> Result<(), Error> {
        self.inner_mut().store_to(nb)
    }

    /// Replaces the current program with an imported one.
    ///
    /// Pushes the imported data to the device when it differs from the current state.
    /// Does nothing when no program is current.
    fn import_program(&mut self, program: &Program) -> Result<(), Error> {
        self.inner_mut().import_program(program)
    }

    /// Starts restoring `programs` on the device, one store at a time.
    ///
    /// Advances on each store acknowledgment. Fails when a factory bank
    /// download is running or a program targets the read-only factory bank.
    fn start_restore(&mut self, programs: &[Program]) -> Result<(), Error> {
        self.inner_mut().start_restore(programs)
    }

    /// Cancels the running restore, leaving the device half restored.
    fn cancel_restore(&mut self) {
        self.inner_mut().cancel_restore();
    }

    /// Returns the progress of the running restore, if any.
    fn restore_progress(&self) -> Option<RestoreProgress<'_>> {
        self.inner().restore_progress()
    }

    /// Takes the outcome of a finished restore, if any.
    fn take_restore_outcome(&mut self) -> Option<Result<usize, Error>> {
        self.inner_mut().take_restore_outcome()
    }

    /// Builds a J-Edit bank dump payload from the selected bank's loaded programs.
    ///
    /// Returns `None` when the selected bank has no loaded programs.
    /// Factory presets are written with user bank ids, so the payload can be
    /// imported into a user bank by any application.
    fn export_bank(&self) -> Option<Vec<u8>> {
        self.inner().export_bank()
    }

    /// Builds an isolated J-Edit dump payload for the current program.
    ///
    /// Returns `None` when no program is current.
    /// Factory presets are written with user bank ids.
    fn export_program(&self) -> Option<Vec<u8>> {
        self.inner().export_program()
    }

    fn undo(&mut self) -> Result<(), Error> {
        self.inner_mut().undo()
    }

    fn rename(&mut self, name: impl ToString) {
        self.inner_mut().rename(name);
    }

    fn select_bank(&mut self, bank: ProgramsBank) {
        self.inner_mut().select_bank(bank);
    }

    fn update_param(&mut self, param: dsp::Parameter) {
        self.inner_mut().update_param(param);
    }

    fn update_utility_settings(&mut self, settings: dsp::UtilitySettings) {
        self.inner_mut().update_utility_settings(settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jstation::dump::tests::{program, program_data};
    use crate::midi::Channel;

    fn jstation() -> JStation {
        JStation::new(Arc::from("test"))
    }

    fn is_not_connected(err: &Error) -> bool {
        match err {
            Error::MidiNotConnected => true,
            Error::WithContext { source, .. } => {
                source.downcast_ref::<Error>().is_some_and(is_not_connected)
            }
            _ => false,
        }
    }

    #[test]
    fn merge_programs_into_cache() {
        let mut jstation = jstation();
        let programs = vec![
            program(ProgramsBank::User, 0, "Clean", 1),
            program(ProgramsBank::User, 5, "Crunch", 2),
        ];

        jstation.merge_programs(&programs).expect("import succeeds");

        assert_eq!(jstation.programs.len(), 2);

        for prog in &programs {
            let stored = jstation.programs.get(&prog.id()).expect("program stored");
            assert_eq!(stored.name(), prog.name());
            assert_eq!(
                stored.data().serialize().collect::<Vec<_>>(),
                prog.data().serialize().collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn merge_programs_updates_current_program() {
        let mut jstation = jstation();
        let id = ProgramId::new_user(ProgramNb::try_from(2).expect("valid number"));
        let prog = program(ProgramsBank::User, 2, "Lead", 7);

        jstation.cur_prog_id = Some(id);
        jstation
            .programs
            .insert(id, Program::new(id, program_data("Old", 3)));

        // No connection needed, merge_programs does not write to the device
        jstation.merge_programs(&[prog]).expect("import succeeds");

        let stored = jstation.programs.get(&id).expect("program stored");
        assert_eq!(stored.name(), "Lead");
        assert!(!jstation.dsp.has_changed(stored.data()));
    }

    #[test]
    fn import_program_without_current_program_is_noop() {
        let mut jstation = jstation();
        let prog = program(ProgramsBank::User, 0, "Solo", 9);

        jstation.import_program(&prog).expect("no current program");

        assert!(jstation.programs.is_empty());
    }

    #[test]
    fn import_program_replaces_current_program() {
        let mut jstation = jstation();
        let id = ProgramId::new_user(ProgramNb::try_from(4).expect("valid number"));
        jstation.cur_prog_id = Some(id);
        jstation
            .programs
            .insert(id, Program::new(id, program_data("Old", 3)));

        let prog = program(ProgramsBank::User, 0, "Solo", 9);
        let err = jstation
            .import_program(&prog)
            .expect_err("push fails when disconnected");
        assert!(is_not_connected(&err), "unexpected error: {err:?}");

        let stored = jstation.programs.get(&id).expect("program stored");
        assert_eq!(stored.id(), id);
        assert_eq!(stored.name(), "Solo");
    }

    #[test]
    fn import_program_refused_for_factory_current() {
        let mut jstation = jstation();
        jstation.cur_prog_id = Some(ProgramId::new_factory(ProgramNb::default()));
        let prog = program(ProgramsBank::User, 0, "Solo", 9);

        assert!(matches!(
            jstation.import_program(&prog),
            Err(Error::FactoryBankReadOnly)
        ));
        assert!(jstation.programs.is_empty());
    }

    fn store_ack() -> Message {
        let bytes = procedure::ToMessageResp {
            res: Ok(procedure::OneProgramResp::ID),
        }
        .build_for(Channel::ALL);
        let (_, msg) = midi::sysex::parse(&bytes).expect("valid sysex");

        Message::SysEx(Arc::new(msg))
    }

    #[test]
    fn restore_advances_on_store_ack() {
        let mut jstation = jstation();
        let programs = vec![
            program(ProgramsBank::User, 0, "A", 1),
            program(ProgramsBank::User, 1, "B", 2),
        ];
        // Simulate a running restore with the first store in flight.
        jstation.restore = Some(Restore { programs, next: 0 });

        jstation.handle_device(store_ack()).expect("ack handled");

        let first = ProgramId::new_user(ProgramNb::default());
        assert!(jstation.programs.contains_key(&first));
        // The next store fails (not connected), ending the restore with an error.
        assert!(jstation.restore.is_none());
        assert!(matches!(jstation.take_restore_outcome(), Some(Err(_))));
    }

    #[test]
    fn restore_completes_after_last_ack() {
        let mut jstation = jstation();
        jstation.restore = Some(Restore {
            programs: vec![program(ProgramsBank::User, 0, "A", 1)],
            next: 0,
        });

        jstation.handle_device(store_ack()).expect("ack handled");

        assert!(jstation.restore.is_none());
        assert!(matches!(jstation.take_restore_outcome(), Some(Ok(1))));
    }

    #[test]
    fn cancel_restore_ignores_late_ack() {
        let mut jstation = jstation();
        jstation.restore = Some(Restore {
            programs: vec![program(ProgramsBank::User, 0, "A", 1)],
            next: 0,
        });

        jstation.cancel_restore();
        jstation.handle_device(store_ack()).expect("ack handled");

        assert!(jstation.restore.is_none());
        assert!(jstation.take_restore_outcome().is_none());
    }

    #[test]
    fn start_restore_refused_during_factory_download() {
        let mut jstation = jstation();
        jstation.pending_factory_request = Some(ProgramId::new_factory(ProgramNb::default()));
        let prog = program(ProgramsBank::User, 0, "A", 1);

        assert!(matches!(
            jstation.start_restore(std::slice::from_ref(&prog)),
            Err(Error::FactoryDownloadInProgress)
        ));
    }

    #[test]
    fn start_restore_refused_for_factory_programs() {
        let mut jstation = jstation();
        let prog = program(ProgramsBank::Factory, 0, "A", 1);

        assert!(matches!(
            jstation.start_restore(std::slice::from_ref(&prog)),
            Err(Error::FactoryBankReadOnly)
        ));
    }

    #[test]
    fn end_bank_dump_resp_clears_bank_dump_in_progress() {
        let mut jstation = jstation();
        jstation.bank_dump_in_progress = true;

        let bytes = procedure::EndBankDumpResp.build_for(Channel::ALL);
        let (_, msg) = midi::sysex::parse(&bytes).expect("valid sysex");
        // The program update request fails (not connected) once the flag is cleared.
        let _ = jstation.handle_device(Message::SysEx(Arc::new(msg)));

        assert!(!jstation.bank_dump_in_progress());
    }

    #[test]
    fn clear_resets_bank_dump_in_progress() {
        let mut jstation = jstation();
        jstation.bank_dump_in_progress = true;

        jstation.clear();

        assert!(!jstation.bank_dump_in_progress());
    }

    #[test]
    fn export_bank_round_trip() {
        let mut jstation = jstation();
        let programs = vec![
            program(ProgramsBank::User, 1, "Clean", 1),
            program(ProgramsBank::User, 8, "Crunch", 2),
        ];
        jstation.merge_programs(&programs).expect("import succeeds");

        let bytes = jstation.export_bank().expect("user bank programs loaded");

        let Dump::Bank(parsed) = Dump::parse(&bytes).expect("valid bank payload") else {
            panic!("expected a bank payload");
        };

        assert_eq!(parsed.len(), programs.len());

        for (parsed, prog) in parsed.iter().zip(programs.iter()) {
            assert_eq!(parsed.id(), prog.id());
            assert_eq!(parsed.name(), prog.name());
        }
    }

    #[test]
    fn export_bank_filters_selected_bank() {
        let mut jstation = jstation();
        let programs = vec![
            program(ProgramsBank::User, 1, "Clean", 1),
            program(ProgramsBank::Factory, 1, "Factory Clean", 2),
        ];
        jstation.merge_programs(&programs).expect("import succeeds");

        let bytes = jstation.export_bank().expect("user bank programs loaded");
        let Dump::Bank(parsed) = Dump::parse(&bytes).expect("valid bank payload") else {
            panic!("expected a bank payload");
        };
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id().bank(), ProgramsBank::User);

        jstation.select_bank(ProgramsBank::Factory);

        let bytes = jstation
            .export_bank()
            .expect("factory bank programs loaded");
        let Dump::Bank(parsed) = Dump::parse(&bytes).expect("valid bank payload") else {
            panic!("expected a bank payload");
        };
        assert_eq!(parsed.len(), 1);
        // Factory presets are exported with user bank ids.
        assert_eq!(parsed[0].id().bank(), ProgramsBank::User);
        assert_eq!(parsed[0].id().nb(), programs[1].id().nb());
        assert_eq!(parsed[0].name(), "Factory Clean");
    }

    #[test]
    fn export_bank_none_when_selected_bank_has_no_programs() {
        let mut jstation = jstation();
        jstation
            .merge_programs(&[program(ProgramsBank::User, 1, "Clean", 1)])
            .expect("import succeeds");
        jstation.select_bank(ProgramsBank::Factory);

        assert!(jstation.export_bank().is_none());
    }

    #[test]
    fn next_missing_factory_program_skips_cached() {
        let mut jstation = jstation();
        assert_eq!(
            jstation.next_missing_factory_program(),
            Some(ProgramId::new_factory(ProgramNb::default()))
        );

        jstation
            .merge_programs(&[
                program(ProgramsBank::Factory, 0, "A", 1),
                program(ProgramsBank::Factory, 1, "B", 2),
            ])
            .expect("import succeeds");

        assert_eq!(
            jstation.next_missing_factory_program(),
            Some(ProgramId::new_factory(
                ProgramNb::try_from(2).expect("valid program number")
            ))
        );
    }

    #[test]
    fn factory_download_does_not_start_when_disconnected() {
        let mut jstation = jstation();
        jstation.select_bank(ProgramsBank::Factory);

        assert!(!jstation.factory_download_in_progress());
    }

    #[test]
    fn factory_download_response_is_cached_and_advances() {
        let mut jstation = jstation();
        let user_prog = program(ProgramsBank::User, 0, "User", 7);
        jstation
            .merge_programs(std::slice::from_ref(&user_prog))
            .expect("import succeeds");
        jstation.cur_prog_id = Some(user_prog.id());
        jstation.dsp.set_from(user_prog.data()).expect("valid data");
        jstation.select_bank(ProgramsBank::Factory);

        let prog = program(ProgramsBank::Factory, 0, "Factory", 1);
        let prog_id = prog.id();
        // Simulate the outstanding request of the download.
        jstation.pending_factory_request = Some(prog_id);

        let bytes = procedure::OneProgramResp::from(&prog).build_for(Channel::ALL);
        let (_, msg) = midi::sysex::parse(&bytes).expect("valid sysex");
        jstation
            .handle_device(Message::SysEx(Arc::new(msg)))
            .expect("device message handled");

        assert!(jstation.programs.contains_key(&prog_id));
        // The dsp still holds the user program, not the download response.
        assert!(!jstation.dsp.has_changed(user_prog.data()));
        // The next request fails (not connected), stopping the download.
        assert!(!jstation.factory_download_in_progress());
    }

    #[test]
    fn export_program_isolated() {
        let mut jstation = jstation();
        assert!(jstation.export_program().is_none());

        let id = ProgramId::new_user(ProgramNb::try_from(6).expect("valid number"));
        let prog = program(ProgramsBank::User, 6, "Solo", 5);
        jstation.programs.insert(id, prog);
        jstation.cur_prog_id = Some(id);

        let bytes = jstation.export_program().expect("current program");

        let Dump::Program(parsed) = Dump::parse(&bytes).expect("valid program payload") else {
            panic!("expected a program payload");
        };

        assert_eq!(parsed.id().nb(), ProgramNb::default());
        assert_eq!(parsed.id().bank(), ProgramsBank::User);
        assert_eq!(parsed.name(), "Solo");
    }

    #[test]
    fn export_program_factory_writes_user_bank_ids() {
        let mut jstation = jstation();
        let id = ProgramId::new_factory(ProgramNb::try_from(6).expect("valid number"));
        let prog = program(ProgramsBank::Factory, 6, "Solo", 5);
        jstation.programs.insert(id, prog);
        jstation.cur_prog_id = Some(id);

        let bytes = jstation.export_program().expect("current program");

        let Dump::Program(parsed) = Dump::parse(&bytes).expect("valid program payload") else {
            panic!("expected a program payload");
        };

        assert_eq!(parsed.id().nb(), ProgramNb::default());
        assert_eq!(parsed.id().bank(), ProgramsBank::User);
        assert_eq!(parsed.name(), "Solo");
    }
}
