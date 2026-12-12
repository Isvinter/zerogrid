//! One round of synchronisation (rules 4 to 7 of the spec): fetch what the
//! server has, send this device's changes, upload files, fetch files. The
//! store is touched only through the short calls of `Store`, never across a
//! request to the server.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

use thiserror::Error;
use uuid::Uuid;

use crate::error::SyncError;
use crate::items::{Item, PushOutcome, ServerItem, reason};
use crate::store::{FileJob, LocalItem, LocalState, MAX_FILE_BYTES, Store, StoreError, Took};
use crate::sync_client::SyncClient;
use crate::wire::API;

/// Entries per `push` at most.
const PUSH_BATCH: usize = 100;
/// The body of one `push` stays below the server's 8 MiB, with room for the envelope.
const PUSH_BYTES: usize = (8 << 20) - 1024;
/// How often an entry is read and taken again when it changes meanwhile.
const TAKE_TRIES: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// Photos and voice notes may go now (Wi-Fi, or the switch for mobile data is on).
    pub large_files: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub taken: u32,
    pub kept: u32,
    pub pushed: u32,
    pub stale: u32,
    pub rejected_clock: u32,
    pub uploaded: u32,
    pub downloaded: u32,
    pub held_back: u32,
    pub failed_files: u32,
    /// The files were not all looked at, as another round was wanted at once
    /// (`Store::round_wanted`): `held_back` is not all there is.
    pub cut_short: bool,
    /// Kinds and ids of entries the round took or revived.
    pub touched: Vec<(String, Uuid)>,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RoundError {
    #[error(transparent)]
    Sync(#[from] SyncError),
    #[error(transparent)]
    Store(#[from] StoreError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Pulling,
    Pushing,
    /// Bytes of the files of this step so far.
    Uploading {
        done: u64,
        total: u64,
    },
    Downloading {
        done: u64,
        total: u64,
    },
}

/// Rule 4: whether the server's state replaces the local one.
pub fn server_wins(local: Option<&LocalState>, remote: &Item) -> bool {
    match local {
        None => true,
        Some(local) => !local.changed || remote.updated_at_ms > local.updated_at_ms,
    }
}

/// One round. Stops with `SyncError::Cancelled` at the next step once `cancel` is set.
pub fn run_round(
    client: &SyncClient,
    store: &mut dyn Store,
    policy: Policy,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Result<Report, RoundError> {
    let mut report = Report::default();
    check(cancel)?;
    // Before any sync route: an older server answers those with `401`.
    let status = client.status()?;
    if !status.accounts {
        return Err(SyncError::AccountsOff.into());
    }
    if !status.sync {
        return Err(SyncError::NoSync.into());
    }
    if status.api != API {
        return Err(SyncError::Unsupported.into());
    }

    check(cancel)?;
    progress(Progress::Pulling);
    let since = store.cursor()?;
    if pull(client, store, since, cancel, &mut report)? {
        pull_all_again(client, store, cancel, &mut report)?;
    }
    store.pulled()?;

    check(cancel)?;
    progress(Progress::Pushing);
    if push(client, store, cancel, &mut report)? {
        progress(Progress::Pulling);
        pull_all_again(client, store, cancel, &mut report)?;
    }

    check(cancel)?;
    store.entries_done();
    upload_files(client, store, policy, cancel, progress, &mut report)?;
    check(cancel)?;
    if !report.cut_short {
        download_files(client, store, policy, cancel, progress, &mut report)?;
    }

    report.touched.sort_unstable();
    report.touched.dedup();
    Ok(report)
}

fn check(cancel: &AtomicBool) -> Result<(), RoundError> {
    if cancel.load(Ordering::Relaxed) {
        Err(SyncError::Cancelled.into())
    } else {
        Ok(())
    }
}

/// A revived entry needs what hangs on it, which may lie before the cursor:
/// everything is fetched once more. The cursor goes to 0 first, so that a
/// round that ends early fetches it all the next time.
fn pull_all_again(
    client: &SyncClient,
    store: &mut dyn Store,
    cancel: &AtomicBool,
    report: &mut Report,
) -> Result<(), RoundError> {
    store.set_cursor(0)?;
    // Everything is fetched: a revival seen now needs no further pass.
    pull(client, store, 0, cancel, report)?;
    Ok(())
}

/// Reads all pages after `since`, takes them parents first, then moves the
/// cursor. Returns whether an entry was revived.
fn pull(
    client: &SyncClient,
    store: &mut dyn Store,
    since: i64,
    cancel: &AtomicBool,
    report: &mut Report,
) -> Result<bool, RoundError> {
    let mut items = Vec::new();
    let mut next = since;
    loop {
        check(cancel)?;
        let page = client.changes(next)?;
        // Each page must move on, or this loop would not end.
        if page.more && page.next <= next {
            return Err(SyncError::NotAServer.into());
        }
        items.extend(page.items);
        next = page.next.max(next);
        if !page.more {
            break;
        }
    }
    check(cancel)?;
    // A renamed tour has a higher number than its photos: parents first.
    items.sort_by_key(|item| (item.item.parent.is_some(), item.seq));
    let mut revived = false;
    for item in &items {
        revived |= take_one(store, item, report)? == Some(Took::Revived);
    }
    if next != since {
        store.set_cursor(next)?;
    }
    Ok(revived)
}

/// Rule 4 for one entry. `None`: the local state stays.
fn take_one(
    store: &mut dyn Store,
    item: &ServerItem,
    report: &mut Report,
) -> Result<Option<Took>, RoundError> {
    for _ in 0..TAKE_TRIES {
        let local = store.state(&item.item.kind, item.item.id)?;
        if !server_wins(local.as_ref(), &item.item) {
            break;
        }
        match store.take(item, local.map(|l| l.rev))? {
            Took::Changed => {}
            took => {
                count_taken(report, &item.item, took);
                return Ok(Some(took));
            }
        }
    }
    // Still changing under our hands: the local change goes up and the
    // server decides.
    report.kept += 1;
    Ok(None)
}

fn count_taken(report: &mut Report, item: &Item, took: Took) {
    if matches!(took, Took::Done | Took::Revived) {
        report.taken += 1;
        report.touched.push((item.kind.clone(), item.id));
    }
}

/// Sends the local changes in batches. Returns whether an entry was revived
/// by the server's answer.
fn push(
    client: &SyncClient,
    store: &mut dyn Store,
    cancel: &AtomicBool,
    report: &mut Report,
) -> Result<bool, RoundError> {
    let mut skip = HashSet::new();
    let mut revived = false;
    loop {
        check(cancel)?;
        // Ends: every pass adds at least one new id to `skip`, or stops.
        // At most `PUSH_BATCH`, whatever the store returns; lazily, so that
        // ids not sent stay out of `skip`.
        let batch: Vec<LocalItem> = store
            .changed(PUSH_BATCH, &skip)?
            .into_iter()
            .filter(|local| skip.insert(local.item.id))
            .take(PUSH_BATCH)
            .collect();
        if batch.is_empty() {
            return Ok(revived);
        }
        for part in by_size(&batch) {
            check(cancel)?;
            let mut sent = Vec::with_capacity(part.len());
            for local in part {
                if store.offer(&local.item)? {
                    sent.push(local);
                }
            }
            if sent.is_empty() {
                continue;
            }
            let items: Vec<Item> = sent.iter().map(|local| local.item.clone()).collect();
            let outcomes = client.push(&items)?;
            for (local, outcome) in sent.into_iter().zip(outcomes) {
                revived |= settle(store, local, outcome, report)? == Some(Took::Revived);
            }
        }
    }
}

/// The server's answer to one sent entry.
fn settle(
    store: &mut dyn Store,
    local: &LocalItem,
    outcome: PushOutcome,
    report: &mut Report,
) -> Result<Option<Took>, RoundError> {
    let item = &local.item;
    match outcome {
        PushOutcome::Accepted { seq: _, files } => {
            store.accepted(&item.kind, item.id, local.rev, &files)?;
            report.pushed += 1;
            Ok(None)
        }
        PushOutcome::Stale { current } => {
            // The server's answer holds, also at the same time with other
            // content. `Changed`: the user changed it again meanwhile; it
            // goes up in the next round.
            report.stale += 1;
            let took = store.take(&current, Some(local.rev))?;
            count_taken(report, &current.item, took);
            Ok(Some(took))
        }
        PushOutcome::Rejected { reason } => {
            store.rejected(&item.kind, item.id, local.rev, &reason)?;
            if reason == reason::CLOCK_AHEAD {
                report.rejected_clock += 1;
            }
            Ok(None)
        }
    }
}

/// Splits `batch` in order into parts whose body stays below `PUSH_BYTES`.
fn by_size(batch: &[LocalItem]) -> Vec<&[LocalItem]> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut bytes = 0;
    for (i, local) in batch.iter().enumerate() {
        let len = serde_json::to_vec(&local.item).map_or(0, |body| body.len()) + 1;
        if i > start && bytes + len > PUSH_BYTES {
            parts.push(&batch[start..i]);
            start = i;
            bytes = 0;
        }
        bytes += len;
    }
    if start < batch.len() {
        parts.push(&batch[start..]);
    }
    parts
}

fn may_move(job: &FileJob, policy: Policy) -> bool {
    !job.large || policy.large_files || job.force
}

/// The jobs not yet seen in this round; each SHA goes into `skip`.
fn fresh(jobs: Vec<FileJob>, skip: &mut HashSet<[u8; 32]>) -> Vec<FileJob> {
    jobs.into_iter()
        .filter(|job| skip.insert(job.sha256))
        .collect()
}

fn total_of(jobs: &[FileJob], policy: Policy) -> u64 {
    jobs.iter()
        .filter(|job| may_move(job, policy))
        .map(|job| job.size)
        .sum()
}

/// Ends early, with `Report::cut_short`, if another round is wanted at once:
/// only after a file went up, so that each round moves one. What failed does
/// not count, as it may be offered first again in the next round.
fn upload_files(
    client: &SyncClient,
    store: &mut dyn Store,
    policy: Policy,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
    report: &mut Report,
) -> Result<(), RoundError> {
    let mut skip = HashSet::new();
    loop {
        check(cancel)?;
        // Ends: every pass adds at least one new SHA to `skip`, or stops.
        let jobs = fresh(store.uploads(&skip)?, &mut skip);
        if jobs.is_empty() {
            return Ok(());
        }
        let total = total_of(&jobs, policy);
        let mut before = 0;
        for job in jobs {
            if !may_move(&job, policy) {
                report.held_back += 1;
                continue;
            }
            if job.size > MAX_FILE_BYTES {
                // The server would refuse it: no request at all. A store
                // should not offer it; it is in `skip` for this round.
                report.failed_files += 1;
                continue;
            }
            check(cancel)?;
            let Ok(mut source) = store.open_file(&job.sha256) else {
                store.upload_failed(&job.sha256)?;
                report.failed_files += 1;
                continue;
            };
            let result = client.upload(
                &job.sha256,
                job.size,
                &mut source,
                cancel,
                &mut |done, _| {
                    progress(Progress::Uploading {
                        done: before + done,
                        total,
                    })
                },
            );
            drop(source);
            match result {
                Ok(()) => {
                    store.uploaded(&job.sha256)?;
                    report.uploaded += 1;
                    if store.round_wanted() {
                        report.cut_short = true;
                        return Ok(());
                    }
                }
                // The local bytes are not what was hashed: the store looks
                // again; the rest of the round goes on.
                Err(SyncError::ChecksumMismatch | SyncError::LocalFile) => {
                    store.upload_failed(&job.sha256)?;
                    report.failed_files += 1;
                }
                // A server with a lower limit: another try would not help.
                Err(SyncError::TooLarge) => report.failed_files += 1,
                Err(e) => return Err(e.into()),
            }
            before += job.size;
        }
    }
}

/// Ends early as `upload_files` does; here a file that failed counts too, as
/// the store does not offer it again.
fn download_files(
    client: &SyncClient,
    store: &mut dyn Store,
    policy: Policy,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
    report: &mut Report,
) -> Result<(), RoundError> {
    let mut skip = HashSet::new();
    loop {
        check(cancel)?;
        // Ends: every pass adds at least one new SHA to `skip`, or stops.
        let jobs = fresh(store.downloads(&skip)?, &mut skip);
        if jobs.is_empty() {
            return Ok(());
        }
        let total = total_of(&jobs, policy);
        let mut before = 0;
        for job in jobs {
            if !may_move(&job, policy) {
                report.held_back += 1;
                continue;
            }
            check(cancel)?;
            let part = store.part_path(&job.sha256)?;
            // A failed check drops the part: one more try from the start.
            let mut result = Err(SyncError::ChecksumMismatch);
            for _ in 0..2 {
                result = client.download(&job.sha256, job.size, &part, cancel, &mut |done, _| {
                    progress(Progress::Downloading {
                        done: before + done,
                        total,
                    })
                });
                if result != Err(SyncError::ChecksumMismatch) {
                    break;
                }
            }
            match result {
                Ok(()) => {
                    store.downloaded(&job.sha256)?;
                    report.downloaded += 1;
                }
                Err(SyncError::ChecksumMismatch | SyncError::NotFound | SyncError::LocalFile) => {
                    store.download_failed(&job.sha256)?;
                    report.failed_files += 1;
                }
                Err(e) => return Err(e.into()),
            }
            before += job.size;
            if store.round_wanted() {
                report.cut_short = true;
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::KIND_TRACK;

    fn remote(updated_at_ms: i64) -> Item {
        Item {
            kind: KIND_TRACK.into(),
            id: Uuid::from_u128(1),
            parent: None,
            updated_at_ms,
            deleted: false,
            format: 1,
            data: serde_json::Value::Null,
            files: vec![],
        }
    }

    fn local(changed: bool, updated_at_ms: i64) -> LocalState {
        LocalState {
            rev: 3,
            changed,
            updated_at_ms,
        }
    }

    #[test]
    fn server_wins_by_rule_four() {
        let table = [
            // (local, remote time, server wins)
            (None, 100, true),
            (Some(local(false, 200)), 100, true),
            (Some(local(false, 100)), 200, true),
            (Some(local(true, 100)), 200, true),
            (Some(local(true, 200)), 100, false),
            (Some(local(true, 100)), 100, false),
        ];
        for (local, at, wins) in table {
            assert_eq!(
                server_wins(local.as_ref(), &remote(at)),
                wins,
                "{local:?} {at}"
            );
        }
    }

    fn local_item(n: u128, data_len: usize) -> LocalItem {
        let mut item = remote(1);
        item.id = Uuid::from_u128(n);
        item.data = serde_json::Value::String("x".repeat(data_len));
        LocalItem { item, rev: 1 }
    }

    #[test]
    fn batches_stay_below_the_body_limit() {
        let batch: Vec<LocalItem> = (0..100).map(|n| local_item(n, 250 << 10)).collect();
        let parts = by_size(&batch);
        assert!(parts.len() > 1);
        assert_eq!(parts.iter().map(|p| p.len()).sum::<usize>(), 100);
        for part in &parts {
            let body = serde_json::to_vec(&crate::items::PushItems {
                items: part.iter().map(|l| l.item.clone()).collect(),
            })
            .unwrap();
            assert!(body.len() < 8 << 20);
        }
        let ids: Vec<Uuid> = parts
            .iter()
            .flat_map(|p| p.iter().map(|l| l.item.id))
            .collect();
        assert_eq!(ids, batch.iter().map(|l| l.item.id).collect::<Vec<_>>());

        let small: Vec<LocalItem> = (0..3).map(|n| local_item(n, 10)).collect();
        assert_eq!(by_size(&small).len(), 1);
        assert!(by_size(&[]).is_empty());
    }
}
