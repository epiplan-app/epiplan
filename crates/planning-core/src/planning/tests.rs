//! Writes without the network: a fake my.epitech.eu (`Client::fake`) and a private `Gate`
//! (own counter, audit log in a temp folder). Nothing here reads the environment or `~/.config`.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{Duration, Utc};
use reqwest::Method;
use serde_json::{json, Value};

use super::*;
use crate::client::{ApiError, Client};

const ID: i64 = 42;
const MODULE: i64 = 7;

/// A date `days` from now at `hour`:00 UTC, as the API writes it.
fn iso(days: i64, hour: u32) -> String {
    format!("{}T{hour:02}:00:00.000Z", (Utc::now() + Duration::days(days)).format("%Y-%m-%d"))
}

fn event(id: i64, title: &str, start: String, end: String) -> Value {
    json!({
        "id": id, "fullTitle": title, "unitInstanceId": MODULE, "unitCode": "B-INN-100",
        "startDate": start, "endDate": end, "registrationDeadlineHours": 24,
        "registrationsCount": 3, "maxCapacity": 20, "activitySlotsEnabled": false,
        "isExam": false, "isCalendarEvent": false, "activityInstanceId": 1,
    })
}

/// What the fake API knows. Tests change it, then look at `calls`.
struct World {
    event: Value,
    /// Other activities around it (for overlaps).
    others: Vec<Value>,
    /// Ids I am registered to.
    mine: Vec<i64>,
    module_registered: bool,
    /// Answer of `/events/{id}/registrations/me` (null: not registered).
    me: Value,
    slots: Vec<Value>,
    /// Answer to POST / DELETE.
    write: Result<Value, u16>,
    calls: Vec<String>,
}

impl World {
    /// An open workshop in 3 days, 10:00–12:00, module registered, not registered to it yet.
    fn new() -> Self {
        World {
            event: event(ID, "Workshop Rust", iso(3, 10), iso(3, 12)),
            others: vec![],
            mine: vec![],
            module_registered: true,
            me: Value::Null,
            slots: vec![],
            write: Ok(Value::Null),
            calls: vec![],
        }
    }

    fn answer(&mut self, method: &Method, path: &str, query: &[(&str, String)]) -> Result<Value, ApiError> {
        let only_mine = query.iter().any(|(k, v)| *k == "registered" && v == "me");
        self.calls.push(format!("{method} {path}{}", if only_mine { "?me" } else { "" }));
        if *method != Method::GET {
            return self.write.clone().map_err(|code| ApiError::Status(code, "refused".into()));
        }
        let all = || std::iter::once(&self.event).chain(&self.others);
        Ok(match path {
            "/auth/verify" => json!({
                "login": "moi@epitech.eu", "cursus": "bachelor", "semester": "1", "cursusSchoolYear": "2026",
            }),
            "/events" if only_mine => {
                Value::Array(all().filter(|e| self.mine.contains(&e["id"].as_i64().unwrap())).cloned().collect())
            }
            "/events" => Value::Array(all().cloned().collect()),
            "/units/instances" => json!({ "data": [{ "id": MODULE, "isRegistered": self.module_registered }] }),
            p if p == format!("/events/{ID}") => self.event.clone(),
            p if p == format!("/events/{ID}/registrations/me") => self.me.clone(),
            p if p == format!("/events/{ID}/slots") => Value::Array(self.slots.clone()),
            _ => return Err(ApiError::Status(404, format!("no route {path}"))),
        })
    }

    fn writes(&self) -> Vec<&String> {
        self.calls.iter().filter(|c| !c.starts_with("GET")).collect()
    }
}

fn client(world: &Arc<Mutex<World>>) -> Client {
    let world = Arc::clone(world);
    Client::fake(Box::new(move |method, path, query, _body, _token| world.lock().unwrap().answer(method, path, query)))
}

/// A write gate of its own: counter starting at 0, audit log in a fresh temp folder.
struct TestGate {
    done: AtomicU32,
    dir: PathBuf,
}

