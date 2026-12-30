use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use tokio::sync::{Notify, Semaphore};

use crate::detect::FfmpegStatus;
use crate::jobs::{Job, JobKind, JobMode, JobStatus, JobUpdate, Preset, StageMetrics};
use crate::resources::DeviceCapabilities;
use crate::settings::Settings;
use crate::updater::VerifiedUpdate;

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
    pub mode: JobMode,
    pub preset: Preset,
    pub target_format: Option<String>,
    pub input_size: u64,
}

/// Mutable per-job control data (lifecycle status, cancellation, kill switch).
pub struct JobControl {
    pub spec: JobSpec,
    /// Latest lifecycle status reported by the runner. Source of truth for
    /// which jobs may be retried or removed from the registry. `Canceled` is
    /// only ever written by the worker itself after the process really died
    /// and cleanup finished — the UI-visible request to cancel is `Canceling`.
    pub status: JobStatus,
    /// Set when the user cancels. Never reset by the worker itself — only
    /// `retry_job` clears it, and only once the previous attempt stopped.
    pub cancel: Arc<AtomicBool>,
    /// Notified when a cancel is requested, so a worker parked while waiting
    /// for a free slot wakes up and exits promptly instead of waiting for a
    /// slot it would never use.
    pub cancel_notify: Arc<Notify>,
    /// Kill switch of the running probe/encode, registered by the runner while
    /// its ffmpeg/ffprobe child is alive. `cancel_job` signals it and the
    /// waiter task — which exclusively owns the child process — stops it
    /// immediately. (Waiting on a shared `Mutex<Child>` made `cancel_job`
    /// block until the encode finished, so ffmpeg was never actually stopped
    /// early.)
    pub kill: Option<Arc<Notify>>,
    /// Bumped on every retry. Workers capture their generation at spawn time
    /// and exit if it changed, so a stale worker (e.g. one that was still
    /// waiting for a slot when the job was canceled and retried) can never
    /// run the same job alongside its replacement.
    pub generation: u64,
    /// `true` once the worker of the current generation fully exited — after
    /// the process (if any) was stopped and its cleanup finished. Together
    /// with a terminal `status` this is the proof that a retry/removal cannot
    /// collide with a still-running attempt.
    pub worker_done: bool,
    /// `true` when a worker was spawned for the current generation. Guards
    /// `start_jobs`/`retry_job` against spawning a second worker for the same
    /// attempt; reset when a new generation starts.
    pub started: bool,
    /// `true` if the user clicked Start while an Android `content://` import
    /// was still streaming; the import task will auto-start the worker once done.
    pub auto_start_after_import: bool,
    pub output_path: Option<String>,
    pub last_progress: Option<f32>,
    pub last_eta_secs: Option<u64>,
    pub last_fps: Option<f32>,
    pub last_kbps: Option<u64>,
    pub last_output_size: Option<u64>,
    pub last_error: Option<String>,
    pub last_warning: Option<String>,
    pub last_save_status: Option<String>,
    pub last_metrics: Option<StageMetrics>,
}

impl JobControl {
    pub fn new(spec: JobSpec) -> Self {
        Self {
            spec,
            status: JobStatus::Ready,
            cancel: Arc::new(AtomicBool::new(false)),
            cancel_notify: Arc::new(Notify::new()),
            kill: None,
            generation: 0,
            worker_done: false,
            started: false,
            auto_start_after_import: false,
            output_path: None,
            last_progress: None,
            last_eta_secs: None,
            last_fps: None,
            last_kbps: None,
            last_output_size: None,
            last_error: None,
            last_warning: None,
            last_save_status: None,
            last_metrics: None,
        }
    }

    /// Terminal states: the worker has (or will immediately) exit; the job may
    /// be removed from the registry.
    pub fn is_finished(&self) -> bool {
        self.status.is_terminal()
    }

