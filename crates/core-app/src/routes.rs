//! Route planning: routes from the router of the region or straight lines,
//! with elevation from the installed regions; saved routes.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_gpx::{GpxDocument, GpxWaypoint, write_gpx};
use core_routing::{LatLon, OptionSpec, Profile, RouteOptions, Router, RoutingError};
use core_storage::RouteRecord;
use core_track::{Activity, Segment, Track, TrackPoint};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, now_ms};
use crate::plan::{LegCache, LegSpec, PlanRequest, RoutePlan};

/// A routing profile as offered to the user.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ProfileInfo {
    pub profile: Profile,
    pub options: Vec<OptionSpec>,
    /// Whether this build can compute the profile at all; routed profiles
    /// additionally need a region with routing data.
    pub available: bool,
}

/// Opens the router for the routing tiles of a region. The mobile apps give
/// their own (Valhalla outside the core); otherwise the one built in with the
/// feature `valhalla` is used.
pub trait RouterFactory: Send + Sync {
    fn open(&self, tiles: &Path) -> Result<Arc<dyn Router>, RoutingError>;
    /// Version of Valhalla behind the routers; regions whose routing data name
    /// another version are not routed. `None` skips the check.
    fn engine_version(&self) -> Option<String>;
}

#[cfg(feature = "valhalla")]
struct BuiltIn;

#[cfg(feature = "valhalla")]
impl RouterFactory for BuiltIn {
    fn open(&self, tiles: &Path) -> Result<Arc<dyn Router>, RoutingError> {
        Ok(Arc::new(core_routing::ValhallaRouter::open(tiles)?))
    }

    fn engine_version(&self) -> Option<String> {
        None
    }
}

/// Routing state owned by the app.
#[derive(Default)]
pub(crate) struct Routing {
    /// Set by the app; otherwise the built-in factory, if there is one.
    factory: Mutex<Option<Arc<dyn RouterFactory>>>,
    /// Open routers by region id.
    routers: Mutex<HashMap<String, Arc<dyn Router>>>,
    /// Computed legs, reused while their inputs stay the same.
    legs: Mutex<LegCache>,
    planned: Mutex<Option<RoutePlan>>,
    /// Counts the plans begun and the changes of `planned` by other means, so
    /// that a plan finishing after a newer one does not replace it.
    generation: AtomicU64,
    /// The saved route the planned route belongs to: loaded or saved last.
    loaded: Mutex<Loaded>,
}

/// The saved route the planned route belongs to, and whether the app has
/// seen the plan the planner followed last.
#[derive(Default)]
pub(crate) struct Loaded {
    id: Option<Uuid>,
    /// The planner followed a plan of another device that the app has not
    /// read yet ([`App::planned_route`]): its screen shows the plan before.
    unseen: bool,
}

impl Loaded {
    /// The route `id` is loaded, or none; anything followed before is moot.
    fn set(&mut self, id: Option<Uuid>) {
        *self = Loaded { id, unseen: false };
    }

    /// The app changes the planned route. A change from a screen that has
    /// not seen the followed plan is built on the plan before: the route lets
    /// go first, so that "save" stores a new route instead of writing the
    /// old plan over the newer one.
    fn app_changes_plan(&mut self) {
        if self.unseen {
            self.set(None);
        }
    }
}

impl Routing {
    pub(crate) fn routers(&self) -> MutexGuard<'_, HashMap<String, Arc<dyn Router>>> {
        self.routers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn legs(&self) -> MutexGuard<'_, LegCache> {
        self.legs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn factory(&self) -> Option<Arc<dyn RouterFactory>> {
        let set = self
            .factory
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        #[cfg(feature = "valhalla")]
        let set = set.or_else(|| Some(Arc::new(BuiltIn) as Arc<dyn RouterFactory>));
        set
    }

    /// Replaces the factory; routers opened by the old one are closed.
    pub(crate) fn set_factory(&self, factory: Arc<dyn RouterFactory>) {
        *self.factory.lock().unwrap_or_else(PoisonError::into_inner) = Some(factory);
        self.routers().clear();
        self.legs().clear();
    }

    /// The router of a region, opened on first use.
    pub(crate) fn router(
        &self,
        region: &str,
        tiles: &Path,
    ) -> Result<Arc<dyn Router>, RoutingError> {
        let mut routers = self.routers();
        if let Some(router) = routers.get(region) {
            return Ok(Arc::clone(router));
        }
        let factory = self
            .factory()
            .ok_or_else(|| RoutingError::Unavailable("this build has no routing engine".into()))?;
        let router = factory.open(tiles)?;
        routers.insert(region.to_string(), Arc::clone(&router));
        Ok(router)
    }

