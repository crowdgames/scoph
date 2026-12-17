// Meant to test the time differences between using static vs. dynamic transforms
// include specs with your statistics!

use core::ffi::CStr;
use core::fmt::Display;
use core::time::Duration;
use std::time::Instant;

use crate::common::BehaviorTree;
use crate::interpreter::visitor::ViewAndAccept;
use crate::interpreter::{Interpreter, Outcome, Status, Visitor};
use crate::prelude::TRRBTPattern;

use get_size::GetSize;
use pretty_assertions::assert_eq;

#[derive(Debug)]
struct TimeTester {
    steps: u16,
    start: Instant,
    end: Instant,
    max_memory_used: usize,
}

impl Default for TimeTester {
    fn default() -> Self {
        Self {
            steps: 0,
            max_memory_used: 0,
            start: Instant::now(),
            end: Instant::now(),
        }
    }
}

impl Visitor for TimeTester {
    fn startup(&mut self, _tree_name: &CStr, _tree_description: &CStr) {
        self.start = Instant::now();
    }

    fn view_board(&mut self, _board: &TRRBTPattern) {
        self.steps += 1;
    }

    fn accept_outcome(&mut self, _outcome: Option<&Outcome>) {
        self.end = Instant::now();
    }
}

impl TimeTester {
    fn time_taken(&self) -> Duration {
        self.end - self.start
    }
}

struct DataSet {
    dynamic: bool,
    samples: Vec<TimeTester>,
    node_count: usize,
}

#[allow(dead_code)]
impl DataSet {
    fn mean_steps(&self) -> f32 {
        self.samples.iter().map(|tt| tt.steps as f32).sum::<f32>() / self.samples.len() as f32
    }

    fn min_steps(&self) -> u16 {
        self.samples.iter().map(|tt| tt.steps).min().unwrap()
    }

    fn max_steps(&self) -> u16 {
        self.samples.iter().map(|tt| tt.steps).max().unwrap()
    }

    fn stdev_steps(&self) -> f32 {
        let mean = self.mean_steps();
        let sample_size = self.samples.len() as f32;

        let variance: f32 = self
            .samples
            .iter()
            .map(|tt| {
                let diff = mean - tt.steps as f32;
                diff * diff
            })
            .sum::<f32>()
            / sample_size;

        variance.sqrt()
    }

    fn mean(&self) -> Duration {
        self.samples
            .iter()
            .map(|tt| tt.time_taken())
            .sum::<Duration>()
            .div_f64(self.samples.len() as f64)
    }

    fn min(&self) -> Duration {
        self.samples.iter().map(|tt| tt.time_taken()).min().unwrap()
    }

    fn max(&self) -> Duration {
        self.samples.iter().map(|tt| tt.time_taken()).max().unwrap()
    }

    fn stdev(&self) -> u128 {
        let mean = self.mean();
        let sample_size = self.samples.len() as u32;

        let variance: Duration = self
            .samples
            .iter()
            .map(|tt| {
                let diff = mean.abs_diff(tt.time_taken());

                diff * diff.as_secs() as u32
            })
            .sum::<Duration>()
            / sample_size;

        variance.as_micros().isqrt()
    }

    fn max_mem(&self) -> usize {
        self.samples
            .iter()
            .map(|tt| tt.max_memory_used)
            .max()
            .unwrap()
    }
}

impl Display for DataSet {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let label = if self.dynamic { "DYNAMIC" } else { "STATIC" };
        write!(
            f,
            "{label} TIME: n={}, steps={}, node_count={}, max_mem={}, time_mean={:?} time_min={:?} time_max={:?}  time_std={:?}",
            self.samples.len(),
            self.mean_steps(),
            self.node_count,
            self.max_mem(),
            self.mean(),
            self.min(),
            self.max(),
            self.stdev()
        )
    }
}

const DVS_PATH: &str = "../games/tests/dynamic_vs_static";

fn load_dyn_and_st(test_name: &str) -> (BehaviorTree, BehaviorTree) {
    let d =
        BehaviorTree::load_from_json_file(format!("{DVS_PATH}/{}/dyn.json", test_name).as_str())
            .unwrap();
    let s = BehaviorTree::load_from_json_file(format!("{DVS_PATH}/{}/st.json", test_name).as_str())
        .unwrap();

    (d, s)
}

fn test_times(
    test_name: &str,
    expectation: impl Fn(&Interpreter),
    times: u32,
) -> (DataSet, DataSet) {
    println!("================ {test_name} ===============");
    let (d, s) = load_dyn_and_st(test_name);
    let d_nc = d.graph().node_count();
    let s_nc = s.graph().node_count();

    let mut d_samples = Vec::new();
    let mut s_samples = Vec::new();
    for _ in 0..times {
        let mut dtt = TimeTester::default();
        let mut di = Interpreter::new(d.clone());
        // di.run::<_, ViewAndAccept>(&mut dtt).unwrap();
        di.startup(&mut dtt).unwrap();
        loop {
            match di.step().unwrap() {
                Status::Unstarted => unreachable!(),
                Status::InProgress => {
                    dtt.max_memory_used = di.get_size();
                    di.view_board(&mut dtt);
                }
                Status::Finished => {
                    dtt.accept_outcome(di.outcome());
                    break;
                }
                Status::WaitingForChoice => todo!(),
            }
        }
        expectation(&di);
        d_samples.push(dtt);

        let mut stt = TimeTester::default();
        let mut si = Interpreter::new(s.clone());
        si.startup(&mut stt).unwrap();
        loop {
            match si.step().unwrap() {
                Status::Unstarted => unreachable!(),
                Status::InProgress => {
                    stt.max_memory_used = si.get_size();
                    si.view_board(&mut stt);
                }
                Status::Finished => {
                    stt.accept_outcome(si.outcome());
                    break;
                }
                Status::WaitingForChoice => todo!(),
            }
        }
        expectation(&di);
        s_samples.push(stt);
    }

    (
        DataSet {
            dynamic: true,
            samples: d_samples,
            node_count: d_nc,
        },
        DataSet {
            dynamic: false,
            samples: s_samples,
            node_count: s_nc,
        },
    )
}

fn x_won(i: &Interpreter) {
    assert_eq!(i.outcome(), Some(&Outcome::Win("X".into())))
}

const DEFAULT_SAMPLE_SIZE: u32 = 800;

#[test]
fn rw_slant() {
    let (d, s) = test_times("rw_slant", x_won, DEFAULT_SAMPLE_SIZE);
    println!("{}", d);
    println!("{}", s);
}

#[test]
fn rw_r90() {
    let (d, s) = test_times("rw_r90", x_won, DEFAULT_SAMPLE_SIZE);
    println!("{}", d);
    println!("{}", s);
}

#[test]
fn match_r90_slant() {
    let (d, s) = test_times("match_r90_slant", x_won, DEFAULT_SAMPLE_SIZE);
    println!("{}", d);
    println!("{}", s);
}

#[test]
fn rw_group() {
    let (d, s) = test_times("rw_group", x_won, DEFAULT_SAMPLE_SIZE);
    println!("{}", d);
    println!("{}", s);
}

#[test]
fn replace_chars_alph() {
    let (d, s) = test_times("replace_chars_alph", |_| (), DEFAULT_SAMPLE_SIZE);
    println!("{}", d);
    println!("{}", s);
}

// #[test]
// fn all_dvs() {}
