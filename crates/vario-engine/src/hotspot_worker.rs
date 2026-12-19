//! Chooses the next thermal point on its own thread.
//!
//! A choice checks the ground along the glide path to several points, like the landing
//! search (see `landing_worker`), so it must not run on the engine thread. Unlike the
//! landing search the chooser remembers things between choices (the point shown, points
//! ticked off, the thermals of this flight): the thread owns it, and the engine hands it
//! the processor's work in order — notes, resets and choices — through one queue.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

use flight_core::hotspots::{ChooserInput, Hotspot, HotspotChooser, Position};
use flight_core::terrain::{NoTerrain, Terrain};

use crate::lock;
use crate::processor::{HotspotJob, HotspotQuery, HotspotResult};

/// What the thread holds: the chooser and the points of this flight. Without threads, so
/// the processor's tests can run the jobs directly.
#[derive(Debug, Default)]
pub(crate) struct HotspotState {
    chooser: HotspotChooser,
    points: Arc<Vec<Hotspot>>,
}

impl HotspotState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Carries out one job. Returns the choice for [`HotspotJob::Choose`], stamped with
    /// the fix time of its query; `None` for the others (they only change what is
    /// remembered).
    pub fn apply(
        &mut self,
        job: HotspotJob,
        terrain: &dyn Terrain,
    ) -> Option<Option<HotspotResult>> {
        match job {
            HotspotJob::Reset => {
                self.chooser.reset();
                self.points = Arc::new(Vec::new());
            }
            HotspotJob::Points(points) => {
                self.points = points;
                self.chooser.forget_ground();
            }
            HotspotJob::OwnThermal {
                latitude_deg,
                longitude_deg,
            } => self.chooser.note_own_thermal(latitude_deg, longitude_deg),
            HotspotJob::Circling {
                now_s,
                latitude_deg,
                longitude_deg,
            } => self
                .chooser
                .note_circling(now_s, latitude_deg, longitude_deg),
            HotspotJob::Choose(query) => {
                let point = self.choose(&query, terrain);
                return Some(point.map(|point| HotspotResult {
                    point,
                    fix_time_s: query.now_s,
                }));
            }
        }
        None
    }

    /// The ground changed (regions installed, removed, shown or hidden): the heights
    /// remembered at the points no longer hold.
    pub fn terrain_changed(&mut self) {
        self.chooser.forget_ground();
    }

    fn choose(&mut self, query: &HotspotQuery, terrain: &dyn Terrain) -> Option<Hotspot> {
        // Without a usable position the chooser only notes that it could not choose (it
        // treats a position that is not finite that way), and keeps the point shown so far
        // for its next choice.
        let unknown = Position {
            latitude_deg: f64::NAN,
            longitude_deg: f64::NAN,
            altitude_m: f64::NAN,
        };
        let input = ChooserInput {
            now_s: query.now_s,
            position: query.position.unwrap_or(unknown),
            model: query.model,
            reserve_m: query.reserve_m,
            hotspots: &self.points,
        };
        self.chooser
            .choose(&input, terrain)
            .map(|chosen| chosen.hotspot)
    }
}

/// State shared between the worker thread and its owner.
struct Shared {
    /// Jobs waiting, oldest first, each with the generation it was handed over in.
    jobs: Mutex<VecDeque<(HotspotJob, u64)>>,
    /// Lets the thread sleep until a job arrives (see `landing_worker`).
    wake: Condvar,
    /// Bumped by `clear` and `reset`: a choice handed over before is still made (it ticks
    /// points off), but its result is thrown away.
    generation: Mutex<u64>,
    result: Mutex<Option<HotspotResult>>,
    /// The ground, and how often it was replaced (so the thread notices a change).
    terrain: Mutex<(Arc<dyn Terrain>, u64)>,
    stop: AtomicBool,
    /// `true` from taking a job (under the jobs lock) until it is done; lets the tests
    /// wait for real completion. `#[cfg(test)]`: only built for the tests.
    #[cfg(test)]
    busy: AtomicBool,
}