    pub(crate) fn loaded(&self) -> MutexGuard<'_, Loaded> {
        self.loaded.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn planned(&self) -> MutexGuard<'_, Option<RoutePlan>> {
        self.planned.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A plan asked by the app is begun; its result counts if nothing newer
    /// happens meanwhile. Under `loaded`, as one step with a follow of the
    /// synchronisation ([`Loaded::app_changes_plan`]).
    pub(crate) fn begin_plan(&self) -> u64 {
        let mut loaded = self.loaded();
        loaded.app_changes_plan();
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Keeps the result of the plan begun as `generation`, unless a newer plan
    /// was begun or the planned route was replaced since. True if it was
    /// kept: the planned route changed, and the caller tells the guide
    /// ([`Shared::plan_changed`](crate::app::Shared::plan_changed)).
    #[must_use]
    pub(crate) fn finish_plan(&self, generation: u64, plan: RoutePlan) -> bool {
        let mut planned = self.planned();
        let current = self.generation.load(Ordering::SeqCst) == generation;
        if current {
            *planned = Some(plan);
        }
        current
    }

    /// Replaces the planned route, as asked by the app
    /// ([`Loaded::app_changes_plan`]); plans still being computed no longer
    /// count. The caller tells the guide of the change
    /// ([`Shared::plan_changed`](crate::app::Shared::plan_changed)).
    pub(crate) fn set_planned(&self, plan: Option<RoutePlan>) {
        let mut loaded = self.loaded();
        loaded.app_changes_plan();
        let mut planned = self.planned();
        self.generation.fetch_add(1, Ordering::SeqCst);
        *planned = plan;
    }

    /// Closes the router of a region whose files are about to change.
    /// Computed legs may change with any region (routing and elevation data).
    pub(crate) fn forget_region(&self, id: &str) {
        self.routers().remove(id);
        self.legs().clear();
    }

    /// Saved route `id` was deleted: "save" stores the planned route anew,
    /// which stays on screen.
    pub(crate) fn unload(&self, id: Uuid) {
        let mut loaded = self.loaded();
        if loaded.id == Some(id) {
            loaded.set(None);
        }
    }

    /// The loaded and the planned route, held while a saved route is read
    /// or written with them as one step, against the synchronisation.
    /// Taken after `Shared::inner` (and the guidance before both); released
    /// before the guide is told.
    pub(crate) fn hold(&self) -> HeldPlanner<'_> {
        HeldPlanner {
            loaded: self.loaded(),
            planned: self.planned(),
            generation: &self.generation,
        }
    }
}

/// See [`Routing::hold`].
pub(crate) struct HeldPlanner<'a> {
    loaded: MutexGuard<'a, Loaded>,
    planned: MutexGuard<'a, Option<RoutePlan>>,
    generation: &'a AtomicU64,
}

/// What a new plan of saved route `id`, written by the synchronisation, does
/// to the planner.
pub(crate) enum NewPlan {
    /// The route is not the loaded one.
    Untouched,
    /// The planned route is the saved one: the new plan takes its place.
    Follow(Box<RoutePlan>),
    /// The planned route stays and stands for no saved route any more.
    Detach,
}

