//! Records of moves that never published, and of copies: discarded, or
//! finished where the publish had in fact landed.

use super::*;

#[test]
fn copying_recovery_discards_only_the_owned_transaction() {
    let temp = tempfile::tempdir().unwrap();
    let source_base = temp.path().join("source");
    let target_base = temp.path().join("target");
    fs::create_dir(&source_base).unwrap();
    fs::create_dir(&target_base).unwrap();
    let (source, manifest, transaction) = prepared_transaction(&source_base, &target_base);
    let operation = transaction.operation_dir.clone();
    let staging = fill_staging(&source, &manifest, &transaction);
    fs::write(target_base.join("real.tmp"), b"bystander").unwrap();

    let report = reconcile_unlocked(&move_config(&source_base, &target_base));
    assert_eq!(report.rolled_back, 1, "{report:?}");
    assert!(source.is_dir());
    assert!(!operation.exists());
    assert!(!staging.exists());
    assert_eq!(
        fs::read(target_base.join("real.tmp")).unwrap(),
        b"bystander"
    );
}

#[test]
fn ready_with_staging_rolls_back_and_ready_after_publication_finishes() {
    let temp = tempfile::tempdir().unwrap();
    let source_base = temp.path().join("source");
    let target_base = temp.path().join("target");
    fs::create_dir(&source_base).unwrap();
    fs::create_dir(&target_base).unwrap();
    let cfg = move_config(&source_base, &target_base);

    let (source, manifest, mut transaction) = prepared_transaction(&source_base, &target_base);
    fill_staging(&source, &manifest, &transaction);
    transaction.set_phase(MovePhase::ReadyToCommit).unwrap();
    let report = reconcile_unlocked(&cfg);
    assert_eq!(report.rolled_back, 1, "{report:?}");
    assert!(source.is_dir());
    assert!(!target_base.join("project").exists());

    let manifest = MoveManifest::scan(&source).unwrap();
    let mut transaction = as_staged_under_the_record(
        MoveTransaction::begin(
            &source_base,
            Path::new("project"),
            &target_base,
            Path::new("project"),
            "ID0001",
            Operation::Move,
        )
        .unwrap(),
    );
    transaction.write_manifest(&manifest).unwrap();
    let staging = fill_staging(&source, &manifest, &transaction);
    transaction.set_phase(MovePhase::ReadyToCommit).unwrap();
    fs::rename(&staging, target_base.join("project")).unwrap();

    let first = reconcile_unlocked(&cfg);
    let second = reconcile_unlocked(&cfg);
    assert_eq!(first.completed, 1, "{first:?}");
    assert!(second.is_empty(), "recovery must be idempotent: {second:?}");
    assert!(!source.exists());
    assert_eq!(
        fs::read(target_base.join("project/payload.part")).unwrap(),
        [0_u8, 1, 255]
    );
    assert_eq!(
        fs::read_dir(transactions::transaction_root(&target_base))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn malformed_v2_transaction_is_report_only() {
    let temp = tempfile::tempdir().unwrap();
    let source_base = temp.path().join("source");
    let target_base = temp.path().join("target");
    fs::create_dir(&source_base).unwrap();
    fs::create_dir(&target_base).unwrap();
    let sentinel = source_base.join("sentinel");
    fs::write(&sentinel, b"keep").unwrap();
    let root = transactions::ensure_transaction_root(&target_base).unwrap();
    let operation = root.join("bad-operation");
    fs::create_dir(&operation).unwrap();
    let journal = operation.join(transactions::JOURNAL_FILE);
    fs::write(
        &journal,
        format!(
            "{{\"version\":2,\"operation_id\":\"../escape\",\"project_id\":\"ID0001\",\"source_base\":\"{}\",\"source_folder\":\"../sentinel\",\"target_folder\":\"project\",\"phase\":\"CleanupPending\"}}",
            source_base.display()
        ),
    )
    .unwrap();
    let before = fs::read(&journal).unwrap();

    let report = reconcile_unlocked(&move_config(&source_base, &target_base));
    assert!(!report.unrecoverable.is_empty());
    assert_eq!(fs::read(&journal).unwrap(), before);
    assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
}

/// A record killed between making its folder and finishing its journal
/// holds nothing else — a move finishes its journal before it copies
/// anything — and is removed, not reported as invalid on every pass.
#[test]
fn a_record_killed_before_its_journal_was_written_is_removed() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let root = transactions::ensure_transaction_root(&target_base).unwrap();
    let torn = root.join("18d8e31be3d08289-eae64-7");
    fs::create_dir(&torn).unwrap();
    fs::write(
        torn.join(transactions::JOURNAL_FILE),
        b"{\"version\":3,\"operat",
    )
    .unwrap();
    let empty = root.join("18d8e31be3d08289-eae64-8");
    fs::create_dir(&empty).unwrap();
    let _ = source_base;

    let report = reconcile_unlocked(&cfg);
    assert_eq!(report.cleared, 2, "{report:?}");
    assert!(report.unrecoverable.is_empty(), "{report:?}");
    assert!(!torn.exists() && !empty.exists());
}

/// A copy's record never licenses removing its source, whatever phase a
/// damaged journal claims.
#[test]
fn a_copy_record_never_removes_the_original() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let (source, final_path, transaction) = published_awaiting_cleanup(&source_base, &target_base);
    let operation = transaction.operation_dir.clone();
    edit_journal(&operation, |journal| {
        journal.insert("operation".into(), serde_json::json!("Copy"));
    });

    reconcile_unlocked(&cfg);
    assert!(source.join("payload.part").is_file());
    assert!(final_path.join("payload.part").is_file());
    assert!(hidden_folders(&source_base).is_empty());
}