impl TestGate {
    fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "planning-core-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        TestGate { done: AtomicU32::new(0), dir }
    }

    fn gate(&self, enabled: bool, max: u32) -> Gate<'_> {
        Gate { enabled, max, done: &self.done, audit: self.dir.join("audit.jsonl") }
    }

    fn audit(&self) -> Vec<Value> {
        fs::read_to_string(self.dir.join("audit.jsonl"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }
}

impl Drop for TestGate {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn register_in(world: &Arc<Mutex<World>>, gate: &Gate, slot: Option<i64>, allow_overlap: bool, dry_run: bool) -> ActionResult {
    register_with(&client(world), gate, ID, slot, "test", allow_overlap, dry_run).unwrap()
}

// ---------- guarded_write ----------

fn write(c: &Client, gate: &Gate, dry_run: bool) -> ActionResult {
    guarded_write(c, gate, "register_event", ID, "test", dry_run, json!({ "plan": 1 }), Method::POST, "/x")
}

#[test]
fn dry_run_never_calls_the_api_and_is_audited() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    // Even with writes disabled: a dry run is always allowed.
    let r = write(&client(&world), &t.gate(false, 5), true);
    assert!(r.ok && r.dry_run);
    assert_eq!(r.would, Some(json!({ "plan": 1 })));
    assert!(world.lock().unwrap().writes().is_empty());
    assert_eq!(t.done.load(Ordering::SeqCst), 0);
    let log = t.audit();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0]["dry_run"], json!(true));
    assert_eq!(log[0]["action"], json!("register_event"));
    assert!(log[0]["at"].is_string());
}

#[test]
fn disabled_writes_are_refused_before_the_api() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    let r = write(&client(&world), &t.gate(false, 5), false);
    assert!(!r.ok);
    assert!(r.error.unwrap().contains("disabled"));
    assert!(world.lock().unwrap().writes().is_empty());
}

#[test]
fn budget_counts_only_successful_writes() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    let gate = t.gate(true, 2);
    let c = client(&world);

    world.lock().unwrap().write = Err(500);
    assert!(!write(&c, &gate, false).ok);
    assert_eq!(t.done.load(Ordering::SeqCst), 0, "a failed write does not use the budget");

    world.lock().unwrap().write = Ok(Value::Null);
    assert!(write(&c, &gate, false).ok);
    assert!(write(&c, &gate, false).ok);
    assert_eq!(t.done.load(Ordering::SeqCst), 2);

    let r = write(&c, &gate, false);
    assert!(r.error.unwrap().contains("budget"));
    assert_eq!(world.lock().unwrap().writes().len(), 3, "the 4th write never reaches the API");
}

#[test]
fn api_errors_are_returned_and_audited() {
    let world = Arc::new(Mutex::new(World::new()));
    world.lock().unwrap().write = Err(409);
    let t = TestGate::new();
    let r = write(&client(&world), &t.gate(true, 5), false);
    assert!(!r.ok && !r.dry_run);
    assert!(r.error.unwrap().contains("409"));
    let log = t.audit();
    assert_eq!(log[0]["ok"], json!(false));
    assert!(log[0]["error"].as_str().unwrap().contains("409"));
}

#[test]
fn successful_write_clears_the_read_cache() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    let c = client(&world);
    let reads = |w: &Arc<Mutex<World>>| w.lock().unwrap().calls.iter().filter(|c| *c == "GET /events").count();

    c.get_cached("/events", &[]).unwrap();
    c.get_cached("/events", &[]).unwrap();
    assert_eq!(reads(&world), 1, "second read served from the cache");

    assert!(write(&c, &t.gate(true, 5), false).ok);
    c.get_cached("/events", &[]).unwrap();
    assert_eq!(reads(&world), 2, "after a write the planning is read again");
}

// ---------- register ----------

