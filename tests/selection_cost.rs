//! 本機微量測。只比較「選取偏好」的寫入路徑，不代表 WebKit 到畫面的時間。
use sliderust::preferences::SelectionSave;
use sliderust::{model::Settings, storage::SettingsStore};
use std::time::{Duration, Instant};

#[test]
#[ignore = "本機寫檔微量測，非 CI 時間門檻"]
fn measure_selection_writes() {
    for sites in [2, 20] {
        let mut settings = Settings::default();
        for n in 0..sites {
            settings = settings.add(&format!("site-{n}.test")).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let store = SettingsStore::open(dir.path()).unwrap();
        store.save(&settings).unwrap();
        for run in 1..=3 {
            let mut times = Vec::new();
            for i in 0..100 {
                let start = Instant::now();
                let updated = Settings {
                    active: Some(1 + i % sites),
                    ..settings.clone()
                };
                store.save(&updated).unwrap();
                settings = updated;
                times.push(start.elapsed().as_micros());
            }
            assert_eq!(store.load().unwrap(), settings);
            times.sort();
            println!(
                "sites={sites} run={run} n=100 sync_p50_us={} sync_p95_us={} total_us={}",
                times[49],
                times[94],
                times.iter().sum::<u128>()
            );
            let mut queue = SelectionSave::default();
            let mut queued = Vec::new();
            let base = Instant::now();
            let mut saves = 0;
            let mut save_us = 0;
            for i in 0..100 {
                let now = base + Duration::from_millis(i * 100);
                if queue.deadline().is_some_and(|at| now >= at) {
                    let started = Instant::now();
                    store.save(&settings).unwrap();
                    save_us += started.elapsed().as_micros();
                    queue.clear();
                    saves += 1;
                }
                let start = Instant::now();
                queue.select(&mut settings, 1 + i % sites, now).unwrap();
                queued.push(start.elapsed().as_nanos());
            }
            if queue.deadline().is_some() {
                let started = Instant::now();
                store.save(&settings).unwrap();
                save_us += started.elapsed().as_micros();
                saves += 1;
            }
            assert_eq!(store.load().unwrap(), settings);
            assert_eq!(saves, 5);
            queued.sort();
            println!(
                "sites={sites} run={run} n=100 writes={saves} enqueue_p95_ns={} write_total_us={save_us}",
                queued[94]
            );
        }
    }
}