/// A move another machine began names a source path that means something
/// else here. Report it; touch nothing.
#[test]
fn a_move_begun_on_another_machine_is_only_reported() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let (source, _final, transaction) = published_awaiting_cleanup(&source_base, &target_base);
    let operation = transaction.operation_dir.clone();
    edit_journal(&operation, |journal| {
        journal.insert(
            "host".into(),
            serde_json::json!("another-machine-for-fastf-tests"),
        );
        journal.insert(
            "machine".into(),
            serde_json::json!("0000000000000000another0machine"),
        );
    });

    let report = reconcile_unlocked(&cfg);
    assert!(
        report
            .unrecoverable
            .join("\n")
            .contains("another-machine-for-fastf-tests"),
        "{report:?}"
    );
    assert!(source.join("payload.part").is_file());
    assert!(operation.is_dir());
}

/// A power loss can keep the retire — a rename on the source's
/// filesystem — and lose the phases written after the publish. A retired
/// original beside a `ReadyToCommit` record with its destination there is
/// that, and it is finished, not reported as something fastf never does.
#[test]
fn a_publish_whose_later_phases_a_power_loss_took_back_is_finished() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let (source, _final, mut transaction) = published_awaiting_cleanup(&source_base, &target_base);
    let retired = transaction.retired_path();
    fs::rename(&source, &retired).unwrap();
    transaction.set_phase(MovePhase::ReadyToCommit).unwrap();

    let report = reconcile_unlocked(&cfg);
    assert_eq!(report.completed, 1, "{report:?}");
    assert!(!retired.exists());
    assert!(hidden_folders(&source_base).is_empty());
}

/// A copy killed before it staged anything leaves only its record.
#[test]
fn a_copy_record_with_nothing_staged_is_cleared() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    write_project(&source_base, "project", "ID0001");
    let transaction = MoveTransaction::begin(
        &source_base,
        Path::new("project"),
        &target_base,
        Path::new("project"),
        "ID0001",
        Operation::Copy,
    )
    .unwrap();
    let operation = transaction.operation_dir.clone();

    let report = reconcile_unlocked(&cfg);
    assert!(report.unrecoverable.is_empty(), "{report:?}");
    assert!(!operation.exists());
    assert!(source_base.join("project/payload.part").is_file());
}

/// A copy made in its final place and killed before `PROJECT_INFO.md`
/// landed is fastf's own unfinished folder: not a project, and taken away
/// with the record. The original is untouched.
#[test]
fn an_in_place_copy_killed_before_its_publish_is_rolled_back() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let source = write_project(&source_base, "project", "ID0001");
    let transaction = MoveTransaction::begin(
        &source_base,
        Path::new("project"),
        &target_base,
        Path::new("project"),
        "ID0001",
        Operation::Move,
    )
    .unwrap();
    let manifest = MoveManifest::scan(&source).unwrap();
    transaction.write_manifest(&manifest).unwrap();
    let staging = transaction.claim_staging().unwrap();
    assert_eq!(
        staging,
        target_base.join("project"),
        "made in its final place"
    );
    transactions::copy_to_staging(
        &manifest.without_root_metadata(),
        &source,
        &staging,
        &Mutex::new(Progress::new(&[])),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert!(staging.join("payload.part").is_file());
    assert!(
        !staging.join("PROJECT_INFO.md").exists(),
        "not a project yet"
    );

    let report = reconcile_unlocked(&cfg);
    assert_eq!(report.rolled_back, 1, "{report:?}");
    assert!(!staging.exists(), "the unfinished copy is gone");
    assert!(
        source.join("payload.part").is_file(),
        "the original is whole"
    );
    assert_eq!(
        fs::read_dir(transactions::transaction_root(&target_base))
            .unwrap()
            .count(),
        0
    );
}

