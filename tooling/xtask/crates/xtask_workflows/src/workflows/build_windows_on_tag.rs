//! `Build Windows NSIS` — reusable workflow that cross-compiles the Tauri
//! desktop application inside a Linux Docker build. Called from
//! [`super::build_desktop_on_tag`].

use gh_workflow::{Event, Job, Run, Step, Use, Workflow, WorkflowCall, WorkflowCallInput};

use crate::workflows::{build_appimage_on_tag, runners, steps, vars};

/// Build the reusable workflow.
pub fn build_windows() -> Workflow {
    Workflow::new("Build Windows NSIS")
        .on(
            Event::default().workflow_call(WorkflowCall::default().add_input(
                "ref",
                WorkflowCallInput {
                    description: "Git ref to check out and build".into(),
                    required: true,
                    input_type: "string".into(),
                    default: None,
                },
            )),
        )
        .add_job("build-windows", build_windows_job("${{ inputs.ref }}"))
        .add_job(
            "publish-windows",
            publish_windows_job("${{ inputs.ref }}").add_needs("build-windows"),
        )
}

/// Build the x64 Windows NSIS installer entirely inside Docker.
pub fn build_windows_job(ref_expr: &str) -> Job {
    Job::default()
        .name("Build Windows NSIS")
        .runs_on(runners::Runner::RustCi.to_string())
        .add_step(steps::checkout_ref(ref_expr))
        .add_step(setup_buildx())
        .add_step(steps::derive_artifact_metadata(ref_expr))
        .add_step(build_installer())
        .add_step(steps::upload_artifact(
            "macro-windows-${{ steps.metadata.outputs.safe_tag }}",
            xtask_paths::runtime_path!("artifacts/*"),
        ))
}

fn publish_windows_job(ref_expr: &str) -> Job {
    build_appimage_on_tag::publish_job(ref_expr, xtask_paths::runtime_path!("release-artifacts/*"))
}

fn setup_buildx() -> Step<Use> {
    Step::new("Set up Namespace Docker builder").uses(
        "namespacelabs",
        "nscloud-setup-buildx-action",
        "d059ed7184f0bc7c8b27e8810cea153d02bcc6dd",
    )
}

fn build_installer() -> Step<Run> {
    Step::new("Build and validate Windows installer in Docker")
        .run(indoc::indoc! {r#"
            set -euo pipefail
            tooling/scripts/build-windows-desktop.sh artifacts
            (
              cd artifacts
              sha256sum --check macro-windows-SHA256SUMS
              installers=(*-setup.exe)
              if [ "${#installers[@]}" -ne 1 ]; then
                echo "expected exactly one Windows NSIS installer" >&2
                exit 1
              fi
            )
        "#})
        .shell("bash")
        .add_env((
            "WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64",
            vars::WINDOWS_CODE_SIGNING_CERTIFICATE_BASE64,
        ))
        .add_env((
            "WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD",
            vars::WINDOWS_CODE_SIGNING_CERTIFICATE_PASSWORD,
        ))
}
