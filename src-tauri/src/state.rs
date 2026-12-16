use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use tokio::sync::Notify;

use crate::detect::FfmpegStatus;
use crate::jobs::JobKind;
use crate::jobs::JobStatus;
use crate::jobs::Preset;
use crate::settings::Settings;

/// Upper bound for parallel encodes, shared by the UI (1..=8 slider) and the
/// backend clamp so both sides always agree.
pub const MAX_CONCURRENT_SLOTS: u32 = 8;

/// Immutable description of a piece of work, kept for retries.
#[derive(Debug, Clone)]
pub struct JobSpec {
    pub id: String,
    pub input_path: String,
    pub file_name: String,
    pub kind: JobKind,
    pub preset: Preset,
    pub input_size: u64,
}

/// Mutable per-job control data (lifecycle status, cancellation, kill switch).
pub struct JobControl {
    pub spec: JobSpec,
    /// Latest lifecycle status reported by the runner. Source of truth for
    /// which jobs may be retried or removed from the registry.
    pub status: JobStatus,
    /// Set when the user cancels. Never reset by the worker itself — only
    /// `retry_job` clears it, and only once the previous attempt stopped.
    pub cancel: Arc<AtomicBool>,
    /// Kill switch of the running encode, registered by the runner while its
    /// ffmpeg child is alive. `cancel_job` signals it and the waiter task —
    /// which exclusively owns the child process — stops it immediately.
    /// (Waiting on a shared `Mutex<Child>` made `cancel_job` block until the
    /// encode finished, so ffmpeg was never actually stopped early.)
    pub kill: Option<Arc<Notify>>,
    /// Bumped on every retry. Workers capture their generation at spawn time
    /// and exit if it changed, so a stale worker (e.g. one that was still
    /// waiting for a slot when the job was canceled and retried) can never
    /// run the same job alongside its replacement.
    pub generation: u64,
}

impl JobControl {
    pub fn new(spec: JobSpec) -> Self {
        Self {
            spec,
            status: JobStatus::Queued,
            cancel: Arc::new(AtomicBool::new(false)),
            kill: None,
            generation: 0,
        }
    }

    /// Terminal states: the worker has (or will immediately) exit; the job may
    /// be removed from the registry.
    pub fn is_finished(&self) -> bool {
        self.status.is_terminal()
    }

    /// Active states: a worker task exists and may still touch disk or emit
    /// events, so the job must stay in the registry.
    pub fn is_active(&self) -> bool {
        !self.is_finished()
    }
}

pub struct SlotState {
    pub running: u32,
    pub max: u32,
    /// FIFO queue of waiters; the front entry has been waiting the longest.
    /// One `Notify` per waiter avoids lost wakeups and thundering herds.
    waiters: VecDeque<Arc<Notify>>,
}

impl SlotState {
    fn new(max: u32) -> Self {
        Self {
            running: 0,
            max,
            waiters: VecDeque::new(),
        }
    }

    /// Wake up to `count` queued waiters. Woken waiters re-check the state
    /// under the lock, so extra wakes (e.g. after a max decrease) are harmless.
    fn wake(&mut self, mut count: usize) {
        while count > 0 {
            match self.waiters.pop_front() {
                Some(waiter) => waiter.notify_one(),
                None => break,
            }
            count -= 1;
        }
    }
}

/// Global application state managed by Tauri. All mutable fields use interior
/// mutability; std mutex guards must never be held across `.await` points.
pub struct AppState {
    pub ffmpeg: RwLock<Option<FfmpegStatus>>,
    pub settings: Mutex<Settings>,
    pub slot: Mutex<SlotState>,
    pub jobs: Mutex<HashMap<String, JobControl>>,
    pub settings_path: Option<PathBuf>,
    /// Files received from the OS before the frontend drained them.
    pub pending_open: Mutex<Vec<String>>,
}

impl AppState {
    pub fn new(settings: Settings) -> Self {
        let max = settings.max_concurrent;
        Self {
            ffmpeg: RwLock::new(None),
            settings: Mutex::new(settings),
            slot: Mutex::new(SlotState::new(max)),
            jobs: Mutex::new(HashMap::new()),
            settings_path: None,
            pending_open: Mutex::new(Vec::new()),
        }
    }

    /// Await a free encoding slot. Waiters are served FIFO, and the `max`
    /// limit can change live via settings.
    pub async fn acquire_slot(&self) {
        let notify = Arc::new(Notify::new());
        // A waiter that has been woken once keeps its turn: it takes a free
        // slot even when other jobs are queued behind it. Fresh arrivals may
        // only jump in when nobody is waiting, which keeps FIFO order.
        let mut woken = false;
        loop {
            {
                let mut slot = self.slot.lock().unwrap();
                if slot.running < slot.max && (woken || slot.waiters.is_empty()) {
                    slot.running += 1;
                    return;
                }
                slot.waiters.push_back(notify.clone());
            }
            // Note: `notify_one` leaves a permit on the Notify instance when
            // nobody has awaited yet, so a wake that races with this `.await`
            // is never lost.
            notify.notified().await;
            woken = true;
        }
    }