#[test]
fn register_dry_run_returns_the_plan_without_writing() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    let r = register_in(&world, &t.gate(true, 5), None, false, true);
    assert!(r.ok && r.dry_run, "{:?}", r.error);
    let plan = r.would.unwrap();
    assert_eq!(plan["event_id"], json!(ID));
    assert_eq!(plan["register"], json!("Workshop Rust"));
    assert!(parse_any(plan["start"].as_str().unwrap()).is_ok(), "local start date");
    assert!(world.lock().unwrap().writes().is_empty());
}

#[test]
fn register_posts_to_the_event() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    let r = register_in(&world, &t.gate(true, 5), None, false, false);
    assert!(r.ok && !r.dry_run, "{:?}", r.error);
    assert_eq!(world.lock().unwrap().writes(), [&format!("POST /events/{ID}/registrations")]);
    assert_eq!(t.done.load(Ordering::SeqCst), 1);
}

#[test]
fn register_refuses_what_the_rules_forbid() {
    type Change = fn(&mut World);
    let cases: [(&str, Change, &str); 6] = [
        ("module not registered", |w| w.module_registered = false, "Not registered to module B-INN-100"),
        ("exam", |w| w.event["isExam"] = json!(true), "Exam"),
        ("deadline passed", |w| w.event["registrationDeadlineHours"] = json!(24 * 5), "Registration closed"),
        ("already over", |w| {
            w.event["startDate"] = json!(iso(-2, 10));
            w.event["endDate"] = json!(iso(-2, 12));
        }, "Registration closed"),
        ("full", |w| w.event["registrationsCount"] = json!(20), "full"),
        ("already registered", |w| w.me = json!({ "id": 1 }), "Already registered"),
    ];
    for (name, change, expected) in cases {
        let world = Arc::new(Mutex::new(World::new()));
        change(&mut world.lock().unwrap());
        let t = TestGate::new();
        let r = register_in(&world, &t.gate(true, 5), None, false, false);
        assert!(!r.ok, "{name}: should be refused");
        let error = r.error.unwrap_or_default();
        assert!(error.contains(expected), "{name}: got {error:?}");
        assert!(world.lock().unwrap().writes().is_empty(), "{name}: nothing written");
        assert!(t.audit().is_empty(), "{name}: refused before the gate, nothing audited");
    }
}

#[test]
fn unknown_event_is_refused() {
    let world = Arc::new(Mutex::new(World::new()));
    // The event exists but is not in my planning (other cursus...).
    world.lock().unwrap().event["isCalendarEvent"] = json!(true);
    let t = TestGate::new();
    let r = register_in(&world, &t.gate(true, 5), None, false, false);
    assert!(r.error.unwrap().contains("not found"));
}

fn slot(id: i64, taken: bool) -> Value {
    json!({
        "id": id, "startDate": iso(3, 10), "endDate": iso(3, 11),
        "registration": if taken { json!({ "student": { "login": "autre@epitech.eu" } }) } else { Value::Null },
    })
}

#[test]
fn slots_must_match_the_activity() {
    let t = TestGate::new();

    let world = Arc::new(Mutex::new(World::new()));
    let r = register_in(&world, &t.gate(true, 5), Some(1), false, false);
    assert!(r.error.unwrap().contains("has no slots"));

    let world = Arc::new(Mutex::new(World::new()));
    {
        let mut w = world.lock().unwrap();
        w.event["activitySlotsEnabled"] = json!(true);
        w.slots = vec![slot(1, true), slot(2, false)];
    }
    let r = register_in(&world, &t.gate(true, 5), None, false, false);
    assert!(r.error.unwrap().contains("pick a slot"));
    let r = register_in(&world, &t.gate(true, 5), Some(1), false, false);
    assert!(r.error.unwrap().contains("taken"), "slot 1 is someone else's");
    let r = register_in(&world, &t.gate(true, 5), Some(9), false, false);
    assert!(r.error.unwrap().contains("does not exist"));
    assert!(world.lock().unwrap().writes().is_empty());

    let r = register_in(&world, &t.gate(true, 5), Some(2), false, false);
    assert!(r.ok, "{:?}", r.error);
    assert_eq!(world.lock().unwrap().writes(), [&format!("POST /events/{ID}/slots/2/registrations")]);
}