/// The choosing thread. Stops when the value is dropped.
pub(crate) struct HotspotWorker {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl HotspotWorker {
    pub fn start() -> io::Result<HotspotWorker> {
        let shared = Arc::new(Shared {
            jobs: Mutex::new(VecDeque::new()),
            wake: Condvar::new(),
            generation: Mutex::new(0),
            result: Mutex::new(None),
            terrain: Mutex::new((Arc::new(NoTerrain), 0)),
            stop: AtomicBool::new(false),
            #[cfg(test)]
            busy: AtomicBool::new(false),
        });
        let thread_shared = Arc::clone(&shared);
        let thread = std::thread::Builder::new()
            .name("vario-hotspots".to_owned())
            .spawn(move || run(&thread_shared))?;
        Ok(HotspotWorker {
            shared,
            thread: Some(thread),
        })
    }

    /// Replaces the ground the choices run against. Never waits for a running choice.
    pub fn set_terrain(&self, terrain: Arc<dyn Terrain>) {
        let mut current = lock(&self.shared.terrain);
        *current = (terrain, current.1 + 1);
    }

    /// Hands a job of the processor over, to the method for it.
    pub fn send(&self, job: HotspotJob) {
        match job {
            HotspotJob::Reset => self.reset(),
            HotspotJob::Choose(query) => self.submit(query),
            HotspotJob::Circling {
                now_s,
                latitude_deg,
                longitude_deg,
            } => self.note_circling(now_s, latitude_deg, longitude_deg),
            HotspotJob::OwnThermal {
                latitude_deg,
                longitude_deg,
            } => self.note_own_thermal(latitude_deg, longitude_deg),
            // `name @ pattern` matches the pattern and keeps the whole value as `name`.
            points @ HotspotJob::Points(_) => self.push(points),
        }
    }

    /// Hands a choice over. A choice still waiting at the end of the queue is replaced:
    /// only the latest counts. Notes before it stay, in order.
    pub fn submit(&self, query: HotspotQuery) {
        let mut jobs = lock(&self.shared.jobs);
        let generation = *lock(&self.shared.generation);
        if let Some((HotspotJob::Choose(_), _)) = jobs.back() {
            jobs.pop_back();
        }
        jobs.push_back((HotspotJob::Choose(query), generation));
        self.shared.wake.notify_one();
    }

    /// The glider circles here now.
    pub fn note_circling(&self, now_s: f64, latitude_deg: f64, longitude_deg: f64) {
        self.push(HotspotJob::Circling {
            now_s,
            latitude_deg,
            longitude_deg,
        });
    }

    /// A thermal of this flight was noted here.
    pub fn note_own_thermal(&self, latitude_deg: f64, longitude_deg: f64) {
        self.push(HotspotJob::OwnThermal {
            latitude_deg,
            longitude_deg,
        });
    }

    /// Forgets everything at once: the jobs still waiting, the result, and (as the next
    /// job) what the chooser remembers and the points.
    pub fn reset(&self) {
        {
            let mut jobs = lock(&self.shared.jobs);
            jobs.clear();
            let mut generation = lock(&self.shared.generation);
            *generation += 1;
            jobs.push_back((HotspotJob::Reset, *generation));
            *lock(&self.shared.result) = None;
        }
        self.shared.wake.notify_one();
    }

    /// Drops the result, also the one of a choice running or waiting now, e.g. while no
    /// point may be shown. The jobs themselves still run: they keep the chooser up to date.
    pub fn clear(&self) {
        // Under the jobs lock like `submit`, so a choice is either handed over before
        // (its result is discarded) or after (it counts).
        let _jobs = lock(&self.shared.jobs);
        *lock(&self.shared.generation) += 1;
        *lock(&self.shared.result) = None;
    }

    /// The point of the latest choice, if any, with the fix time of its query.
    pub fn result(&self) -> Option<HotspotResult> {
        *lock(&self.shared.result)
    }