/// Killed the instant after `PROJECT_INFO.md` landed, before the record
/// could say so: the copy is a project, so the move is finished from
/// there.
#[test]
fn an_in_place_copy_published_before_its_record_said_so_is_finished() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let source = write_project(&source_base, "project", "ID0001");
    let transaction = MoveTransaction::begin(
        &source_base,
        Path::new("project"),
        &target_base,
        Path::new("project"),
        "ID0001",
        Operation::Move,
    )
    .unwrap();
    let manifest = MoveManifest::scan(&source).unwrap();
    transaction.write_manifest(&manifest).unwrap();
    let staging = transaction.claim_staging().unwrap();
    transactions::copy_to_staging(
        &manifest,
        &source,
        &staging,
        &Mutex::new(Progress::new(&[])),
        &AtomicBool::new(false),
    )
    .unwrap();

    let report = reconcile_unlocked(&cfg);
    assert_eq!(report.completed, 1, "{report:?}");
    assert!(!source.exists(), "the original left");
    assert!(staging.join("PROJECT_INFO.md").is_file());
    assert!(hidden_folders(&source_base).is_empty());
}

/// A record written by 3.12.0 on a cloud mount can say `Copying` about a
/// move that published and retired long ago: each later phase was a
/// rename the mount misplaced. A destination that holds the project's
/// `PROJECT_INFO.md` is published, whatever the record says, and with the
/// original gone the move is finished from there.
#[test]
fn a_stale_copying_record_of_a_published_move_is_finished() {
    let temp = tempfile::tempdir().unwrap();
    let (source_base, target_base, cfg) = bases(temp.path());
    let (source, final_path, transaction) = published_awaiting_cleanup(&source_base, &target_base);
    let operation = transaction.operation_dir.clone();
    fs::remove_dir_all(&source).unwrap();
    // The record as the mount kept it: the first write, and nothing after.
    edit_journal(&operation, |journal| {
        journal.insert("phase".into(), serde_json::json!("Copying"));
    });
    for entry in fs::read_dir(&operation).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with("phase.") {
            fs::remove_file(entry.path()).unwrap();
        }
    }

    let report = reconcile_unlocked(&cfg);
    assert_eq!(report.completed, 1, "{report:?}");
    assert!(final_path.join("PROJECT_INFO.md").is_file());
    assert!(!operation.exists());
}

/// A record as a fastf on Windows writes it: its source base is the
/// canonical, verbatim path of a drive.
const RECORD_FROM_WINDOWS: &str = r#"{"version":3,"operation_id":"18d8f68b4e22da23-1a2b-0","project_id":"ID0042","source_base":"\\\\?\\D:\\projects","source_folder":"2026-01-01_Shoot_ID0042","target_folder":"2026-01-01_Shoot_ID0042","phase":"CleanupPending","operation":"Move","host":"WORKSTATION","machine":"6f1c2a9e-0d4b-4c8e-9b7a-2f5e8d3c1a00"}"#;

/// The same move as a fastf on Linux writes it.
const RECORD_FROM_LINUX: &str = r#"{"version":3,"operation_id":"18d8f68b4e22da23-1a2b-1","project_id":"ID0043","source_base":"/mnt/projects","source_folder":"2026-01-01_Shoot_ID0043","target_folder":"2026-01-01_Shoot_ID0043","phase":"CleanupPending","operation":"Move","host":"workstation","machine":"4c8e9b7a2f5e8d3c1a006f1c2a9e0d4b"}"#;

/// Plant `record` in `target_base`'s transactions, edited by `edit`; the
/// record's folder.
fn plant_record(
    target_base: &Path,
    record: &str,
    edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) -> PathBuf {
    let mut journal: serde_json::Value = serde_json::from_str(record).unwrap();
    edit(journal.as_object_mut().unwrap());
    let operation = journal["operation_id"].as_str().unwrap().to_string();
    let folder = transactions::transaction_root(target_base).join(operation);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(transactions::JOURNAL_FILE),
        serde_json::to_vec(&journal).unwrap(),
    )
    .unwrap();
    folder
}

