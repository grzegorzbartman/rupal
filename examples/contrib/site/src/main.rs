//! Spike S6: a site binary that links a contrib module.
//!
//! Usage: `contrib-site <core.extension.yml>`
//!
//! It boots the kernel with the config, calls `hook_spike_alter`, then
//! uninstalls and installs `contrib_hello` at runtime and calls the hook again.

use rupal_kernel::{CoreExtension, Kernel, KernelError, RegistrySnapshot};
use spike_a::{SpikeAlter, SpikeLog};
use std::process::ExitCode;

// ... step 2: name its crate once, so the linker keeps its hooks.
rupal_kernel::link_modules!(spike_a, rupal_contrib_hello);

fn spike_alter(snapshot: &RegistrySnapshot) -> Vec<&'static str> {
    let mut log = SpikeLog::default();
    snapshot.hooks().invoke_all::<SpikeAlter>(&mut log);
    log.calls
}

/// The greeter service and the IDs of the `spike` plugins of a snapshot.
#[cfg(test)]
fn services_and_plugins(snapshot: &RegistrySnapshot) -> (String, Vec<String>) {
    use spike_a::plugins::SpikePlugin;
    use spike_a::services::GreeterService;
    let greeting = snapshot
        .services()
        .get::<GreeterService>()
        .map(|g| g.greet())
        .unwrap_or_else(|e| e.to_string());
    let ids = snapshot
        .plugins::<SpikePlugin>()
        .definitions()
        .map(|defs| defs.keys().map(ToString::to_string).collect())
        .unwrap_or_default();
    (greeting, ids)
}

fn run(yaml: &str) -> Result<Vec<String>, String> {
    let extension = CoreExtension::from_yaml(yaml).map_err(|e| e.to_string())?;
    let kernel = Kernel::boot(extension).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let snapshot = kernel.snapshot();
    out.push(format!("boot: {:?}", spike_alter(&snapshot)));
    let toggled = if snapshot.module_exists("contrib_hello") {
        kernel.uninstall(&["contrib_hello"])
    } else {
        kernel.install(&["contrib_hello"])
    };
    let toggled = toggled.map_err(|e: KernelError| e.to_string())?;
    out.push(format!(
        "after toggling contrib_hello: {:?}",
        spike_alter(&toggled)
    ));
    Ok(out)
}

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: contrib-site <core.extension.yml>");
        return ExitCode::FAILURE;
    };
    let yaml = match std::fs::read_to_string(&path) {
        Ok(yaml) => yaml,
        Err(e) => {
            eprintln!("{path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    match run(&yaml) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrib_hook_runs_when_enabled() {
        let out = run(include_str!("../config/core.extension.yml")).unwrap();
        assert_eq!(
            out,
            [
                r#"boot: ["spike_a", "contrib_hello"]"#,
                r#"after toggling contrib_hello: ["spike_a"]"#,
            ]
        );
    }

    #[test]
    fn contrib_service_decorator_and_plugin_follow_install() {
        let kernel =
            Kernel::boot(CoreExtension::from_yaml("module:\n  spike_a: 0\n").unwrap()).unwrap();
        assert_eq!(
            services_and_plugins(&kernel.snapshot()),
            ("hello one and two".to_owned(), vec!["a_plain".to_owned()])
        );
        let installed = kernel.install(&["contrib_hello"]).unwrap();
        assert_eq!(
            services_and_plugins(&installed),
            (
                "hello one and two from contrib".to_owned(),
                vec!["a_plain".to_owned(), "contrib_plugin".to_owned()]
            )
        );
    }

    #[test]
    fn contrib_own_hook_and_service_exist_only_while_enabled() {
        use rupal_contrib_hello::{BannerService, HelloInfo, HelloInfoArgs};
        let info = |snapshot: &RegistrySnapshot| {
            let mut args = HelloInfoArgs { site_name: "Rupal" };
            snapshot.hooks().invoke_all::<HelloInfo>(&mut args)
        };
        let kernel =
            Kernel::boot(CoreExtension::from_yaml("module:\n  spike_a: 0\n").unwrap()).unwrap();
        let before = kernel.snapshot();
        assert!(info(&before).is_empty());
        assert!(!before.services().has::<BannerService>());
        let installed = kernel.install(&["contrib_hello"]).unwrap();
        assert_eq!(info(&installed), ["contrib_hello on Rupal"]);
        let banner = installed.services().get::<BannerService>().unwrap();
        assert_eq!(banner.banner(), "*** hello one and two from contrib ***");
    }

    #[test]
    fn contrib_hook_does_not_run_when_disabled_then_installs_at_runtime() {
        let out = run("module:\n  spike_a: 0\n").unwrap();
        assert_eq!(
            out,
            [
                r#"boot: ["spike_a"]"#,
                r#"after toggling contrib_hello: ["spike_a", "contrib_hello"]"#,
            ]
        );
    }
}