    fn push(&self, job: HotspotJob) {
        let mut jobs = lock(&self.shared.jobs);
        let generation = *lock(&self.shared.generation);
        jobs.push_back((job, generation));
        self.shared.wake.notify_one();
    }
}

impl Drop for HotspotWorker {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        // Take the jobs lock while waking, so the thread cannot miss the wake-up between
        // checking `stop` and going to sleep.
        {
            let _jobs = lock(&self.shared.jobs);
            self.shared.wake.notify_one();
        }
        if let Some(thread) = self.thread.take() {
            // An error here means the thread panicked; there is nothing left to do.
            let _ = thread.join();
        }
    }
}

fn run(shared: &Shared) {
    let mut state = HotspotState::new();
    let mut terrain_version = 0;
    loop {
        let (job, generation) = {
            let mut jobs = lock(&shared.jobs);
            loop {
                if shared.stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(next) = jobs.pop_front() {
                    #[cfg(test)]
                    shared.busy.store(true, Ordering::SeqCst);
                    break next;
                }
                // `wait` releases the lock while sleeping and takes it again on waking.
                jobs = shared
                    .wake
                    .wait(jobs)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
        };
        // Clone the `Arc` (cheap: only a counter goes up) and release the lock at once.
        let (terrain, version) = {
            let current = lock(&shared.terrain);
            (Arc::clone(&current.0), current.1)
        };
        if version != terrain_version {
            terrain_version = version;
            state.terrain_changed();
        }
        if let Some(point) = state.apply(job, terrain.as_ref()) {
            // Hold the generation lock while storing, so `clear` cannot slip in between.
            let current = lock(&shared.generation);
            if *current == generation {
                *lock(&shared.result) = point;
            }
        }
        #[cfg(test)]
        shared.busy.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_core::geo;
    use flight_core::hotspots::GlideModel;
    use flight_core::terrain::FlatTerrain;
    use std::time::{Duration, Instant};

    const LAT: f64 = 47.0;
    const LON: f64 = 11.0;

    /// A point `north_m` north of (LAT, LON).
    fn point(north_m: f64) -> Hotspot {
        let (latitude_deg, longitude_deg) = geo::offset_position(LAT, LON, north_m, 0.0);
        Hotspot {
            latitude_deg,
            longitude_deg,
            probability: 0.3,
        }
    }

    /// Gliding north at ratio 8 from (LAT, LON), 1000 m above the flat ground at 1000 m.
    fn query(now_s: f64) -> HotspotQuery {
        HotspotQuery {
            now_s,
            position: Some(Position {
                latitude_deg: LAT,
                longitude_deg: LON,
                altitude_m: 2000.0,
            }),
            model: Some(GlideModel::Measured {
                ratio: 8.0,
                course_deg: 0.0,
            }),
            reserve_m: 150.0,
        }
    }

    /// Waits until the thread has done everything handed over so far: the queue is
    /// empty and no job is running. Both are looked at under the jobs lock, and the
    /// thread marks itself busy under that lock when it takes a job, so a job cannot be
    /// between the two.
    fn settled(worker: &HotspotWorker) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            {
                let jobs = lock(&worker.shared.jobs);
                if jobs.is_empty() && !worker.shared.busy.load(Ordering::SeqCst) {
                    return;
                }
            }
            assert!(Instant::now() < deadline, "jobs not done in time");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn chooses_and_forgets_on_clear_and_reset() {
        let worker = HotspotWorker::start().unwrap();
        worker.set_terrain(Arc::new(FlatTerrain(1000.0)));
        worker.send(HotspotJob::Points(Arc::new(vec![point(2000.0)])));
        worker.submit(query(1.0));
        settled(&worker);
        assert_eq!(worker.result().map(|r| r.point), Some(point(2000.0)));

        worker.clear();
        assert_eq!(worker.result(), None);
        // A choice after the clear counts again.
        worker.submit(query(2.0));
        settled(&worker);
        assert_eq!(worker.result().map(|r| r.point), Some(point(2000.0)));

        // A reset also drops the points: nothing to choose from any more.
        worker.reset();
        assert_eq!(worker.result(), None);
        worker.submit(query(3.0));
        settled(&worker);
        assert_eq!(worker.result(), None);
        // Dropping joins the thread; the test would hang here if it did not stop.
        drop(worker);
    }

    #[test]
    fn new_ground_or_new_points_forget_the_ground_at_the_points() {
        // From 2000 m at ratio 8 the point 2 km north costs 250 m: over ground at 1900 m
        // it is out of reach, over ground at 1000 m in reach.
        let worker = HotspotWorker::start().unwrap();
        worker.set_terrain(Arc::new(FlatTerrain(1900.0)));
        worker.send(HotspotJob::Points(Arc::new(vec![point(2000.0)])));
        worker.submit(query(1.0));
        settled(&worker);
        assert_eq!(worker.result(), None);
        worker.set_terrain(Arc::new(FlatTerrain(1000.0)));
        worker.submit(query(2.0));
        settled(&worker);
        assert_eq!(worker.result().map(|r| r.point), Some(point(2000.0)));

        // The same in the thread's state: a new list of points forgets as well.
        let mut state = HotspotState::new();
        let high = FlatTerrain(1900.0);
        state.apply(HotspotJob::Points(Arc::new(vec![point(2000.0)])), &high);
        assert_eq!(
            state.apply(HotspotJob::Choose(query(1.0)), &high),
            Some(None)
        );
        // Other ground and a new list (as after a new flight): the list alone forgets.
        let low = FlatTerrain(1000.0);
        state.apply(HotspotJob::Points(Arc::new(vec![point(2000.0)])), &low);
        assert!(matches!(
            state.apply(HotspotJob::Choose(query(2.0)), &low),
            Some(Some(_))
        ));
    }

    #[test]
    fn a_result_carries_the_fix_time_of_its_query() {
        let worker = HotspotWorker::start().unwrap();
        worker.set_terrain(Arc::new(FlatTerrain(1000.0)));
        worker.send(HotspotJob::Points(Arc::new(vec![point(2000.0)])));
        worker.submit(query(7.5));
        settled(&worker);
        assert_eq!(
            worker.result(),
            Some(HotspotResult {
                point: point(2000.0),
                fix_time_s: 7.5
            })
        );
    }

    #[test]
    fn notes_reach_the_chooser_before_the_choice_after_them() {
        let worker = HotspotWorker::start().unwrap();
        worker.set_terrain(Arc::new(FlatTerrain(1000.0)));
        worker.send(HotspotJob::Points(Arc::new(vec![point(2000.0)])));
        // Circling 100 m from the point ticks it off at the next choice.
        worker.note_circling(0.5, point(2100.0).latitude_deg, LON);
        worker.submit(query(1.0));
        settled(&worker);
        assert_eq!(worker.result(), None);

        // A thermal noted near the point keeps it out as well.
        let worker = HotspotWorker::start().unwrap();
        worker.set_terrain(Arc::new(FlatTerrain(1000.0)));
        worker.send(HotspotJob::Points(Arc::new(vec![point(2000.0)])));
        worker.note_own_thermal(point(1600.0).latitude_deg, LON);
        worker.submit(query(1.0));
        settled(&worker);
        assert_eq!(worker.result(), None);
    }

    #[test]
    fn only_the_latest_waiting_choice_runs() {
        let mut jobs = VecDeque::new();
        jobs.push_back((HotspotJob::Choose(query(1.0)), 0));
        let worker = HotspotWorker {
            shared: Arc::new(Shared {
                jobs: Mutex::new(jobs),
                wake: Condvar::new(),
                generation: Mutex::new(0),
                result: Mutex::new(None),
                terrain: Mutex::new((Arc::new(NoTerrain), 0)),
                stop: AtomicBool::new(false),
                busy: AtomicBool::new(false),
            }),
            // No thread: only the queue is looked at.
            thread: None,
        };
        worker.submit(query(2.0));
        worker.note_circling(2.5, LAT, LON);
        worker.submit(query(3.0));
        worker.submit(query(4.0));
        let times: Vec<String> = lock(&worker.shared.jobs)
            .iter()
            .map(|(job, _)| match job {
                HotspotJob::Choose(q) => format!("choose {}", q.now_s),
                HotspotJob::Circling { now_s, .. } => format!("circling {now_s}"),
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(times, ["choose 2", "circling 2.5", "choose 4"]);
    }
}