    /// The attempt really ended: terminal status **and** the worker exited
    /// after stopping its process and finishing cleanup. Only this clears a
    /// job for retry/removal — a bare terminal status is not enough (a
    /// canceled encode may still be shutting down).
    pub fn is_fully_finished(&self) -> bool {
        self.status.is_terminal() && self.worker_done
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

#[cfg(target_os = "android")]
#[derive(Debug, Clone)]
pub struct IntentMeta {
    pub display_name: Option<String>,
    pub size: Option<u64>,
    pub direct_path: Option<String>,
}

/// An Android `content://` import that is registered but whose byte copy has
/// not started yet (it starts when the frontend calls `begin_imports`).
#[cfg(target_os = "android")]
pub struct AndroidImportSpec {
    pub raw_uri: String,
    pub dest_path: PathBuf,
    pub display_name: String,
    pub kind: JobKind,
    pub total_size: u64,
}

/// Global application state managed by Tauri. All mutable fields use interior
/// mutability; std mutex guards must never be held across `.await` points.
pub struct AppState {
    pub ffmpeg: RwLock<Option<FfmpegStatus>>,
    /// Serializes FFmpeg detection so concurrent callers never probe GPU
    /// encoders twice in parallel.
    pub detect_lock: tokio::sync::Mutex<()>,
    pub settings: Mutex<Settings>,
    /// Serializes the entire `update_settings` transaction (disk write +
    /// in-memory settings and slot update) so concurrent calls cannot diverge.
    pub settings_update_lock: Mutex<()>,
    pub slot: Mutex<SlotState>,
    pub jobs: Mutex<HashMap<String, JobControl>>,
    pub settings_path: Option<PathBuf>,
    /// Files received from the OS before the frontend drained them.
    pub pending_open: Mutex<Vec<String>>,
    /// Latest verified GitHub Release metadata returned by `check_for_update`.
    /// `download_and_install_update` refuses any asset not matching this entry.
    pub verified_update: Mutex<Option<VerifiedUpdate>>,
    /// Active preview extraction cancellation token (sequence id + notify).
    pub preview_seq: AtomicU64,
    pub preview_cancel: Mutex<Option<(u64, Arc<Notify>)>>,
    /// Bounds concurrent preview / thumbnail FFmpeg extractions so cards never flood CPU/RAM.
    pub preview_sem: Arc<Semaphore>,
    /// Queue-level pause switch (stops starting queued jobs without SIGSTOPing MediaCodec).
    pub queue_paused: AtomicBool,
    pub pause_notify: Arc<Notify>,
    /// Latest Android hardware/thermal/RAM snapshot from `android_device_caps.json`.
    pub device_caps: RwLock<Option<DeviceCapabilities>>,
    /// Local-only count of runtime HW encoder fallbacks by encoder name.
    pub hw_fallback_counts: Mutex<HashMap<String, u32>>,
    /// Current UI language (`"fa"`, `"en"`, or `"ar"`), used for Android notifications.
    pub ui_lang: Mutex<String>,
    /// App cache directory (used on Android to persist ForegroundService state).
    pub app_cache_dir: Mutex<Option<PathBuf>>,
    /// Last throttled timestamp written to Android `service_state.json`.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub last_service_write_ms: AtomicU64,
    /// Optional `(displayName, size)` metadata from Android `Intent`s keyed by URI.
    #[cfg(target_os = "android")]
    pub pending_intent_meta: Mutex<HashMap<String, IntentMeta>>,
    #[cfg(target_os = "android")]
    pub pending_imports: Mutex<HashMap<String, AndroidImportSpec>>,
}

impl AppState {
    pub fn new(settings: Settings) -> Self {
        let max = settings.max_concurrent;
        Self {
            ffmpeg: RwLock::new(None),
            detect_lock: tokio::sync::Mutex::new(()),
            settings: Mutex::new(settings),
            settings_update_lock: Mutex::new(()),
            slot: Mutex::new(SlotState::new(max)),
            jobs: Mutex::new(HashMap::new()),
            settings_path: None,
            pending_open: Mutex::new(Vec::new()),
            verified_update: Mutex::new(None),
            preview_seq: AtomicU64::new(0),
            preview_cancel: Mutex::new(None),
            preview_sem: Arc::new(Semaphore::new(2)),
            queue_paused: AtomicBool::new(false),
            pause_notify: Arc::new(Notify::new()),
            device_caps: RwLock::new(None),
            hw_fallback_counts: Mutex::new(HashMap::new()),
            ui_lang: Mutex::new("fa".to_string()),
            app_cache_dir: Mutex::new(None),
            last_service_write_ms: AtomicU64::new(0),
            #[cfg(target_os = "android")]
            pending_intent_meta: Mutex::new(HashMap::new()),
            #[cfg(target_os = "android")]
            pending_imports: Mutex::new(HashMap::new()),
        }
    }

    /// Await a free encoding slot. Waiters are served FIFO, and the `max`
    /// limit can change live via settings or dynamic resource policies.
    #[cfg(test)]
    pub async fn acquire_slot(&self) {
        self.acquire_slot_limited(MAX_CONCURRENT_SLOTS).await;
    }

    pub async fn acquire_slot_limited(&self, policy_cap: u32) {
        let notify = Arc::new(Notify::new());
        // A waiter that has been woken once keeps its turn: it takes a free
        // slot even when other jobs are queued behind it. Fresh arrivals may
        // only jump in when nobody is waiting, which keeps FIFO order.
        let mut woken = false;
        loop {
            {
                let mut slot = self.slot.lock().unwrap();
                let effective = slot.max.min(policy_cap.max(1));
                if slot.running < effective && (woken || slot.waiters.is_empty()) {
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

    /// Record a local hardware encoder fallback event for diagnostics.
    pub fn record_hw_fallback(&self, encoder: &str) {
        let mut counts = self.hw_fallback_counts.lock().unwrap();
        *counts.entry(encoder.to_string()).or_insert(0) += 1;
    }

    /// Compute the active resource policy using the latest device snapshot.
    pub fn current_policy(&self) -> crate::resources::ResourcePolicy {
        let user_max = self.settings.lock().unwrap().max_concurrent;
        let caps = self.device_caps.read().unwrap().clone();
        let mut policy =
            crate::resources::compute_policy(caps.as_ref(), user_max, cfg!(target_os = "android"));
        policy.hw_fallback_counts = self.hw_fallback_counts.lock().unwrap().clone();
        policy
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

    /// True while `generation` is still the job's current one and the job
    /// still exists (was not removed). Stale workers use this to exit.
    pub fn is_current_generation(&self, id: &str, generation: u64) -> bool {
        self.jobs
            .lock()
            .unwrap()
            .get(id)
            .is_some_and(|c| c.generation == generation)
    }

    /// Update the lifecycle status directly. Test-only helper: production code
    /// goes through `apply_update` (the central generation gate) or the
    /// cancel/retry core, which mutate the registry under their own locks.
    #[cfg(test)]
    pub fn set_job_status(&self, id: &str, status: JobStatus) {
        let mut jobs = self.jobs.lock().unwrap();
        if let Some(control) = jobs.get_mut(id) {
            if control.is_finished() && !status.is_terminal() {
                return;
            }
            control.status = status;
        }
    }

    /// Central, atomic gate for every worker-originated state/progress change
    /// (and therefore every event the worker may emit). Checks the generation
    /// and the update rules **under the same lock** that decides the outcome,
    /// so a retry racing with a worker update can never interleave: either
    /// the update belongs to the current generation and is applied, or it is
    /// dropped entirely — including on the wire.
    ///
    /// Returns the stamped update to emit, or `None` when the update must be
    /// silently discarded:
    /// - unknown job (removed),
    /// - update from a superseded (stale) generation,
    /// - any non-terminal update while a cancel was requested or the attempt
    ///   already ended (`Canceling` protection / no resurrection).
    pub fn apply_update(
        &self,
        id: &str,
        generation: u64,
        mut update: JobUpdate,
    ) -> Option<JobUpdate> {
        let mut jobs = self.jobs.lock().unwrap();
        let control = jobs.get_mut(id)?;
        if control.generation != generation {
            return None;
        }
        let cancel_requested = control.cancel.load(Ordering::SeqCst);
        let incoming = update.status;
        if let Some(status) = incoming {
            if !status.is_terminal() {
                // A cancel was requested (or already finished the attempt):
                // the worker must not drag the job back into a work state.
                if cancel_requested || control.is_finished() {
                    return None;
                }
            }
        } else if cancel_requested || control.is_finished() {
            // Progress-only ticks after a cancel or after the attempt ended
            // are inert noise — drop them before they can reach the UI.
            return None;
        }
        if let Some(status) = incoming {
            control.status = status;
        }
        if let Some(p) = &update.output_path {
            control.output_path = Some(p.clone());
        }
        if let Some(sz) = update.input_size {
            control.spec.input_size = sz;
        }
        if let Some(p) = update.progress {
            control.last_progress = p;
        }
        if let Some(e) = update.eta_secs {
            control.last_eta_secs = e;
        }
        if let Some(f) = update.fps {
            control.last_fps = f;
        }
        if let Some(k) = update.kbps {
            control.last_kbps = k;
        }
        if let Some(sz) = update.output_size {
            control.last_output_size = sz;
        }
        if let Some(err) = &update.error {
            control.last_error = err.clone();
        }
        if let Some(w) = &update.warning {
            control.last_warning = w.clone();
        }
        if let Some(ss) = &update.save_status {
            control.last_save_status = ss.clone();
        }
        if let Some(m) = &update.metrics {
            control.last_metrics = m.clone();
        }
        update.generation = Some(generation);
        Some(update)
    }

    /// Snapshot every job currently in the registry (used when the frontend
    /// reconnects after Android destroyed/recreated the WebView).
    pub fn snapshot_jobs(&self) -> Vec<Job> {
        let jobs = self.jobs.lock().unwrap();
        jobs.values()
            .map(|c| Job {
                id: c.spec.id.clone(),
                input_path: c.spec.input_path.clone(),
                output_path: c.output_path.clone(),
                file_name: c.spec.file_name.clone(),
                kind: c.spec.kind,
                mode: c.spec.mode,
                preset: c.spec.preset,
                target_format: c.spec.target_format.clone(),
                input_size: c.spec.input_size,
                status: c.status,
                progress: c.last_progress,
                eta_secs: c.last_eta_secs,
                fps: c.last_fps,
                kbps: c.last_kbps,
                output_size: c.last_output_size,
                error: c.last_error.clone(),
                warning: c.last_warning.clone(),
                generation: c.generation,
                save_status: c.last_save_status.clone(),
                metrics: c.last_metrics.clone(),
            })
            .collect()
    }

    /// Remove a fully finished job (terminal status **and** exited worker),
    /// returning its spec. Refuses anything else so no worker task or child
    /// process is ever left unmanaged — a canceled job whose worker is still
    /// killing ffmpeg / cleaning up stays in the registry until it settles.
    /// Unknown ids resolve to `Ok(None)` (already removed) to keep the
    /// operation idempotent.
    pub fn remove_finished_job(&self, id: &str) -> Result<Option<JobSpec>, ()> {
        let mut jobs = self.jobs.lock().unwrap();
        let Some(control) = jobs.get(id) else {
            return Ok(None);
        };
        let removable =
            control.is_fully_finished() || (control.status == JobStatus::Ready && !control.started);
        if !removable {
            return Err(());
        }
        let control = jobs.remove(id).expect("job checked above");
        Ok(Some(control.spec))
    }

    /// Remove every fully finished (done/error/canceled + worker exited) job.
    /// Returns the number of removed jobs. Anything whose attempt is still
    /// stopping or cleaning up is never touched.
    pub fn clear_finished_jobs(&self) -> usize {
        let mut jobs = self.jobs.lock().unwrap();
        let finished: Vec<String> = jobs
            .iter()
            .filter(|(_, control)| control.is_fully_finished())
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
            mode: JobMode::Compress,
            preset: Preset::Telegram,
            target_format: None,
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

    /// Mark a job as fully finished the way the worker does: terminal status
    /// first, then the worker-done marker once the attempt settled.
    fn finish(state: &AppState, id: &str, status: JobStatus) {
        state.set_job_status(id, status);
        state.jobs.lock().unwrap().get_mut(id).unwrap().worker_done = true;
    }

    #[test]
    fn remove_requires_terminal_status_and_exited_worker() {
        let state = state_with_max(2);
        register(&state, "done-job");
        register(&state, "canceling-job");

        state.set_job_status("done-job", JobStatus::Done);
        // Terminal status alone is not enough: the worker may still be
        // cleaning up, so removal must be refused until worker_done lands.
        assert!(state.remove_finished_job("done-job").is_err());
        assert!(state.job_exists("done-job"));
        finish(&state, "done-job", JobStatus::Done);
        assert!(state.remove_finished_job("done-job").unwrap().is_some());

        // A canceled-but-still-stopping attempt (Canceling) is never removable.
        state.set_job_status("canceling-job", JobStatus::Canceling);
        assert!(state.remove_finished_job("canceling-job").is_err());
        finish(&state, "canceling-job", JobStatus::Canceled);
        assert!(state
            .remove_finished_job("canceling-job")
            .unwrap()
            .is_some());
    }

    #[test]
    fn clear_finished_only_removes_fully_finished_jobs() {
        let state = state_with_max(2);
        for (id, status) in [
            ("a", JobStatus::Done),
            ("b", JobStatus::Error),
            ("c", JobStatus::Canceled),
            ("d", JobStatus::Processing),
            ("e", JobStatus::Queued),
            ("f", JobStatus::Canceling),
        ] {
            register(&state, id);
            state.set_job_status(id, status);
        }
        // "a" has a terminal status but its worker has not reported exit yet.
        assert_eq!(state.clear_finished_jobs(), 0);
        for (id, status) in [
            ("a", JobStatus::Done),
            ("b", JobStatus::Error),
            ("c", JobStatus::Canceled),
        ] {
            finish(&state, id, status);
        }
        assert_eq!(state.clear_finished_jobs(), 3);
        assert!(state.job_exists("d"));
        assert!(state.job_exists("e"));
        assert!(state.job_exists("f"), "a stopping attempt is not clearable");
        assert!(!state.job_exists("a"));
        assert!(!state.job_exists("b"));
        assert!(!state.job_exists("c"));
        // Idempotent.
        assert_eq!(state.clear_finished_jobs(), 0);
    }

    #[test]
    fn canceled_job_is_active_no_longer() {
        let control = JobControl::new(spec("x"));
        assert!(!control.is_finished());
        let mut control = control;
        control.status = JobStatus::Canceled;
        assert!(control.is_finished());
        assert!(
            !control.is_fully_finished(),
            "terminal status without worker_done is not a real finish"
        );
        control.worker_done = true;
        assert!(control.is_fully_finished());
        control.status = JobStatus::Error;
        assert!(control.is_fully_finished());
        control.status = JobStatus::Done;
        assert!(control.is_finished());
    }

    // --- Central update gate (generation guard) -------------------------------

    fn update(id: &str, status: JobStatus) -> JobUpdate {
        JobUpdate {
            status: Some(status),
            ..JobUpdate::new(id)
        }
    }

    #[test]
    fn apply_update_stamps_and_applies_current_generation() {
        let state = state_with_max(2);
        register(&state, "j1");
        let stamped = state
            .apply_update("j1", 0, update("j1", JobStatus::Processing))
            .expect("current-generation update must be accepted");
        assert_eq!(stamped.generation, Some(0));
        assert!(matches!(stamped.status, Some(JobStatus::Processing)));
        assert!(matches!(
            state.jobs.lock().unwrap()["j1"].status,
            JobStatus::Processing
        ));
    }

    #[test]
    fn apply_update_drops_stale_generation() {
        let state = state_with_max(2);
        register(&state, "j1");
        // The registry moved on to generation 1 (a retry happened).
        state.jobs.lock().unwrap().get_mut("j1").unwrap().generation = 1;
        // A stale worker (generation 0) may neither change the status ...
        assert!(state
            .apply_update("j1", 0, update("j1", JobStatus::Error))
            .is_none());
        // ... nor push progress.
        let mut progress_only = JobUpdate::new("j1");
        progress_only.progress = Some(Some(50.0));
        assert!(state.apply_update("j1", 0, progress_only).is_none());
        assert!(matches!(
            state.jobs.lock().unwrap()["j1"].status,
            JobStatus::Ready
        ));
    }

    #[test]
    fn apply_update_drops_work_states_after_cancel_request() {
        let state = state_with_max(2);
        register(&state, "j1");
        state.jobs.lock().unwrap()["j1"]
            .cancel
            .store(true, Ordering::SeqCst);
        state.set_job_status("j1", JobStatus::Canceling);

        // Progress ticks racing with the kill are inert.
        let mut progress_only = JobUpdate::new("j1");
        progress_only.progress = Some(Some(42.0));
        assert!(state.apply_update("j1", 0, progress_only).is_none());
        // The worker cannot drag the job back into a work state either.
        assert!(state
            .apply_update("j1", 0, update("j1", JobStatus::Processing))
            .is_none());

        // Only the terminal report of the attempt itself passes.
        let mut canceled = update("j1", JobStatus::Canceled);
        canceled.error = Some(Some("error.canceled".into()));
        assert!(state.apply_update("j1", 0, canceled).is_some());
        assert!(matches!(
            state.jobs.lock().unwrap()["j1"].status,
            JobStatus::Canceled
        ));
    }

    #[test]
    fn apply_update_never_unfinishes() {
        let state = state_with_max(2);
        register(&state, "j1");
        state.set_job_status("j1", JobStatus::Done);
        assert!(state
            .apply_update("j1", 0, update("j1", JobStatus::Processing))
            .is_none());
        assert!(matches!(
            state.jobs.lock().unwrap()["j1"].status,
            JobStatus::Done
        ));
        // Unknown job → dropped.
        assert!(state
            .apply_update("ghost", 0, update("ghost", JobStatus::Done))
            .is_none());
    }

    #[test]
    fn canceling_status_is_not_terminal() {
        let state = state_with_max(2);
        register(&state, "j1");
        state.set_job_status("j1", JobStatus::Canceling);
        let jobs = state.jobs.lock().unwrap();
        assert!(!jobs["j1"].status.is_terminal());
        assert!(
            !jobs["j1"].is_fully_finished(),
            "a canceling attempt stays under the worker's control"
        );
    }
}