    pub fn release_slot(&self) {
        let mut slot = self.slot.lock().unwrap();
        slot.running = slot.running.saturating_sub(1);
        // Exactly one slot became free → wake exactly one waiter.
        slot.wake(1);
    }

    /// Called after the max limit changed in settings: wake as many waiters
    /// as there is free capacity, so a raised limit is used immediately
    /// (`notify_one` would only ever wake a single waiter).
    pub fn slots_capacity_changed(&self) {
        let mut slot = self.slot.lock().unwrap();
        let free = slot.max.saturating_sub(slot.running) as usize;
        slot.wake(free);
    }

    // --- Job registry --------------------------------------------------------

    /// True when the registry still holds this id. Only used by the test suite
    /// to assert registry contents.
    #[cfg(test)]
    pub fn job_exists(&self, id: &str) -> bool {
        self.jobs.lock().unwrap().contains_key(id)
    }

    pub fn job_generation(&self, id: &str) -> Option<u64> {
        self.jobs.lock().unwrap().get(id).map(|c| c.generation)
    }

    /// True while `generation` is still the job's current one and the job
    /// still exists (was not removed). Stale workers use this to exit.
    pub fn is_current_generation(&self, id: &str, generation: u64) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|c| c.generation == generation)
    }

    /// Update the lifecycle status. Non-terminal updates never overwrite a
    /// terminal one, so late events (progress ticks arriving after a cancel)
    /// cannot resurrect a finished job.
    pub fn set_job_status(&self, id: &str, status: JobStatus) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            if control.is_finished() && !status.is_terminal() {
                return;
            }
            control.status = status;
        }
    }

    /// Remove a finished job, returning its spec. Refuses active jobs so no
    /// worker task or child process is left unmanaged. Unknown ids resolve to
    /// `Ok(None)` (already removed) to keep the operation idempotent.
    pub fn remove_finished_job(&self, id: &str) -> Result<Option<JobSpec>, ()> {
        let mut jobs = self.jobs.lock().unwrap();
        let Some(control) = jobs.get(id) else {
            return Ok(None);
        };
        if control.is_active() {
            return Err(());
        }
        let control = jobs.remove(id).expect("job checked above");
        Ok(Some(control.spec))
    }

    /// Remove every finished (done/error/canceled) job. Returns the number of
    /// removed jobs. Active jobs are never touched.
    pub fn clear_finished_jobs(&self) -> usize {
        let mut jobs = self.jobs.lock().unwrap();
        let finished: Vec<String> = jobs
            .iter()
            .filter(|(_, control)| control.is_finished())
            .map(|(id, _)| id.clone())
            .collect();
        for id in &finished {
            jobs.remove(id);
        }
        finished.len()
    }
}