#[test]
fn overlaps_with_my_activities_block_unless_allowed() {
    let world = Arc::new(Mutex::new(World::new()));
    {
        let mut w = world.lock().unwrap();
        // 11:00–13:00 overlaps 10:00–12:00 and I am registered: a conflict.
        w.others.push(event(50, "Kick-off", iso(3, 11), iso(3, 13)));
        // Same hours but not registered: not a conflict.
        w.others.push(event(51, "Autre", iso(3, 11), iso(3, 13)));
        // Registered but right after: not a conflict.
        w.others.push(event(52, "Ensuite", iso(3, 12), iso(3, 14)));
        w.mine = vec![50, 52];
    }
    let t = TestGate::new();
    let r = register_in(&world, &t.gate(true, 5), None, false, false);
    assert!(!r.ok);
    let conflicts = r.conflicts.unwrap();
    assert_eq!(conflicts.iter().map(|c| c.id).collect::<Vec<_>>(), [50]);
    assert_eq!(conflicts[0].title, "Kick-off");
    assert!(world.lock().unwrap().writes().is_empty());

    let r = register_in(&world, &t.gate(true, 5), None, true, false);
    assert!(r.ok, "allow_overlap: {:?}", r.error);
    assert_eq!(world.lock().unwrap().writes().len(), 1);
}

#[test]
fn register_checks_fresh_data_even_when_the_planning_is_cached() {
    let world = Arc::new(Mutex::new(World::new()));
    let t = TestGate::new();
    let c = client(&world);
    // Put in the 30 s cache the very windows `find_event` reads, as a list view would.
    let start = parse_any(world.lock().unwrap().event["startDate"].as_str().unwrap()).unwrap().with_timezone(&Utc);
    for (before, after) in [(1, 2), (7, 8)] {
        fetch_events(&c, start - Duration::days(before), start + Duration::days(after), true).unwrap();
    }

    // Meanwhile someone filled the last seat.
    world.lock().unwrap().event["registrationsCount"] = json!(20);
    let r = register_with(&c, &t.gate(true, 5), ID, None, "test", false, false).unwrap();
    assert!(r.error.unwrap().contains("full"), "the cached planning must not be trusted for a write");
}

// ---------- unregister ----------

#[test]
fn unregister_deletes_my_registration() {
    let world = Arc::new(Mutex::new(World::new()));
    world.lock().unwrap().me = json!({ "id": 1 });
    let t = TestGate::new();

    let r = unregister_with(&client(&world), &t.gate(true, 5), ID, "test", true).unwrap();
    assert!(r.ok && r.dry_run);
    assert_eq!(r.would.unwrap()["unregister"], json!("Workshop Rust"));
    assert!(world.lock().unwrap().writes().is_empty());

    let r = unregister_with(&client(&world), &t.gate(true, 5), ID, "test", false).unwrap();
    assert!(r.ok, "{:?}", r.error);
    assert_eq!(world.lock().unwrap().writes(), [&format!("DELETE /events/{ID}/registrations")]);
}

#[test]
fn unregister_from_my_slot() {
    let world = Arc::new(Mutex::new(World::new()));
    {
        let mut w = world.lock().unwrap();
        w.event["activitySlotsEnabled"] = json!(true);
        let mut mine = slot(3, false);
        mine["registration"] = json!({ "student": { "login": "moi@epitech.eu" } });
        w.slots = vec![slot(1, true), mine];
    }
    let t = TestGate::new();
    let r = unregister_with(&client(&world), &t.gate(true, 5), ID, "test", false).unwrap();
    assert!(r.ok, "{:?}", r.error);
    assert_eq!(world.lock().unwrap().writes(), [&format!("DELETE /events/{ID}/slots/3/registrations")]);
}

