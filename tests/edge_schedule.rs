//! 固定時鐘的排程回歸。只計計畫喚醒與觸發時間，不能推算 macOS 程序耗電。
use sliderust::{
    edge::{EdgeSchedule, outer_edge},
    model::Side,
    panel::{Activity, EDGE_DWELL, EdgeTrigger, Frame, HELD_TICK, POLL_TICK},
};
use std::time::{Duration, Instant};

fn screen(left: f64, bottom: f64) -> Frame {
    Frame {
        left,
        bottom,
        width: 1440.,
        height: 900.,
    }
}

#[test]
fn only_exposed_portions_of_a_display_can_trigger_the_panel() {
    let screens = [screen(-1440., 0.), screen(0., 300.)];
    for (x, y, side, expected) in [
        (-1., 450., Side::Right, false),
        (0., 450., Side::Left, false),
        (-1., 200., Side::Right, true),
        (1., 1000., Side::Left, true),
        (1439., 450., Side::Right, true),
        (-1439., 450., Side::Left, true),
        (500., 450., Side::Right, false),
    ] {
        assert_eq!(outer_edge(&screens, (x, y), side), expected);
    }
}

#[test]
fn sixty_seconds_of_scheduled_polls_keep_motion_responsive_and_reduce_idle_work() {
    let baseline = Duration::from_secs(60).as_millis() / POLL_TICK.as_millis();
    let activity = Activity {
        hot_edge: true,
        ..Activity::default()
    };
    for moving in [false, true] {
        let start = Instant::now();
        let mut now = start;
        let mut count = 0u128;
        let mut schedule = EdgeSchedule::default();
        while now < start + Duration::from_secs(60) {
            let x = if moving { (count % 1100) as f64 } else { 250. };
            schedule.sample((x, 450.), now);
            now = schedule.next(activity, now, None).unwrap();
            count += 1;
        }
        eprintln!("moving={moving} baseline={baseline} scheduled={count}");
        if moving {
            assert_eq!(count, baseline);
        } else {
            assert!(count < baseline / 2);
        }
    }
}

#[test]
fn hidden_idle_dwell_and_rapid_open_close_never_spin_or_reopen_until_leave() {
    let start = Instant::now();
    let activity = Activity {
        hot_edge: true,
        ..Activity::default()
    };
    let mut schedule = EdgeSchedule::default();
    let mut trigger = EdgeTrigger::default();
    schedule.sample((50., 50.), start);
    let now = start + Duration::from_secs(2);
    schedule.sample((50., 50.), now);
    let arrival = schedule.next(activity, now, None).unwrap();
    assert!(arrival <= now + Duration::from_millis(100));
    schedule.sample((0., 50.), arrival);
    assert!(!trigger.update(true, arrival));
    let mut time = arrival;
    loop {
        let next = schedule.next(activity, time, trigger.deadline()).unwrap();
        assert!(next > time);
        time = next;
        schedule.sample((0., 50.), time);
        if trigger.update(true, time) {
            break;
        }
    }
    assert_eq!(time - arrival, EDGE_DWELL);
    assert_eq!(trigger.deadline(), None);
    for _ in 0..100 {
        trigger.reset_until_leave();
        assert!(!trigger.update(true, time));
        assert!(!trigger.update(false, time));
        assert!(!trigger.update(true, time));
        time += EDGE_DWELL;
        assert!(trigger.update(true, time));
    }
    assert_eq!(schedule.next(Activity::default(), time, None), None);
}

#[test]
fn window_events_cannot_force_extra_frames_or_mouse_samples() {
    use sliderust::panel::{ANIMATION_TICK, Animation, SLIDE_DURATION};
    let now = Instant::now();
    let mut animation = Animation::new(true, now);
    let mut schedule = EdgeSchedule::default();
    let actual = Activity {
        animating: true,
        visible: true,
        hot_edge: true,
        ..Activity::default()
    };
    assert_eq!(animation.frame(now), Some((0., true)));
    schedule.sample((200., 300.), now);
    for offset in 0..8 {
        let event = now + Duration::from_millis(offset);
        assert!(animation.frame(event).is_none());
        assert_eq!(schedule.next_sample(actual, event, None), now + POLL_TICK);
    }
    assert!(animation.frame(now + ANIMATION_TICK).is_some());
    animation
        .frame(now + SLIDE_DURATION - Duration::from_millis(2))
        .unwrap();
    assert_eq!(animation.next_frame, now + SLIDE_DURATION);
    assert_eq!(animation.frame(animation.next_frame), Some((1., true)));
    let mut hide = Animation::new(false, now);
    assert_eq!(hide.frame(now + SLIDE_DURATION), Some((1., false)));
}

#[test]
fn a_watched_still_pointer_sleeps_for_seconds_and_wakes_on_the_first_motion() {
    let start = Instant::now();
    let hidden = Activity {
        hot_edge: true,
        ..Activity::default()
    };
    let mut schedule = EdgeSchedule::default();
    schedule.sample((50., 50.), start);
    assert!(!schedule.rests(hidden, start, None));
    let still = start + Duration::from_secs(1);
    schedule.sample((50., 50.), still);
    assert!(schedule.rests(hidden, still, None));
    assert!(!schedule.rests(hidden, still, Some(still + EDGE_DWELL)));
    schedule.watch(true);
    let mut now = still;
    let mut polls = 0;
    while now < still + Duration::from_secs(60) {
        now = schedule.next(hidden, now, None).unwrap();
        schedule.sample((50., 50.), now);
        polls += 1;
    }
    assert_eq!(polls, 60);
    schedule.wake(now);
    assert!(!schedule.rests(hidden, now, None));
    assert_eq!(schedule.next(hidden, now, None), Some(now));
    schedule.sample((51., 50.), now);
    assert_eq!(schedule.next(hidden, now, None), Some(now + POLL_TICK));
}

#[test]
fn a_visible_panel_samples_slowly_only_while_held_or_still_and_never_relies_on_the_watch() {
    let start = Instant::now();
    let open = Activity {
        visible: true,
        hot_edge: true,
        ..Activity::default()
    };
    let held = Activity { held: true, ..open };
    let mut schedule = EdgeSchedule::default();
    schedule.sample((50., 50.), start);
    assert_eq!(schedule.next(open, start, None), Some(start + POLL_TICK));
    assert_eq!(schedule.next(held, start, None), Some(start + HELD_TICK));
    let still = start + Duration::from_secs(2);
    schedule.sample((50., 50.), still);
    schedule.watch(true);
    assert!(!schedule.rests(open, still, None));
    let next = schedule.next(open, still, None).unwrap();
    assert!(next > still + POLL_TICK && next <= still + Duration::from_millis(100));
    let deadline = still + Duration::from_millis(10);
    assert_eq!(schedule.next(open, still, Some(deadline)), Some(deadline));
}

#[test]
fn undelivered_motion_events_fall_back_to_regular_sampling() {
    let mut now = Instant::now();
    let hidden = Activity {
        hot_edge: true,
        ..Activity::default()
    };
    let mut schedule = EdgeSchedule::default();
    schedule.sample((0., 50.), now);
    for attempt in 1..=3 {
        now += Duration::from_secs(2);
        assert!(schedule.rests(hidden, now, None), "attempt {attempt}");
        schedule.watch(true);
        schedule.sample((f64::from(attempt), 50.), now);
        schedule.watch(false);
    }
    now += Duration::from_secs(2);
    assert!(!schedule.rests(hidden, now, None));
    schedule.wake(now);
    assert!(schedule.rests(hidden, now + Duration::from_secs(2), None));
}