impl HeldPlanner<'_> {
    /// Decided before the new plan `arrived` is written into route `id`,
    /// whose plan saved so far is `stored`: the loaded route follows only if
    /// it is planned as it is saved and no guidance runs (`guided`).
    pub(crate) fn new_plan(
        &self,
        id: Uuid,
        stored: Option<&str>,
        arrived: &str,
        guided: bool,
    ) -> NewPlan {
        if self.loaded.id != Some(id) {
            return NewPlan::Untouched;
        }
        let Some(planned) = self.planned.as_ref() else {
            return NewPlan::Detach;
        };
        let as_saved = stored.and_then(|json| as_saved(json, &planned.request));
        if guided || as_saved != Some(true) || planned.request.waypoints.len() < 2 {
            return NewPlan::Detach;
        }
        match read_plan_json(arrived) {
            Ok(ReadPlan::Current(plan)) => NewPlan::Follow(plan),
            // An old plan is computed anew when loaded; not here, under the lock.
            Ok(ReadPlan::Old(_)) | Err(_) => NewPlan::Detach,
        }
    }

    /// After the new plan was written: carries out `what`. A running
    /// guidance is never told: a plan is followed only while none runs.
    pub(crate) fn apply(&mut self, what: NewPlan) {
        match what {
            NewPlan::Untouched => {}
            NewPlan::Detach => self.loaded.set(None),
            NewPlan::Follow(plan) => {
                // As `Routing::set_planned`: plans still being computed no longer count.
                self.generation.fetch_add(1, Ordering::SeqCst);
                *self.planned = Some(*plan);
                // Until the app reads it, its changes are built on the plan before.
                self.loaded.unseen = true;
            }
        }
    }

    /// Saved route `id`, read as `plan`, becomes the planned and loaded route.
    fn load(&mut self, id: Uuid, plan: RoutePlan) {
        // As `Routing::set_planned`: plans still being computed no longer count.
        self.generation.fetch_add(1, Ordering::SeqCst);
        *self.planned = Some(plan);
        self.loaded.set(Some(id));
    }
}

fn activity_of(profile: Profile) -> Option<Activity> {
    match profile {
        Profile::RoadBike | Profile::Trekking => Some(Activity::Bike),
        Profile::Mtb => Some(Activity::Mtb),
        Profile::Longboard => Some(Activity::Longboard),
        Profile::Hike => Some(Activity::Hike),
        Profile::Manual => Some(Activity::SkiTour),
        Profile::Car => None,
    }
}

/// The profiles of a route in order of first appearance, joined by `+`.
fn profile_label(request: &PlanRequest) -> String {
    joined(request, Profile::as_str, "+")
}

fn joined(request: &PlanRequest, name: fn(Profile) -> &'static str, between: &str) -> String {
    let mut names: Vec<&str> = Vec::new();
    for leg in &request.legs {
        let name = name(leg.profile);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(between)
}

/// The profile and the name a route with the stored plan `json` gets when it
/// is taken over as `name`. Without a name it gets the one the planner
/// proposes ("Wandern 12,35 km", see `defaultName` in Base's `route.ts`).
pub(crate) fn label_and_name(
    json: &str,
    name: &str,
    distance_m: f64,
) -> Result<(String, String), AppError> {
    let request = match read_plan_json(json)? {
        ReadPlan::Current(plan) => plan.request,
        ReadPlan::Old(old) => old.into_request(),
    };
    let name = match name.trim() {
        "" => {
            let profiles = joined(&request, german_name, " + ");
            let distance = match distance_m < 1000.0 {
                true => format!("{distance_m:.0} m"),
                false => format!("{:.2} km", distance_m / 1000.0).replace('.', ","),
            };
            format!("{profiles} {distance}")
        }
        name => name.to_owned(),
    };
    Ok((profile_label(&request), name))
}

/// As Base names the profiles (`route.profile.*` in `de.ts`).
fn german_name(profile: Profile) -> &'static str {
    match profile {
        Profile::RoadBike => "Rennrad",
        Profile::Trekking => "Trekkingrad",
        Profile::Mtb => "MTB",
        Profile::Longboard => "Longboard",
        Profile::Hike => "Wandern",
        Profile::Car => "Auto",
        Profile::Manual => "Skitour (manuell)",
    }
}