/// Releases the encoding slot on drop, so every early-return stays correct.
pub struct SlotGuard<'a>(pub &'a AppState);

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        self.0.release_slot();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use crate::jobs::JobStatus;

    fn spec(id: &str) -> JobSpec {
        JobSpec {
            id: id.to_string(),
            input_path: format!("/tmp/{id}.mp4"),
            file_name: format!("{id}.mp4"),
            kind: JobKind::Video,
            preset: Preset::Telegram,
            input_size: 100,
        }
    }

    fn register(state: &AppState, id: &str) {
        state
            .jobs
            .lock()
            .unwrap()
            .insert(id.to_string(), JobControl::new(spec(id)));
    }

    fn state_with_max(max: u32) -> Arc<AppState> {
        let settings = Settings {
            max_concurrent: max,
            ..Default::default()
        };
        Arc::new(AppState::new(settings))
    }

    #[tokio::test(start_paused = true)]
    async fn acquire_respects_capacity() {
        let state = state_with_max(2);
        state.acquire_slot().await;
        state.acquire_slot().await;
        assert_eq!(state.slot.lock().unwrap().running, 2);

        let (tx, mut rx) = tokio::sync::oneshot::channel();
        let handle = tokio::spawn({
            let state = Arc::clone(&state);
            async move {
                state.acquire_slot().await;
                let _ = tx.send(());
            }
        });
        tokio::time::advance(Duration::from_millis(100)).await;
        assert!(
            rx.try_recv().is_err(),
            "third job must wait while both slots are busy"
        );

        state.release_slot();
        tokio::time::advance(Duration::from_millis(100)).await;
        tokio::time::timeout(Duration::from_secs(1), handle)
            .await
            .expect("waiter must acquire the released slot")
            .expect("task must not panic");
    }

    #[tokio::test(start_paused = true)]
    async fn capacity_increase_wakes_every_waiter() {
        let state = state_with_max(1);
        state.acquire_slot().await; // fills the only slot

        let mut handles = Vec::new();
        for _ in 0..3 {
            handles.push(tokio::spawn({
                let state = Arc::clone(&state);
                async move {
                    state.acquire_slot().await;
                }
            }));
        }
        tokio::time::advance(Duration::from_millis(100)).await;
        for handle in &handles {
            assert!(
                !handle.is_finished(),
                "no waiter may run while capacity is 1"
            );
        }

        // Simulate update_settings raising max from 1 to 4.
        state.slot.lock().unwrap().max = 4;
        state.slots_capacity_changed();

        tokio::time::advance(Duration::from_millis(100)).await;
        for handle in handles {
            tokio::time::timeout(Duration::from_millis(500), handle)
                .await
                .expect("every waiter must wake when capacity grows")
                .expect("task must not panic");
        }
        assert_eq!(state.slot.lock().unwrap().running, 4);
    }

    #[tokio::test(start_paused = true)]
    async fn new_arrivals_do_not_jump_the_queue() {
        let state = state_with_max(1);
        state.acquire_slot().await;

        let first = tokio::spawn({
            let state = Arc::clone(&state);
            async move {
                state.acquire_slot().await;
            }
        });
        tokio::time::advance(Duration::from_millis(50)).await;

        let second = tokio::spawn({
            let state = Arc::clone(&state);
            async move {
                state.acquire_slot().await;
            }
        });
        tokio::time::advance(Duration::from_millis(50)).await;

        state.release_slot();
        tokio::time::advance(Duration::from_millis(50)).await;
        // Only the FIFO head may hold a slot now; the other is still waiting.
        let finished_first = first.is_finished();
        let finished_second = second.is_finished();
        assert_ne!(
            (finished_first, finished_second),
            (true, true),
            "two queued waiters cannot both be served by one slot"
        );
        assert!(
            finished_first,
            "the longer-waiting job must be served first"
        );
        assert_eq!(state.slot.lock().unwrap().running, 1);
    }

    #[test]
    fn set_job_status_never_unfinishes() {
        let state = state_with_max(2);
        register(&state, "j1");
        state.set_job_status("j1", JobStatus::Processing);
        state.set_job_status("j1", JobStatus::Canceled);
        // A late progress event must not resurrect the canceled job.
        state.set_job_status("j1", JobStatus::Processing);
        let jobs = state.jobs.lock().unwrap();
        assert!(matches!(jobs["j1"].status, JobStatus::Canceled));
    }

    #[test]
    fn remove_finished_job_rules() {
        let state = state_with_max(2);
        register(&state, "done-job");
        register(&state, "active-job");

        state.set_job_status("done-job", JobStatus::Done);
        state.set_job_status("active-job", JobStatus::Processing);

        // Unknown id → Ok(None), idempotent (e.g. already removed on the UI).
        assert!(state
            .remove_finished_job("never-registered")
            .unwrap()
            .is_none());
        // Active job → refused.
        assert!(state.remove_finished_job("active-job").is_err());
        assert!(state.job_exists("active-job"));
        // Finished job → removed, spec returned.
        let removed = state.remove_finished_job("done-job").unwrap();
        assert_eq!(
            removed.expect("finished job must be removable").id,
            "done-job"
        );
        assert!(!state.job_exists("done-job"));
        // Removing again → Ok(None), stays idempotent.
        assert!(state.remove_finished_job("done-job").unwrap().is_none());
    }

    #[test]
    fn clear_finished_only_removes_terminal_jobs() {
        let state = state_with_max(2);
        for (id, status) in [
            ("a", JobStatus::Done),
            ("b", JobStatus::Error),
            ("c", JobStatus::Canceled),
            ("d", JobStatus::Processing),
            ("e", JobStatus::Queued),
        ] {
            register(&state, id);
            state.set_job_status(id, status);
        }
        assert_eq!(state.clear_finished_jobs(), 3);
        assert!(state.job_exists("d"));
        assert!(state.job_exists("e"));
        assert!(!state.job_exists("a"));
        assert!(!state.job_exists("b"));
        assert!(!state.job_exists("c"));
        // Idempotent.
        assert_eq!(state.clear_finished_jobs(), 0);
    }

    #[test]
    fn canceled_job_is_active_no_longer() {
        let control = JobControl::new(spec("x"));
        assert!(control.is_active());
        let mut control = control;
        control.status = JobStatus::Canceled;
        assert!(control.is_finished());
        control.status = JobStatus::Error;
        assert!(control.is_finished());
        control.status = JobStatus::Done;
        assert!(control.is_finished());
    }
}
