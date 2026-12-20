use super::*;
use crate::jstation::dump::tests::program;

fn temp_dump_file(test: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "jstation-controller-{}-{test}.syx",
        std::process::id()
    ));
    std::fs::write(&path, bytes).expect("write temp dump file");

    path
}

#[test]
fn read_pending_bank_import() {
    let programs = vec![
        program(ProgramsBank::User, 0, "Clean", 1),
        program(ProgramsBank::User, 1, "Crunch", 2),
    ];
    let path = temp_dump_file("bank", &Dump::build_from_bank(&programs));

    let result = PendingImport::read(DumpKind::Bank, &path);
    std::fs::remove_file(&path).expect("remove temp dump file");

    let PendingImport::Bank {
        path: import_path,
        programs: imported,
    } = result.expect("read bank dump file")
    else {
        panic!("expected a bank dump file");
    };
    assert_eq!(import_path, path);
    assert_eq!(imported.len(), 2);
    assert_eq!(imported[0].name(), "Clean");
    assert_eq!(imported[1].name(), "Crunch");
}

#[test]
fn read_pending_program_import() {
    let prog = program(ProgramsBank::User, 0, "Bluesy Delay", 3);
    let path = temp_dump_file("program", &Dump::build_from_program(&prog));

    let result = PendingImport::read(DumpKind::Program, &path);
    std::fs::remove_file(&path).expect("remove temp dump file");

    let PendingImport::Program {
        program: imported, ..
    } = result.expect("read program dump file")
    else {
        panic!("expected a single program dump file");
    };
    assert_eq!(imported.name(), "Bluesy Delay");
}

#[test]
fn read_pending_program_import_rejects_bank_file() {
    let programs = vec![program(ProgramsBank::User, 0, "Clean", 1)];
    let path = temp_dump_file("bank-as-program", &Dump::build_from_bank(&programs));

    let result = PendingImport::read(DumpKind::Program, &path);
    std::fs::remove_file(&path).expect("remove temp dump file");

    assert!(matches!(result, Err(Error::NotProgramDumpFile { .. })));
}

#[test]
fn read_pending_bank_import_rejects_program_file() {
    let prog = program(ProgramsBank::User, 0, "Bluesy Delay", 3);
    let path = temp_dump_file("program-as-bank", &Dump::build_from_program(&prog));

    let result = PendingImport::read(DumpKind::Bank, &path);
    std::fs::remove_file(&path).expect("remove temp dump file");

    assert!(matches!(result, Err(Error::NotBankDumpFile { .. })));
}

#[test]
fn read_pending_import_rejects_invalid_file() {
    let path = temp_dump_file("invalid", b"not a dump file");

    let result = PendingImport::read(DumpKind::Bank, &path);
    std::fs::remove_file(&path).expect("remove temp dump file");

    assert!(matches!(result, Err(Error::ParseDumpFile { .. })));
}

#[test]
fn read_pending_import_rejects_missing_file() {
    let path = std::env::temp_dir().join(format!(
        "jstation-controller-{}-missing.syx",
        std::process::id()
    ));

    assert!(matches!(
        PendingImport::read(DumpKind::Bank, &path),
        Err(Error::ReadDumpFile { .. })
    ));
}