/// One track per stage, one segment per run of legs with the same activity;
/// the ends of the stages as waypoints.
fn plan_gpx(plan: &RoutePlan, name: &str) -> Result<String, AppError> {
    let several = plan.stages.len() > 1;
    let mut tracks = Vec::with_capacity(plan.stages.len());
    for (number, stage) in (1..).zip(&plan.stages) {
        let mut segments: Vec<(Option<Activity>, Vec<TrackPoint>)> = Vec::new();
        for leg in stage.from..stage.to {
            let activity = activity_of(plan.legs[leg].profile);
            let points = plan
                .elevation
                .iter()
                .filter(|point| point.leg == leg)
                .map(|point| TrackPoint {
                    lat: point.lat,
                    lon: point.lon,
                    ele: point.ele.map(f64::from),
                    time_ms: None,
                    h_accuracy_m: None,
                    speed_mps: None,
                });
            match segments.last_mut() {
                Some((last, run)) if *last == activity => run.extend(points),
                _ => segments.push((activity, points.collect())),
            }
        }
        segments.retain(|(_, points)| !points.is_empty());
        let first = segments.first().and_then(|(activity, _)| *activity);
        let uniform = segments.iter().all(|(activity, _)| *activity == first);
        tracks.push(Track {
            name: Some(if several {
                format!("{name} – Etappe {number}")
            } else {
                name.to_string()
            }),
            activity: if uniform { first } else { None },
            segments: segments
                .into_iter()
                .map(|(_, points)| Segment {
                    points,
                    ..Default::default()
                })
                .collect(),
        });
    }
    let waypoints = (1..)
        .zip(&plan.request.stage_ends)
        .map(|(number, &end)| {
            let at = plan.request.waypoints[end];
            let ele = plan
                .elevation
                .iter()
                .rev()
                .find(|point| point.leg + 1 == end)
                .and_then(|point| point.ele.map(f64::from));
            GpxWaypoint {
                lat: at.lat,
                lon: at.lon,
                ele,
                name: Some(format!("Etappe {number} Ende")),
            }
        })
        .collect();
    Ok(write_gpx(&GpxDocument {
        name: Some(name.to_string()),
        waypoints,
        tracks,
    })?)
}

/// What is read of a route saved before routes had legs.
#[derive(Deserialize)]
struct OldPlan {
    route: OldRoute,
    #[serde(default)]
    options: RouteOptions,
}

impl OldPlan {
    /// All legs alike, in its one profile.
    fn into_request(self) -> PlanRequest {
        let spec = LegSpec {
            profile: self.route.profile,
            options: self.options,
        };
        let legs = vec![spec; self.route.waypoints.len().saturating_sub(1)];
        PlanRequest {
            waypoints: self.route.waypoints,
            legs,
            stage_ends: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
struct OldRoute {
    profile: Profile,
    waypoints: Vec<LatLon>,
}

/// A plan as read from its JSON.
enum ReadPlan {
    Current(Box<RoutePlan>),
    Old(OldPlan),
}

/// Reads a current plan (it has a `format`) or an old one.
fn read_plan(value: &serde_json::Value) -> Result<ReadPlan, AppError> {
    let broken = |e: serde_json::Error| AppError::RoutePlan(e.to_string());
    if value.get("format").is_some() {
        return Ok(ReadPlan::Current(Box::new(
            RoutePlan::deserialize(value).map_err(broken)?,
        )));
    }
    Ok(ReadPlan::Old(OldPlan::deserialize(value).map_err(broken)?))
}

/// Reads a plan from its stored JSON text.
fn read_plan_json(json: &str) -> Result<ReadPlan, AppError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| AppError::RoutePlan(e.to_string()))?;
    read_plan(&value)
}

/// Whether `request` is planned as the saved plan `stored_json`: the same
/// request, or for a plan saved before routes had legs the same waypoints
/// (loading computes it anew from them, all legs alike). `None` if the saved
/// plan cannot be read. The one rule that keeps "save" from writing an old
/// plan over a newer one.
fn as_saved(stored_json: &str, request: &PlanRequest) -> Option<bool> {
    match read_plan_json(stored_json).ok()? {
        ReadPlan::Current(saved) => Some(same_request(&saved.request, request)),
        ReadPlan::Old(old) => Some(old.route.waypoints == request.waypoints),
    }
}

/// Whether two requests plan the same route: what "save" compares the
/// planned route with, the saved one and the one on screen.
fn same_request(a: &PlanRequest, b: &PlanRequest) -> bool {
    a == b
}

/// Whether a plan from elsewhere can be taken as it is: readable as a current
/// or an old one, and with a request the planner can work on (the editing
/// functions rely on one leg between each two waypoints).
pub(crate) fn check_plan(value: &serde_json::Value) -> Result<(), AppError> {
    match read_plan(value)? {
        ReadPlan::Current(plan) => {
            plan.request.validate()?;
            if plan.legs.len() != plan.request.legs.len() {
                return Err(AppError::RoutePlan(
                    "the plan has not one computed leg per leg of its request".into(),
                ));
            }
            Ok(())
        }
        ReadPlan::Old(old) if old.route.waypoints.len() < 2 => {
            Err(RoutingError::TooFewWaypoints.into())
        }
        ReadPlan::Old(_) => Ok(()),
    }
}

pub(crate) fn on_earth(lat: f64, lon: f64) -> bool {
    lat.abs() <= 90.0 && lon.abs() <= 180.0
}

/// Whether every position of a plan from someone else can be drawn.
pub(crate) fn plan_on_earth(json: &str) -> bool {
    let all = |line: &[LatLon]| line.iter().all(|at| on_earth(at.lat, at.lon));
    match read_plan_json(json) {
        Ok(ReadPlan::Current(plan)) => {
            all(&plan.request.waypoints)
                && plan.legs.iter().all(|leg| all(&leg.line))
                && plan.elevation.iter().all(|at| on_earth(at.lat, at.lon))
        }
        Ok(ReadPlan::Old(old)) => all(&old.route.waypoints),
        Err(_) => false,
    }
}

/// Which saved route a save writes.
enum SaveInto {
    /// The loaded one, else a new one.
    Loaded,
    /// The loaded one if it is this one, else a new one.
    Over(Option<Uuid>),
    New,
}

impl App {
    /// Routes from now on with routers of `factory`, e.g. Valhalla in the app.
    pub fn set_router_factory(&self, factory: Arc<dyn RouterFactory>) {
        self.shared.routing.set_factory(factory);
    }