#[test]
fn unregister_refuses_when_not_possible() {
    let t = TestGate::new();

    let world = Arc::new(Mutex::new(World::new()));
    let r = unregister_with(&client(&world), &t.gate(true, 5), ID, "test", false).unwrap();
    assert!(r.error.unwrap().contains("Not registered"));

    let world = Arc::new(Mutex::new(World::new()));
    {
        let mut w = world.lock().unwrap();
        w.event["activitySlotsEnabled"] = json!(true);
        w.slots = vec![slot(1, true)];
    }
    let r = unregister_with(&client(&world), &t.gate(true, 5), ID, "test", false).unwrap();
    assert!(r.error.unwrap().contains("no slot"));

    let world = Arc::new(Mutex::new(World::new()));
    {
        let mut w = world.lock().unwrap();
        w.me = json!({ "id": 1 });
        w.event["registrationDeadlineHours"] = json!(24 * 5);
    }
    let r = unregister_with(&client(&world), &t.gate(true, 5), ID, "test", false).unwrap();
    assert!(r.error.unwrap().contains("window closed"));
    assert!(world.lock().unwrap().writes().is_empty());
}

// ---------- slots filled in order (sequentialSlots) ----------

/// A slot of the event day starting at `h:m` UTC, 30 min long.
fn slot_at(id: i64, h: u32, m: u32, taken: bool) -> Value {
    let day = (Utc::now() + Duration::days(3)).format("%Y-%m-%d");
    let (eh, em) = if m == 30 { (h + 1, 0) } else { (h, 30) };
    json!({
        "id": id,
        "startDate": format!("{day}T{h:02}:{m:02}:00.000Z"),
        "endDate": format!("{day}T{eh:02}:{em:02}:00.000Z"),
        "registration": if taken { json!({ "student": { "login": "autre@epitech.eu" } }) } else { Value::Null },
    })
}

/// The "Defense - my_ls" case: 3 slots per half hour, 08:00 and 08:30 full, 09:00 partly taken.
fn defense(descending: bool) -> Arc<Mutex<World>> {
    let world = Arc::new(Mutex::new(World::new()));
    {
        let mut w = world.lock().unwrap();
        w.event["activitySlotsEnabled"] = json!(true);
        w.event["sequentialSlots"] = json!(true);
        w.event["sequentialSlotsDescending"] = json!(descending);
        w.slots = vec![
            slot_at(1, 8, 0, true), slot_at(2, 8, 0, true), slot_at(3, 8, 0, true),
            slot_at(4, 8, 30, true), slot_at(5, 8, 30, true), slot_at(6, 8, 30, true),
            slot_at(7, 9, 0, true), slot_at(8, 9, 0, false), slot_at(9, 9, 0, false),
            slot_at(10, 9, 30, false), slot_at(11, 9, 30, false),
        ];
    }
    world
}

#[test]
fn sequential_slots_refuse_a_later_block_before_the_api_does() {
    let world = defense(false);
    let t = TestGate::new();
    // Dry run already says no: before, it said yes and the real write got a 409.
    let r = register_in(&world, &t.gate(true, 5), Some(10), false, true);
    let error = r.error.unwrap();
    assert!(error.starts_with("Slots fill in order"), "{error}");
    let expected = local(parse_any(world.lock().unwrap().slots[7]["startDate"].as_str().unwrap()).unwrap());
    assert!(error.contains(&expected), "names the open block {expected}: {error}");
    assert!(world.lock().unwrap().writes().is_empty());

    let r = register_in(&world, &t.gate(true, 5), Some(9), false, false);
    assert!(r.ok, "a free slot of the current block: {:?}", r.error);
    assert_eq!(world.lock().unwrap().writes(), [&format!("POST /events/{ID}/slots/9/registrations")]);
}

#[test]
fn descending_sequential_slots_start_from_the_last_block() {
    let world = defense(true);
    let t = TestGate::new();
    assert!(register_in(&world, &t.gate(true, 5), Some(8), false, false).error.unwrap().starts_with("Slots fill in order"));
    assert!(register_in(&world, &t.gate(true, 5), Some(11), false, false).ok);
}

#[test]
fn without_sequential_slots_any_free_slot_is_open() {
    let world = defense(false);
    world.lock().unwrap().event["sequentialSlots"] = json!(false);
    let t = TestGate::new();
    assert!(register_in(&world, &t.gate(true, 5), Some(10), false, false).ok);
}

