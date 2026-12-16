//! Hẹn giờ chạy một lần: một task riêng giữ hàng đợi theo thời điểm, chạy lần lượt từng việc tới hạn.
//! Thay cho alarm_timer của bản C. Việc nào cần gọi Zigbee thì tự lấy khoá Zigbee (`zigbee::lock`).

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicU32, Ordering as AtOrd};
use std::sync::{Condvar, Mutex, Once};
use std::time::Duration;

use crate::util::now_us;

type Job = Box<dyn FnOnce() + Send>;

struct Entry {
    at_us: i64,
    seq: u64,
    job: Job,
}

impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.at_us == o.at_us && self.seq == o.seq
    }
}
impl Eq for Entry {}
impl PartialOrd for Entry {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Entry {
    // BinaryHeap lấy phần tử lớn nhất trước: đảo thứ tự để việc sớm nhất lên đầu
    fn cmp(&self, o: &Self) -> Ordering {
        o.at_us.cmp(&self.at_us).then(o.seq.cmp(&self.seq))
    }
}

static QUEUE: (Mutex<BinaryHeap<Entry>>, Condvar) = (Mutex::new(BinaryHeap::new()), Condvar::new());
static SEQ: AtomicU32 = AtomicU32::new(0);
static START: Once = Once::new();

/// Tạo task "sched" (gọi lúc khởi động, trước các task khác).
pub fn start() {
    START.call_once(|| crate::util::spawn(c"sched", 8192, 5, run));
}

/// Chạy `f` sau `ms` mili giây trong task "sched".
pub fn after(ms: u64, f: impl FnOnce() + Send + 'static) {
    start();
    let e = Entry { at_us: now_us() + ms as i64 * 1000, seq: SEQ.fetch_add(1, AtOrd::Relaxed) as u64, job: Box::new(f) };
    QUEUE.0.lock().unwrap().push(e);
    QUEUE.1.notify_one();
}

fn run() {
    let mut q = QUEUE.0.lock().unwrap();
    loop {
        let wait = match q.peek() {
            None => None,
            Some(e) => {
                let left = e.at_us - now_us();
                if left <= 0 {
                    let e = q.pop().unwrap();
                    drop(q);
                    (e.job)();
                    q = QUEUE.0.lock().unwrap();
                    continue;
                }
                Some(Duration::from_micros(left as u64))
            }
        };
        q = match wait {
            None => QUEUE.1.wait(q).unwrap(),
            Some(d) => QUEUE.1.wait_timeout(q, d).unwrap().0,
        };
    }
}