    /// The routing profiles with their adjustable settings.
    pub fn route_profiles(&self) -> Vec<ProfileInfo> {
        let routed = self.shared.routing.factory().is_some();
        Profile::ALL
            .into_iter()
            .map(|profile| ProfileInfo {
                profile,
                options: profile.options().to_vec(),
                available: profile == Profile::Manual || routed,
            })
            .collect()
    }

    /// The route planned or loaded last.
    ///
    /// This is how the app looks at the plan the planner followed after a
    /// round ([`AppListener::on_sync_routes`](crate::AppListener::on_sync_routes)):
    /// reading it acknowledges that plan. Until then a change of the planned
    /// route asked by the app comes from a screen showing the plan before,
    /// and the loaded route lets go of it first. Read it only to show it.
    pub fn planned_route(&self) -> Option<RoutePlan> {
        let mut loaded = self.shared.routing.loaded();
        loaded.unseen = false;
        self.shared.routing.planned().clone()
    }

    /// Forgets the planned route (fewer than two points are left). The saved
    /// route it belongs to stays: "save" still overwrites it, unless the app
    /// has not read a plan followed since ([`App::planned_route`]).
    pub fn clear_planned_route(&self) {
        self.shared.routing.set_planned(None);
        self.shared.plan_changed();
    }

    /// Starts afresh: no planned route, and "save" stores a new one.
    pub fn start_new_route(&self) {
        self.clear_planned_route();
        self.shared.routing.loaded().set(None);
    }

    /// The planned route no longer stands for the saved one it came from, as
    /// after rerouting during the guidance: "save" stores a new route and the
    /// saved one stays as it was. The plan and a running guidance stay.
    pub fn detach_planned_route(&self) {
        self.shared.routing.loaded().set(None);
    }

    /// The saved route that "save" overwrites: the one loaded or saved last.
    pub fn loaded_route(&self) -> Option<Uuid> {
        self.shared.routing.loaded().id
    }

    /// Stores the planned route under a name. It replaces the saved route it
    /// was loaded from or saved as before; otherwise it is stored anew.
    ///
    /// `shown` is the request on screen, as given to
    /// [`plan_route`](App::plan_route). If the planned route is another one
    /// (a plan asked there was dropped, or a round put a newer plan in its
    /// place), nothing is written: [`AppError::PlanNotShown`].
    pub fn save_planned_route(
        &self,
        name: &str,
        shown: &PlanRequest,
    ) -> Result<RouteRecord, AppError> {
        self.store_planned_route(name, shown, SaveInto::Loaded)
    }

    /// Like [`save_planned_route`](App::save_planned_route), for an app
    /// that cannot be sure its screen and the core stand for the same saved
    /// route: `over` is the route the screen stands for (the one it loaded
    /// or saved last, `None` for a new one). Only if that is the loaded
    /// route is it replaced. Otherwise no saved route is touched: the
    /// planned route is stored as a new one, which the answer names and
    /// which is the loaded route from then on.
    pub fn save_planned_route_over(
        &self,
        name: &str,
        shown: &PlanRequest,
        over: Option<Uuid>,
    ) -> Result<RouteRecord, AppError> {
        self.store_planned_route(name, shown, SaveInto::Over(over))
    }