#[test]
fn event_detail_marks_the_slots_not_open_yet() {
    let world = defense(false);
    let detail = event_detail(&client(&world), ID).unwrap();
    let locked: Vec<i64> = detail.slots.iter().filter(|s| s.locked).map(|s| s.id).collect();
    let open: Vec<i64> = detail.slots.iter().filter(|s| !s.taken && !s.locked).map(|s| s.id).collect();
    assert_eq!(locked, [10, 11]);
    assert_eq!(open, [8, 9]);
    assert!(detail.slots.iter().filter(|s| s.taken).all(|s| !s.locked), "a taken slot is taken, not locked");
}

/// The promotion filter replaces cursus and semester in the request, and my registrations still
/// come from my own planning.
#[test]
fn promotion_planning_asks_for_that_promotion_only() {
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = seen.clone();
    let c = Client::fake(Box::new(move |_method, path, query, _body, _token| {
        let q: Vec<String> = query.iter().map(|(k, v)| format!("{k}={v}")).collect();
        log.lock().unwrap().push(format!("{path}?{}", q.join("&")));
        Ok(match path {
            "/auth/verify" => json!({ "login": "me", "cursus": "PGE", "semester": 1 }),
            "/events" if q.iter().any(|x| x == "registered=me") => json!([{ "id": 2 }]),
            "/events" => json!([
                event(1, "Bootstrap", "2026-11-16T09:00:00+01:00".into(), "2026-11-16T12:00:00+01:00".into()),
                event(2, "Kick-off", "2026-11-17T09:00:00+01:00".into(), "2026-11-17T10:00:00+01:00".into()),
            ]),
            _ => Value::Null,
        })
    }));
    let start = chrono::NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
    let events = list_promotion_events(&c, start, start + Duration::days(7), "PGE:2029").unwrap();
    assert_eq!(events.iter().map(|e| (e.id, e.registered)).collect::<Vec<_>>(), vec![(1, false), (2, true)]);
    let calls = seen.lock().unwrap();
    let promo: Vec<_> = calls.iter().filter(|c| c.contains("promotions=")).collect();
    assert_eq!(promo.len(), 1);
    assert!(promo[0].contains("promotions=PGE:2029"));
    assert!(!promo[0].contains("cursus=") && !promo[0].contains("semester="), "{}", promo[0]);
}

#[test]
fn a_watch_event_prefers_my_slot_and_skips_calendar_entries() {
    let ev = json!({
        "id": 42, "activityInstanceId": 7, "fullTitle": "Oral", "unitCode": "B-PRO-100", "unitName": "Pro",
        "startDate": "2026-12-10T08:00:00.000Z", "endDate": "2026-12-10T12:00:00.000Z",
        "mySlotStartDate": "2026-12-10T09:30:00.000Z", "mySlotEndDate": "2026-12-10T09:50:00.000Z",
        "rooms": [{ "name": "A1" }, { "name": "B2" }], "isExam": true
    });
    let w = watch_event(&ev).unwrap();
    assert_eq!((w.id, w.title.as_str(), w.is_exam), (42, "Oral", true));
    assert_eq!(w.room.as_deref(), Some("A1, B2"));
    assert_eq!(w.end - w.start, 20 * 60_000);
    assert_eq!(w.module_code.as_deref(), Some("B-PRO-100"));

    let mut calendar = ev.clone();
    calendar["isCalendarEvent"] = json!(true);
    assert!(watch_event(&calendar).is_none());
    let mut no_activity = ev.clone();
    no_activity["activityInstanceId"] = Value::Null;
    assert!(watch_event(&no_activity).is_none());
    let mut plain = ev;
    plain["mySlotStartDate"] = Value::Null;
    plain["mySlotEndDate"] = Value::Null;
    plain["rooms"] = json!([]);
    let w = watch_event(&plain).unwrap();
    assert_eq!(w.end - w.start, 4 * 3_600_000);
    assert_eq!(w.room, None);
}
