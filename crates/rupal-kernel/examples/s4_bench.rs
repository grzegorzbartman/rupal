//! Spike S4 measurements. Run:
//! `cargo run --release -p rupal-kernel --example s4_bench`
#![allow(clippy::unwrap_used)]

use rupal_hook::{
    HookRule, ImplementationMeta, ModuleName, Order, RuleAction, order_implementations,
};
use rupal_kernel::{CoreExtension, Kernel};
use spike_a::{SpikeAlter, SpikeLog};
use std::hint::black_box;
use std::time::{Duration, Instant};

rupal_kernel::link_modules!(spike_a, spike_b, spike_c);

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    samples[samples.len() / 2]
}

/// `hooks` hooks, `per_hook` implementations each, spread over `modules` modules.
/// 10 % of the implementations declare an order; 1 % are targets of rules.
fn synthetic_ordering(hooks: usize, per_hook: usize, modules: usize) -> Duration {
    let module_names: Vec<ModuleName> = (0..modules)
        .map(|i| ModuleName::from_static(leak(format!("m{i}"))).unwrap())
        .collect();
    static FIRST: Order = Order::First;
    static AFTER: Order = Order::After {
        modules: &["m1", "m7"],
        identifiers: &[],
    };
    static BEFORE: Order = Order::Before {
        modules: &["m3"],
        identifiers: &[],
    };
    let mut all: Vec<(Vec<ImplementationMeta>, Vec<HookRule>)> = Vec::new();
    for h in 0..hooks {
        let mut metas = Vec::with_capacity(per_hook);
        let mut rules = Vec::new();
        for i in 0..per_hook {
            let module = module_names[(h * 7 + i * 13) % modules];
            let identifier = leak(format!("{module}::hook_{h}_{i}"));
            let order = match i % 30 {
                0 => Some(&FIRST),
                1 => Some(&AFTER),
                2 => Some(&BEFORE),
                _ => None,
            };
            metas.push(ImplementationMeta {
                module,
                identifier,
                order,
            });
            if i % 100 == 5 {
                rules.push(HookRule {
                    hook: "h",
                    declared_by: module_names[0],
                    target: identifier,
                    action: if i % 200 == 5 {
                        RuleAction::Remove
                    } else {
                        RuleAction::Reorder(Order::Last)
                    },
                });
            }
        }
        all.push((metas, rules));
    }
    let samples: Vec<Duration> = (0..21)
        .map(|_| {
            let start = Instant::now();
            for (metas, rules) in &all {
                let rules: Vec<&HookRule> = rules.iter().collect();
                black_box(order_implementations(metas, &module_names, &rules));
            }
            start.elapsed()
        })
        .collect();
    median(samples)
}

fn direct_a(log: &mut SpikeLog) {
    log.calls.push("spike_a");
}
fn direct_b(log: &mut SpikeLog) {
    log.calls.push("spike_b");
}
fn direct_b2(log: &mut SpikeLog) {
    log.calls.push("spike_b_extra");
}

fn main() {
    println!("# Spike S4 measurements (release build, median of 21 runs)");

    for (hooks, per_hook, modules) in [(1000, 10, 200), (100, 100, 200), (1, 10_000, 500)] {
        let t = synthetic_ordering(hooks, per_hook, modules);
        println!(
            "ordering: {hooks} hooks x {per_hook} impls = {} items, {modules} modules: {t:?}",
            hooks * per_hook
        );
    }

    let kernel =
        Kernel::boot(CoreExtension::from_yaml("module:\n  spike_a: 0\n  spike_b: 0\n").unwrap())
            .unwrap();
    let samples: Vec<Duration> = (0..21)
        .map(|_| {
            let start = Instant::now();
            kernel.install(&["spike_c"]).unwrap();
            kernel.uninstall(&["spike_c"]).unwrap();
            start.elapsed() / 2
        })
        .collect();
    println!(
        "real snapshot rebuild + swap (3 modules, 2 hooks, 5 impls): {:?}",
        median(samples)
    );

    const N: u32 = 1_000_000;
    let snapshot = kernel.snapshot();
    let mut log = SpikeLog {
        calls: Vec::with_capacity(4),
    };
    let samples: Vec<Duration> = (0..21)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..N {
                log.calls.clear();
                snapshot
                    .hooks()
                    .invoke_all::<SpikeAlter>(black_box(&mut log));
            }
            start.elapsed() / N
        })
        .collect();
    let via_registry = median(samples);
    let fns: [fn(&mut SpikeLog); 3] = [direct_a, direct_b, direct_b2];
    let samples: Vec<Duration> = (0..21)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..N {
                log.calls.clear();
                for f in black_box(&fns) {
                    f(black_box(&mut log));
                }
            }
            start.elapsed() / N
        })
        .collect();
    let direct = median(samples);
    println!(
        "invoke_all with 3 impls: {via_registry:?} per call; direct fn-pointer calls: {direct:?}"
    );

    let samples: Vec<Duration> = (0..21)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..N {
                black_box(kernel.snapshot());
            }
            start.elapsed() / N
        })
        .collect();
    println!(
        "Kernel::snapshot() (ArcSwap load_full): {:?}",
        median(samples)
    );
}