    /// Stores the planned route as a new saved route, which "save" overwrites
    /// from now on. `shown` as with [`save_planned_route`](App::save_planned_route).
    pub fn save_planned_route_as_new(
        &self,
        name: &str,
        shown: &PlanRequest,
    ) -> Result<RouteRecord, AppError> {
        self.store_planned_route(name, shown, SaveInto::New)
    }

    /// The plan stored, its comparison with the screen and the route it
    /// replaces are read under `inner`, which the synchronisation writes a
    /// new plan with: a plan that follows the newer one of another device
    /// is never written over by the one planned before, and only what the
    /// screen shows is stored, over the route the screen stands for.
    fn store_planned_route(
        &self,
        name: &str,
        shown: &PlanRequest,
        into: SaveInto,
    ) -> Result<RouteRecord, AppError> {
        let now = now_ms();
        let mut inner = self.shared.inner();
        let mut loaded = self.shared.routing.loaded();
        // Not `planned_route`: storing is no look at a followed plan.
        let plan = self.shared.routing.planned().clone();
        let plan = match plan {
            Some(plan) if same_request(&plan.request, shown) => plan,
            Some(_) => return Err(AppError::PlanNotShown),
            None if shown.waypoints.len() < 2 => return Err(AppError::NoRoutePlanned),
            None => return Err(AppError::PlanNotShown),
        };
        let json = serde_json::to_string(&plan).map_err(|e| AppError::RoutePlan(e.to_string()))?;
        let profile = profile_label(&plan.request);
        let replace = match into {
            SaveInto::Loaded => loaded.id,
            SaveInto::Over(believed) if believed == loaded.id => loaded.id,
            SaveInto::Over(_) | SaveInto::New => None,
        };
        let replaced = match replace {
            Some(id) => match inner.storage.replace_route(
                id,
                name,
                &profile,
                plan.total.distance_m,
                plan.total.ascent_m,
                &json,
                now,
            ) {
                Ok(()) => Some(id),
                // Deleted meanwhile: store it anew.
                Err(core_storage::StorageError::NotFound(_)) => None,
                Err(error) => return Err(error.into()),
            },
            None => None,
        };
        let id = match replaced {
            Some(id) => id,
            None => inner.storage.save_route(
                name,
                &profile,
                plan.total.distance_m,
                plan.total.ascent_m,
                &json,
                now,
            )?,
        };
        // The route stays loaded: a followed plan not read by the app stays
        // unseen, a change from its screen still lets the route go.
        if loaded.id != Some(id) {
            loaded.set(Some(id));
        }
        drop(loaded);
        let routes = inner.storage.list_routes();
        drop(inner);
        self.shared.changed_locally();
        routes?
            .into_iter()
            .find(|record| record.id == id)
            .ok_or(AppError::Storage(core_storage::StorageError::NotFound(id)))
    }

    /// The saved routes, newest first.
    pub fn saved_routes(&self) -> Result<Vec<RouteRecord>, AppError> {
        Ok(self.shared.inner().storage.list_routes()?)
    }

    /// A saved plan; one saved before routes had legs is computed anew from
    /// its waypoints, all legs in its one profile.
    fn load_plan(&self, id: Uuid) -> Result<RoutePlan, AppError> {
        let json = self.shared.inner().storage.route_plan(id)?;
        match read_plan_json(&json)? {
            ReadPlan::Current(plan) => Ok(*plan),
            ReadPlan::Old(old) => self.compute_old(old),
        }
    }

    /// The plan of a route saved before routes had legs, computed anew.
    fn compute_old(&self, old: OldPlan) -> Result<RoutePlan, AppError> {
        self.plan_route(&old.into_request())
    }

    /// A plan that passed [`check_plan`], to be looked at: an old one is
    /// computed anew, and the planned route stays as it is.
    pub(crate) fn plan_to_show(&self, json: &str) -> Result<RoutePlan, AppError> {
        match read_plan_json(json)? {
            ReadPlan::Current(plan) => Ok(*plan),
            ReadPlan::Old(old) => self.compute_plan(&old.into_request()),
        }
    }

    /// Whether saved route `id` is the loaded one and planned differently
    /// than it is saved: waypoints, legs or stage ends were changed and not
    /// saved yet.
    pub(crate) fn loaded_route_is_edited(&self, id: Uuid) -> bool {
        if self.loaded_route() != Some(id) {
            return false;
        }
        // Fewer than two points are left of it: that is a change as well.
        let Some(planned) = self.shared.routing.planned().clone() else {
            return true;
        };
        let Ok(json) = self.shared.inner().storage.route_plan(id) else {
            return false;
        };
        as_saved(&json, &planned.request) == Some(false)
    }