/// A base both systems mount holds the records of both. Whichever system
/// reads them, the other machine's record is another machine's — whatever
/// form its source base has — and never a record fastf cannot read.
#[test]
fn a_record_another_system_wrote_reads_as_another_machines() {
    let temp = tempfile::tempdir().unwrap();
    let target_base = temp.path().join("target");
    fs::create_dir(&target_base).unwrap();
    for record in [RECORD_FROM_WINDOWS, RECORD_FROM_LINUX] {
        let folder = plant_record(&target_base, record, |_| {});
        let journal = transactions::read_journal(&folder)
            .unwrap_or_else(|error| panic!("{record}: {error:#}"));
        assert!(!journal.is_from_this_host(), "{record}");
    }
}

/// A record that names no machine — or only a host name, which a machine
/// booting both systems may well give both — is the other system's when its
/// source base is in the other system's form: a drive or a share read on
/// unix, a `/…` path read on Windows.
#[test]
fn a_source_base_in_the_other_systems_form_is_the_sign_of_another_machine() {
    let temp = tempfile::tempdir().unwrap();
    let target_base = temp.path().join("target");
    fs::create_dir(&target_base).unwrap();
    let (other, own) = if cfg!(windows) {
        (RECORD_FROM_LINUX, RECORD_FROM_WINDOWS)
    } else {
        (RECORD_FROM_WINDOWS, RECORD_FROM_LINUX)
    };
    let as_this_hosts_name = |journal: &mut serde_json::Map<String, serde_json::Value>| {
        journal.remove("machine");
        match transactions::this_host() {
            Some(host) => journal.insert("host".into(), serde_json::json!(host)),
            None => journal.remove("host"),
        };
    };
    let folder = plant_record(&target_base, other, as_this_hosts_name);
    assert!(
        !transactions::read_journal(&folder)
            .unwrap()
            .is_from_this_host()
    );
    let folder = plant_record(&target_base, own, as_this_hosts_name);
    assert!(
        transactions::read_journal(&folder)
            .unwrap()
            .is_from_this_host(),
        "a source base in this system's form, under this machine's name"
    );
}

/// This machine's own record still has to name its source base whole.
#[test]
fn this_machines_record_with_a_relative_source_base_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let target_base = temp.path().join("target");
    fs::create_dir(&target_base).unwrap();
    let folder = plant_record(&target_base, RECORD_FROM_LINUX, |journal| {
        journal.insert("source_base".into(), serde_json::json!("projects"));
        match transactions::this_host() {
            Some(host) => journal.insert("host".into(), serde_json::json!(host)),
            None => journal.remove("host"),
        };
        match crate::util::machine::id() {
            Some(id) => journal.insert("machine".into(), serde_json::json!(id)),
            None => journal.remove("machine"),
        };
    });
    let error = format!("{:#}", transactions::read_journal(&folder).unwrap_err());
    assert!(error.contains("not absolute"), "{error}");
}

/// The other system's record on a base this one mounts: the attention list
/// says where the move began and that it is finished there, never that the
/// record cannot be read; a reconcile says the same and changes nothing.
#[test]
fn the_other_systems_record_is_listed_as_another_machines_and_left_alone() {
    use crate::core::attention::{State, attention};
    let (_env, _sandbox) = crate::util::test_env::EnvGuard::sandbox();
    let temp = tempfile::tempdir().unwrap();
    let (_source_base, target_base, cfg) = bases(temp.path());
    let record = if cfg!(windows) {
        RECORD_FROM_LINUX
    } else {
        RECORD_FROM_WINDOWS
    };
    let folder = plant_record(&target_base, record, |_| {});
    let folder = crate::util::paths::canonical(&folder).unwrap();

    let now = attention(&cfg);
    let item = now
        .items
        .iter()
        .find(|item| item.path == folder)
        .unwrap_or_else(|| panic!("{now:?}"));
    assert_eq!(item.state, State::NeedsYou);
    assert_eq!(item.what, "a move", "{item:?}");
    assert!(
        item.reason
            .to_lowercase()
            .contains("this move began on 'workstation'"),
        "{}",
        item.reason
    );

    let report = reconcile_unlocked(&cfg);
    let said = report.unrecoverable.join("\n");
    assert!(said.contains("was started on"), "{report:?}");
    assert!(!said.contains("malformed"), "{report:?}");
    assert!(folder.join(transactions::JOURNAL_FILE).is_file());
}