    /// Whether `request`, the route on screen, would be lost if replaced: it
    /// has waypoints and differs from what is saved of it.
    #[must_use]
    pub fn route_is_unsaved(&self, request: &PlanRequest) -> bool {
        if request.waypoints.is_empty() {
            return false;
        }
        let Some(id) = self.loaded_route() else {
            return true;
        };
        let Ok(json) = self.shared.inner().storage.route_plan(id) else {
            return true;
        };
        as_saved(&json, request) != Some(true)
    }

    /// Loads a saved route; it becomes the planned route.
    ///
    /// The plan is read and becomes the planned and loaded route as one
    /// step under `inner`, which the synchronisation writes a new plan
    /// with. A plan saved before routes had legs is computed anew without
    /// the lock; if the saved plan changed meanwhile, it is read again.
    pub fn saved_route(&self, id: Uuid) -> Result<RoutePlan, AppError> {
        let mut computed: Option<(String, RoutePlan)> = None;
        let plan = loop {
            let inner = self.shared.inner();
            let json = inner.storage.route_plan(id)?;
            let plan = match computed.take() {
                Some((from, plan)) if from == json => plan,
                _ => match read_plan_json(&json)? {
                    ReadPlan::Current(plan) => *plan,
                    ReadPlan::Old(old) => {
                        drop(inner);
                        computed = Some((json, self.compute_old(old)?));
                        continue;
                    }
                },
            };
            self.shared.routing.hold().load(id, plan.clone());
            break plan;
        };
        self.shared.plan_changed();
        Ok(plan)
    }

    pub fn rename_route(&self, id: Uuid, name: &str) -> Result<(), AppError> {
        self.shared
            .inner()
            .storage
            .rename_route(id, name, now_ms())?;
        self.shared.changed_locally();
        Ok(())
    }

    /// Deletes a saved route; if it was loaded, "save" stores the planned
    /// route anew.
    pub fn delete_route(&self, id: Uuid) -> Result<(), AppError> {
        self.shared.inner().storage.delete_route(id, now_ms())?;
        self.shared.routing.unload(id);
        self.shared.changed_locally();
        Ok(())
    }

    /// The planned route as a GPX 1.1 track with elevation, without times.
    pub fn export_planned_route_gpx(&self, name: &str) -> Result<String, AppError> {
        let plan = self.shared.routing.planned().clone();
        let plan = plan.ok_or(AppError::NoRoutePlanned)?;
        plan_gpx(&plan, name)
    }

    /// A saved route as a GPX 1.1 track.
    pub fn export_route_gpx(&self, id: Uuid) -> Result<String, AppError> {
        let plan = self.load_plan(id)?;
        let name = self
            .saved_routes()?
            .into_iter()
            .find(|record| record.id == id)
            .map(|record| record.name)
            .unwrap_or_default();
        plan_gpx(&plan, &name)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn a_longboard_route_is_ridden_as_longboard() {
        assert_eq!(activity_of(Profile::Longboard), Some(Activity::Longboard));
    }

    #[test]
    fn format_2_plan_loads_without_turns() {
        let value = serde_json::json!({
            "format": 2,
            "request": {
                "waypoints": [{"lat": 48.0, "lon": 11.0}, {"lat": 48.0, "lon": 11.01}],
                "legs": [{"profile": "hike"}],
                "stage_ends": []
            },
            "legs": [{
                "profile": "hike",
                "options": {},
                "line": [{"lat": 48.0, "lon": 11.0}, {"lat": 48.0, "lon": 11.01}],
                "distance_m": 745.0,
                "duration_s": null,
                "ascent_m": null,
                "descent_m": null,
                "time_s": null,
                "region": null,
                "max_mtb_scale": null,
                "error": null
            }],
            "elevation": [],
            "stages": [],
            "total": {
                "distance_m": 745.0, "ascent_m": null, "descent_m": null, "time_s": null,
                "min_ele_m": null, "max_ele_m": null, "failed_legs": 0
            }
        });
        let ReadPlan::Current(plan) = read_plan(&value).unwrap() else {
            panic!("a plan with a format is a current one");
        };
        assert_eq!(plan.legs[0].turns, None);
    }
}
